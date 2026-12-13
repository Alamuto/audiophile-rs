//! Gravação de FLAC (pelo `flacenc`, Apache-2.0), quadro a quadro: memória constante mesmo numa imagem
//! de CD inteira. Usado para dividir cue e para trazer WAV, AIFF e ALAC para FLAC sem mudar uma amostra.
//!
//! O arquivo nasce como `nome.part.flac` e só é renomeado no fim; os metadados (comentários, capa,
//! enchimento) vão antes do áudio e o STREAMINFO (MD5, total de amostras, tamanhos) é corrigido no fim.
//! O `flacenc` grava no STREAMINFO o tamanho do último bloco como "menor bloco"; a especificação diz que
//! esse campo não conta o último bloco, e o symphonia lê o arquivo como de blocos variáveis e se perde.
//! Aqui o menor bloco é sempre o bloco fixo, como faz o codificador de referência.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use core_audio::decodificar::Decodificador;
use flacenc::component::{BitRepr, StreamInfo};
use flacenc::error::Verify;
use flacenc::source::{Context, Fill, FrameBuf};

use crate::arquivos::MARCA_PARCIAL;

const BLOCO: usize = 4096;
const ENCHIMENTO: usize = 4096;
/// Blocos codificados juntos, em paralelo.
const LOTE: usize = 32;

fn erro(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

/// Corpo do bloco PICTURE do FLAC (o mesmo vai, em base64, no `METADATA_BLOCK_PICTURE` do Opus e do
/// Vorbis). Largura e altura saem da própria imagem quando ela é legível; senão ficam 0 ("não informado").
pub(crate) fn corpo_imagem(im: &Imagem) -> Vec<u8> {
    let (largura, altura) = image::ImageReader::new(io::Cursor::new(&im.dados))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok())
        .unwrap_or((0, 0));
    let profundidade: u32 = if largura > 0 { 24 } else { 0 };
    let mut v = Vec::with_capacity(im.dados.len() + 64);
    v.extend_from_slice(&im.tipo.to_be_bytes());
    v.extend_from_slice(&(im.mime.len() as u32).to_be_bytes());
    v.extend_from_slice(im.mime.as_bytes());
    v.extend_from_slice(&(im.descricao.len() as u32).to_be_bytes());
    v.extend_from_slice(im.descricao.as_bytes());
    v.extend_from_slice(&largura.to_be_bytes());
    v.extend_from_slice(&altura.to_be_bytes());
    v.extend_from_slice(&profundidade.to_be_bytes());
    v.extend_from_slice(&0u32.to_be_bytes()); // cores da paleta: só para GIF
    v.extend_from_slice(&(im.dados.len() as u32).to_be_bytes());
    v.extend_from_slice(&im.dados);
    v
}

/// Uma imagem para o bloco PICTURE.
#[derive(Debug, Clone)]
pub struct Imagem {
    /// Tipo do ID3/FLAC: 3 = capa da frente.
    pub tipo: u32,
    pub mime: String,
    pub descricao: String,
    pub dados: Vec<u8>,
}

/// Onde o arquivo em andamento fica: `01 - X.part.flac` ao lado do destino.
pub fn parcial_de(destino: &Path) -> PathBuf {
    let stem = destino
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    destino.with_file_name(format!("{stem}{MARCA_PARCIAL}.flac"))
}

pub struct EscritorFlac {
    saida: Option<BufWriter<File>>,
    parcial: PathBuf,
    destino: PathBuf,
    canais: usize,
    cfg: flacenc::error::Verified<flacenc::config::Encoder>,
    /// Sem predição nem estéreo conjunto: o quadro "cru" (verbatim), para quando a compressão piora.
    cfg_cru: flacenc::error::Verified<flacenc::config::Encoder>,
    bits: usize,
    info: StreamInfo,
    contexto: Context,
    pendente: Vec<i32>,
    numero: usize,
    /// Posição do corpo do STREAMINFO no arquivo.
    pos_info: u64,
    terminado: bool,
}

impl EscritorFlac {
    /// Cria `destino` (por enquanto `.part`). `bits` de 4 a 24.
    pub fn novo(
        destino: &Path,
        taxa: u32,
        canais: usize,
        bits: u32,
        comentarios: &[(String, String)],
        imagens: &[Imagem],
    ) -> io::Result<Self> {
        if !(4..=24).contains(&bits) || !(1..=8).contains(&canais) || taxa == 0 {
            return Err(erro(format!(
                "formato fora do que o FLAC grava aqui: {taxa} Hz, {canais} canais, {bits} bits"
            )));
        }
        let cfg = flacenc::config::Encoder::default()
            .into_verified()
            .map_err(|(_, e)| erro(e))?;
        let mut cru = flacenc::config::Encoder::default();
        cru.subframe_coding.use_fixed = false;
        cru.subframe_coding.use_lpc = false;
        cru.stereo_coding.use_leftside = false;
        cru.stereo_coding.use_rightside = false;
        cru.stereo_coding.use_midside = false;
        let cfg_cru = cru.into_verified().map_err(|(_, e)| erro(e))?;
        let mut info = StreamInfo::new(taxa as usize, canais, bits as usize).map_err(erro)?;
        info.set_block_sizes(BLOCO, BLOCO).map_err(erro)?;
        let parcial = parcial_de(destino);
        if let Some(p) = destino.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut saida = BufWriter::new(File::create(&parcial)?);
        saida.write_all(b"fLaC")?;
        // STREAMINFO provisório (o de verdade entra no fim)
        let corpo = Self::corpo_info(&info)?;
        saida.write_all(&[0, 0, 0, corpo.len() as u8])?;
        let pos_info = 8;
        saida.write_all(&corpo)?;
        let mut blocos: Vec<(u8, Vec<u8>)> = Vec::new();
        let entradas: Vec<Vec<u8>> = comentarios
            .iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| format!("{}={v}", k.to_ascii_uppercase()).into_bytes())
            .collect();
        blocos.push((4, core_library::flac_comentario::compor(b"Audiophile", &entradas)));
        for im in imagens {
            blocos.push((6, corpo_imagem(im)));
        }
        blocos.push((1, vec![0; ENCHIMENTO]));
        let n = blocos.len();
        for (i, (tipo, corpo)) in blocos.into_iter().enumerate() {
            if corpo.len() >= 1 << 24 {
                return Err(erro("metadado grande demais"));
            }
            let ult = if i + 1 == n { 0x80 } else { 0 };
            saida.write_all(&[ult | tipo])?;
            saida.write_all(&(corpo.len() as u32).to_be_bytes()[1..])?;
            saida.write_all(&corpo)?;
        }
        Ok(EscritorFlac {
            saida: Some(saida),
            parcial,
            destino: destino.to_path_buf(),
            canais,
            cfg,
            cfg_cru,
            bits: bits as usize,
            contexto: Context::new(bits as usize, canais),
            info,
            pendente: Vec::with_capacity(LOTE * BLOCO * canais * 2),
            numero: 0,
            pos_info,
            terminado: false,
        })
    }

    fn corpo_info(info: &StreamInfo) -> io::Result<Vec<u8>> {
        let mut sink = flacenc::bitsink::ByteSink::new();
        info.write(&mut sink).map_err(erro)?;
        let v = sink.as_slice().to_vec();
        if v.len() != 34 {
            return Err(erro(format!("STREAMINFO com {} bytes", v.len())));
        }
        Ok(v)
    }

    /// Codifica blocos inteiros (e, no fim, o resto curto). Os quadros são independentes: saem em paralelo
    /// e são gravados em ordem; o MD5 e a contagem andam em ordem antes.
    fn codificar(&mut self, amostras: &[i32]) -> io::Result<()> {
        use rayon::prelude::*;
        let por_bloco = BLOCO * self.canais;
        for b in amostras.chunks(por_bloco) {
            self.contexto.fill_interleaved(b).map_err(erro)?;
        }
        let (cfg, cru, info, canais, base, bits) = (
            &self.cfg,
            &self.cfg_cru,
            &self.info,
            self.canais,
            self.numero,
            self.bits,
        );
        let quadros: Vec<Result<flacenc::component::Frame, String>> = amostras
            .par_chunks(por_bloco)
            .enumerate()
            .map(|(i, b)| {
                let mut fb = FrameBuf::with_size(canais, BLOCO).map_err(|e| e.to_string())?;
                fb.fill_interleaved(b).map_err(|e| e.to_string())?;
                let q = flacenc::encode_fixed_size_frame(cfg, &fb, base + i, info).map_err(|e| e.to_string())?;
                // O flacenc não conhece os "bits desperdiçados" (16 bits guardados em 24, com os 8 de baixo
                // sempre zero): aí a predição erra a conta e o quadro sai centenas de vezes maior que o áudio
                // cru. Nunca gravar um quadro maior que a versão sem compressão.
                let cru_bits = canais * (b.len() / canais) * bits + 8 * 64;
                if q.count_bits() > cru_bits {
                    return flacenc::encode_fixed_size_frame(cru, &fb, base + i, info).map_err(|e| e.to_string());
                }
                Ok(q)
            })
            .collect();
        let mut sink = flacenc::bitsink::ByteSink::new();
        for q in quadros {
            let q = q.map_err(erro)?;
            self.numero += 1;
            self.info.update_frame_info(&q);
            sink.clear();
            q.write(&mut sink).map_err(erro)?;
            self.saida.as_mut().expect("aberto").write_all(sink.as_slice())?;
        }
        Ok(())
    }

    /// Amostras intercaladas, nos bits do arquivo.
    pub fn escrever(&mut self, amostras: &[i32]) -> io::Result<()> {
        self.pendente.extend_from_slice(amostras);
        let lote = LOTE * BLOCO * self.canais;
        if self.pendente.len() >= lote {
            let inteiros = self.pendente.len() / lote * lote;
            let pronto: Vec<i32> = self.pendente.drain(..inteiros).collect();
            self.codificar(&pronto)?;
        }
        Ok(())
    }

    /// Fecha, corrige o STREAMINFO e dá o nome final. Devolve o destino.
    pub fn terminar(mut self) -> io::Result<PathBuf> {
        if !self.pendente.is_empty() {
            let resto = std::mem::take(&mut self.pendente);
            self.codificar(&resto)?;
        }
        let total = self.contexto.total_samples();
        self.info.set_md5_digest(&self.contexto.md5_digest());
        self.info.set_total_samples(total);
        // o último bloco curto não conta como menor bloco (ver o começo do módulo)
        self.info.set_block_sizes(BLOCO, BLOCO).map_err(erro)?;
        let corpo = Self::corpo_info(&self.info)?;
        let mut arq = self
            .saida
            .take()
            .expect("aberto")
            .into_inner()
            .map_err(|e| e.into_error())?;
        arq.seek(SeekFrom::Start(self.pos_info))?;
        arq.write_all(&corpo)?;
        arq.sync_all()?;
        drop(arq);
        std::fs::rename(&self.parcial, &self.destino)?;
        self.terminado = true;
        Ok(self.destino.clone())
    }
}

impl Drop for EscritorFlac {
    fn drop(&mut self) {
        if !self.terminado {
            self.saida.take();
            let _ = std::fs::remove_file(&self.parcial);
        }
    }
}

/// Erro de regravar: cancelado é separado (não é problema do arquivo).
#[derive(Debug, thiserror::Error)]
pub enum ErroRegravar {
    #[error("cancelado")]
    Cancelado,
    #[error("{0}")]
    Falhou(String),
}

impl From<io::Error> for ErroRegravar {
    fn from(e: io::Error) -> Self {
        ErroRegravar::Falhou(e.to_string())
    }
}

/// Lê uma fonte sem perdas que o decodificador interno abre (WAV, AIFF, ALAC, FLAC) e grava em FLAC,
/// amostra por amostra, com os comentários e imagens dados. Confere o número de amostras no fim.
pub fn regravar(
    fonte: &Path,
    destino: &Path,
    comentarios: &[(String, String)],
    imagens: &[Imagem],
    cancelar: &AtomicBool,
) -> Result<PathBuf, ErroRegravar> {
    let mut dec = Decodificador::abrir(fonte).map_err(|e| ErroRegravar::Falhou(e.to_string()))?;
    let bits = dec
        .bits
        .ok_or_else(|| ErroRegravar::Falhou("a fonte não é sem perdas".into()))?;
    let mut w = EscritorFlac::novo(destino, dec.taxa, dec.canais, bits, comentarios, imagens)?;
    let mut buf = Vec::new();
    let mut quadros = 0u64;
    loop {
        if cancelar.load(Ordering::Relaxed) {
            return Err(ErroRegravar::Cancelado);
        }
        buf.clear();
        let n = dec
            .ler_inteiro(&mut buf)
            .map_err(|e| ErroRegravar::Falhou(e.to_string()))?;
        if n == 0 {
            break;
        }
        quadros += n as u64;
        w.escrever(&buf)?;
    }
    if let Some(esperado) = dec.quadros_total
        && esperado != quadros
    {
        return Err(ErroRegravar::Falhou(format!(
            "a fonte tem {esperado} amostras, li {quadros}"
        )));
    }
    if quadros == 0 {
        return Err(ErroRegravar::Falhou("a fonte não tem áudio".into()));
    }
    Ok(w.terminar()?)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    fn amostras(quadros: usize, canais: usize, bits: u32) -> Vec<i32> {
        let max = (1i64 << (bits - 1)) - 1;
        (0..quadros * canais)
            .map(|i| {
                let t = i as f64 / canais as f64;
                ((t * 0.031).sin() * max as f64 * 0.7 + (i % 7) as f64) as i32
            })
            .collect()
    }

    fn ler_tudo(p: &Path) -> (Decodificador, Vec<i32>) {
        let mut d = Decodificador::abrir(p).unwrap();
        let mut v = Vec::new();
        while d.ler_inteiro(&mut v).unwrap() > 0 {}
        (d, v)
    }

    /// 16 bits guardados em 24 (os 8 de baixo sempre zero): o flacenc fazia 2 s virarem 640 MB.
    #[test]
    fn bits_desperdicados_nunca_passam_do_cru() {
        let t = Tmp::new("flac-desperdicados");
        let mut s = 0x1234_5678_9abc_u64;
        let n = BLOCO * 5 + 77;
        let mut v = Vec::with_capacity(n * 2);
        for _ in 0..n {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let x = ((s >> 48) as i16 as i32) / 4 * 256;
            v.push(x);
            v.push(-x / 2 / 256 * 256);
        }
        let p = t.0.join("a.flac");
        let mut w = EscritorFlac::novo(&p, 96_000, 2, 24, &[], &[]).unwrap();
        w.escrever(&v).unwrap();
        w.terminar().unwrap();
        let tam = std::fs::metadata(&p).unwrap().len() as usize;
        assert!(
            tam < n * 2 * 3 + ENCHIMENTO + 64 * (n / BLOCO + 1) + 1024,
            "{tam} bytes"
        );
        assert_eq!(ler_tudo(&p).1, v, "amostras idênticas");
    }

    #[test]
    fn grava_exato_com_ultimo_bloco_curto_e_md5() {
        let t = Tmp::new("flac-grava");
        for (bits, canais, quadros) in [
            (16u32, 2usize, BLOCO * 3 + 123),
            (24, 2, BLOCO + 1),
            (16, 1, 777),
            (16, 2, LOTE * BLOCO * 2 + 5000),
        ] {
            let orig = amostras(quadros, canais, bits);
            let destino = t.0.join(format!("a{bits}-{canais}-{quadros}.flac"));
            let comentarios = [
                ("TITLE".to_string(), "Canção".to_string()),
                ("ARTIST".into(), "Fulano".into()),
            ];
            let capa = Imagem {
                tipo: 3,
                mime: "image/jpeg".into(),
                descricao: String::new(),
                dados: vec![0xFF, 0xD8, 1, 2],
            };
            let mut w = EscritorFlac::novo(
                &destino,
                44_100,
                canais,
                bits,
                &comentarios,
                std::slice::from_ref(&capa),
            )
            .unwrap();
            assert!(parcial_de(&destino).exists() && !destino.exists());
            // em pedaços de tamanho qualquer
            for pedaco in orig.chunks(10_007 * canais) {
                w.escrever(pedaco).unwrap();
            }
            w.terminar().unwrap();
            assert!(!parcial_de(&destino).exists());
            let (d, v) = ler_tudo(&destino);
            assert_eq!((d.taxa, d.canais, d.bits), (44_100, canais, Some(bits)));
            assert_eq!(v, orig, "{bits} bits, {canais} canais, {quadros} quadros");
            let c = core_audio::decodificar::conferir(&destino, &AtomicBool::new(false)).unwrap();
            assert!(c.integro(), "{}", c.problema());
            assert_eq!(c.md5_ok, Some(true));
            let tags = core_library::flac_comentario::ler(&destino).unwrap();
            assert_eq!(core_library::flac_comentario::valores(&tags, "title"), ["Canção"]);
            let f = lofty::read_from_path(&destino).unwrap();
            use lofty::file::TaggedFileExt;
            assert_eq!(f.primary_tag().unwrap().pictures().len(), 1);
        }
    }

    #[test]
    fn abandonado_nao_deixa_resto() {
        let t = Tmp::new("flac-abandona");
        let destino = t.0.join("x.flac");
        let mut w = EscritorFlac::novo(&destino, 48_000, 2, 16, &[], &[]).unwrap();
        w.escrever(&amostras(5000, 2, 16)).unwrap();
        drop(w);
        assert!(std::fs::read_dir(&t.0).unwrap().next().is_none());
        assert!(
            EscritorFlac::novo(&destino, 48_000, 2, 32, &[], &[]).is_err(),
            "32 bits fica de fora"
        );
    }

    #[test]
    fn regravar_wav_e_identico() {
        let t = Tmp::new("flac-wav");
        let wav = t.0.join("a.wav");
        let orig = amostras(10_000, 2, 16);
        crate::testes_comuns::wav(&wav, 44_100, 2, 16, &orig);
        let destino = t.0.join("a.flac");
        regravar(&wav, &destino, &[], &[], &AtomicBool::new(false)).unwrap();
        assert_eq!(ler_tudo(&destino).1, orig);
        let cancelado = regravar(&wav, &t.0.join("b.flac"), &[], &[], &AtomicBool::new(true));
        assert!(matches!(cancelado, Err(ErroRegravar::Cancelado)));
        assert!(!t.0.join("b.flac").exists() && !parcial_de(&t.0.join("b.flac")).exists());
    }
}
