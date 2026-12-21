//! Gravador de Opus (A11 do plano): a libopus 1.3.1 (`unsafe-libopus`, a própria libopus traduzida
//! para Rust, sem compilador C) e o Ogg/OpusTags escritos aqui. Mesmos ajustes que o Audiophile em
//! Python pedia ao ffmpeg: taxa média (160k), VBR sem restrição, complexidade 10, aplicação "audio",
//! quadros de 20 ms.
//!
//! Entra áudio em `f32` intercalado na taxa da fonte; sai Ogg Opus a 48 kHz. Fonte em outra taxa passa
//! pelo `rubato` (FFT síncrono). O pre-skip é o atraso do codificador e o último grânulo corta o
//! preenchimento do fim, então o arquivo decodificado tem exatamente a duração da fonte.
//! Com 3 a 8 canais usa o mapeamento 1 (surround do Vorbis), reordenando os canais da ordem do WAV.

use std::fs::File;
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler};

use crate::flac::{Imagem, corpo_imagem};
use crate::ogg::{self, EscritorOgg, OpusTags};

/// Quadro de 20 ms a 48 kHz.
const QUADRO: usize = 960;
/// Uma página por segundo, como o ffmpeg.
const POR_PAGINA: u64 = 48_000;
/// Maior pacote que a libopus pode devolver por fluxo (1275) vezes os fluxos de 8 canais, com folga.
const PACOTE_MAX: usize = 1275 * 8 + 64;

fn erro(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

fn erro_opus(codigo: i32) -> io::Error {
    erro(format!("libopus: {}", unsafe_libopus::opus_strerror(codigo)))
}

/// Ordem dos canais da família 1 (Vorbis) a partir da ordem do WAV, para 3 a 8 canais:
/// `vorbis[i] = wav[ORDEM[n][i]]`.
fn ordem_vorbis(canais: usize) -> &'static [usize] {
    match canais {
        3 => &[0, 2, 1],                // L R C → L C R
        4 => &[0, 1, 2, 3],             // L R RL RR
        5 => &[0, 2, 1, 3, 4],          // L R C RL RR → L C R RL RR
        6 => &[0, 2, 1, 4, 5, 3],       // L R C LFE RL RR → L C R RL RR LFE
        7 => &[0, 2, 1, 5, 6, 4, 3],    // L R C LFE RC SL SR → L C R SL SR RC LFE
        8 => &[0, 2, 1, 6, 7, 4, 5, 3], // L R C LFE RL RR SL SR → L C R SL SR RL RR LFE
        _ => &[],
    }
}

enum Codificador {
    Um(*mut unsafe_libopus::OpusEncoder),
    Varios(*mut unsafe_libopus::OpusMSEncoder),
}

// a libopus não guarda nada ligado à linha de execução que criou o codificador
unsafe impl Send for Codificador {}

impl Codificador {
    fn ctl(&mut self, pedido: i32, valor: i32) -> io::Result<()> {
        let r = unsafe {
            match self {
                Codificador::Um(e) => {
                    unsafe_libopus::opus_encoder_ctl_impl(*e, pedido, unsafe_libopus::varargs!(valor))
                }
                Codificador::Varios(e) => {
                    unsafe_libopus::opus_multistream_encoder_ctl_impl(*e, pedido, unsafe_libopus::varargs!(valor))
                }
            }
        };
        if r == unsafe_libopus::OPUS_OK {
            Ok(())
        } else {
            Err(erro_opus(r))
        }
    }

    fn atraso(&mut self) -> io::Result<i32> {
        let mut v = 0i32;
        let r = unsafe {
            match self {
                Codificador::Um(e) => unsafe_libopus::opus_encoder_ctl_impl(
                    *e,
                    unsafe_libopus::OPUS_GET_LOOKAHEAD_REQUEST,
                    unsafe_libopus::varargs!(&mut v),
                ),
                Codificador::Varios(e) => unsafe_libopus::opus_multistream_encoder_ctl_impl(
                    *e,
                    unsafe_libopus::OPUS_GET_LOOKAHEAD_REQUEST,
                    unsafe_libopus::varargs!(&mut v),
                ),
            }
        };
        if r == unsafe_libopus::OPUS_OK {
            Ok(v)
        } else {
            Err(erro_opus(r))
        }
    }

    fn codificar(&mut self, quadro: &[f32], saida: &mut [u8]) -> io::Result<usize> {
        debug_assert_eq!(quadro.len() % QUADRO, 0);
        let n = unsafe {
            match self {
                Codificador::Um(e) => unsafe_libopus::opus_encode_float(
                    *e,
                    quadro.as_ptr(),
                    QUADRO as i32,
                    saida.as_mut_ptr(),
                    saida.len() as i32,
                ),
                Codificador::Varios(e) => unsafe_libopus::opus_multistream_encode_float(
                    *e,
                    quadro.as_ptr(),
                    QUADRO as i32,
                    saida.as_mut_ptr(),
                    saida.len() as i32,
                ),
            }
        };
        if n < 0 { Err(erro_opus(n)) } else { Ok(n as usize) }
    }
}

impl Drop for Codificador {
    fn drop(&mut self) {
        unsafe {
            match self {
                Codificador::Um(e) => unsafe_libopus::opus_encoder_destroy(*e),
                Codificador::Varios(e) => unsafe_libopus::opus_multistream_encoder_destroy(*e),
            }
        }
    }
}

/// Ajustes do codificador.
#[derive(Debug, Clone, Copy)]
pub struct Ajustes {
    /// Bits por segundo (160 000 = "160k").
    pub taxa_bits: i32,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes { taxa_bits: 160_000 }
    }
}

/// Reamostragem para 48 kHz em fluxo.
struct Reamostrador {
    fft: Fft<f32>,
    canais: usize,
    entrada: Vec<f32>,
    saida: Vec<f32>,
    /// Quadros de atraso do reamostrador ainda a descartar.
    descartar: usize,
    /// Quadros de 48 kHz que a fonte inteira dá (o resto é preenchimento).
    taxa: u32,
    recebidos: u64,
    entregues: u64,
}

impl Reamostrador {
    fn novo(taxa: u32, canais: usize) -> io::Result<Self> {
        let fft = Fft::<f32>::new(taxa as usize, 48_000, 1024, canais, FixedSync::Input)
            .map_err(|e| erro(format!("reamostragem: {e}")))?;
        let descartar = fft.output_delay();
        let max = fft.output_frames_max();
        Ok(Reamostrador {
            fft,
            canais,
            entrada: Vec::new(),
            saida: vec![0.0; max * canais],
            descartar,
            taxa,
            recebidos: 0,
            entregues: 0,
        })
    }

    /// Quadros de 48 kHz que correspondem a tudo que entrou.
    fn alvo(&self) -> u64 {
        self.recebidos * 48_000 / u64::from(self.taxa)
    }

    fn rodar(&mut self, quadros_entrada: usize, parcial: Option<usize>, destino: &mut Vec<f32>) -> io::Result<usize> {
        let c = self.canais;
        let fonte = InterleavedSlice::new(&self.entrada[..], c, quadros_entrada).map_err(|e| erro(e.to_string()))?;
        let cap = self.saida.len() / c;
        let mut alvo = InterleavedSlice::new_mut(&mut self.saida[..], c, cap).map_err(|e| erro(e.to_string()))?;
        let ix = Indexing {
            input_offset: 0,
            output_offset: 0,
            partial_len: parcial,
            active_channels_mask: None,
        };
        let (usados, saiu) = self
            .fft
            .process_into_buffer(&fonte, &mut alvo, Some(&ix))
            .map_err(|e| erro(format!("reamostragem: {e}")))?;
        let pular = self.descartar.min(saiu);
        self.descartar -= pular;
        destino.extend_from_slice(&self.saida[pular * c..saiu * c]);
        self.entregues += (saiu - pular) as u64;
        Ok(usados.min(quadros_entrada))
    }

    fn empurrar(&mut self, amostras: &[f32], destino: &mut Vec<f32>) -> io::Result<()> {
        self.recebidos += (amostras.len() / self.canais) as u64;
        self.entrada.extend_from_slice(amostras);
        loop {
            let precisa = self.fft.input_frames_next();
            if self.entrada.len() / self.canais < precisa {
                return Ok(());
            }
            let usados = self.rodar(precisa, None, destino)?;
            self.entrada.drain(..usados * self.canais);
        }
    }

    /// Esvazia o reamostrador: o que falta sai com zeros atrás, cortado na duração exata.
    fn terminar(&mut self, destino: &mut Vec<f32>) -> io::Result<()> {
        let alvo = self.alvo();
        let inicio = destino.len();
        let mut voltas = 0;
        while self.entregues < alvo {
            let tem = self.entrada.len() / self.canais;
            let precisa = self.fft.input_frames_next();
            self.entrada.resize(precisa * self.canais, 0.0);
            self.rodar(precisa, Some(tem.min(precisa)), destino)?;
            self.entrada.clear();
            voltas += 1;
            if voltas > 64 {
                return Err(erro("o reamostrador não esvaziou"));
            }
        }
        // corta o que passou da duração exata
        let sobra = (self.entregues - alvo) as usize;
        let fim = destino.len() - sobra * self.canais;
        destino.truncate(fim.max(inicio));
        self.entregues = alvo;
        Ok(())
    }
}

/// Grava um Ogg Opus. Escreve em `nome.part.opus` e só renomeia em [`terminar`](Self::terminar); se for
/// abandonado no meio, o parcial é apagado.
pub struct EscritorOpus {
    cod: Codificador,
    ogg: Option<EscritorOgg<BufWriter<File>>>,
    parcial: PathBuf,
    destino: PathBuf,
    canais: usize,
    ordem: &'static [usize],
    reamostrar: Option<Reamostrador>,
    /// Amostras a 48 kHz esperando completar um quadro.
    a48: Vec<f32>,
    pre_skip: u64,
    /// Quadros (de 48 kHz) já codificados, contando o pre-skip.
    codificados: u64,
    /// Quadros de áudio de verdade a 48 kHz recebidos.
    reais: u64,
    na_pagina: u64,
    /// Bytes de áudio já codificados.
    bytes: u64,
    pacote: Vec<u8>,
    terminado: bool,
}

impl EscritorOpus {
    /// `comentarios` vão no `OpusTags` como estão (sem `METADATA_BLOCK_PICTURE`: as `imagens` viram esse
    /// campo).
    pub fn novo(
        destino: &Path,
        taxa: u32,
        canais: usize,
        ajustes: Ajustes,
        comentarios: &[(String, String)],
        imagens: &[Imagem],
    ) -> io::Result<Self> {
        if !(1..=8).contains(&canais) {
            return Err(erro(format!("o Opus aceita de 1 a 8 canais (a fonte tem {canais})")));
        }
        if taxa == 0 {
            return Err(erro("taxa de amostragem zero"));
        }
        let mut st = 0i32;
        let mut mapa = [0u8; 8];
        let (mut fluxos, mut acoplados) = (1i32, 0i32);
        let mut cod = if canais <= 2 {
            let e = unsafe {
                unsafe_libopus::opus_encoder_create(
                    48_000,
                    canais as i32,
                    unsafe_libopus::OPUS_APPLICATION_AUDIO,
                    &mut st,
                )
            };
            if e.is_null() || st != unsafe_libopus::OPUS_OK {
                return Err(erro_opus(st));
            }
            Codificador::Um(e)
        } else {
            let e = unsafe {
                unsafe_libopus::opus_multistream_surround_encoder_create(
                    48_000,
                    canais as i32,
                    1,
                    &mut fluxos,
                    &mut acoplados,
                    mapa.as_mut_ptr(),
                    unsafe_libopus::OPUS_APPLICATION_AUDIO,
                    &mut st,
                )
            };
            if e.is_null() || st != unsafe_libopus::OPUS_OK {
                return Err(erro_opus(st));
            }
            Codificador::Varios(e)
        };
        cod.ctl(unsafe_libopus::OPUS_SET_BITRATE_REQUEST, ajustes.taxa_bits)?;
        cod.ctl(unsafe_libopus::OPUS_SET_VBR_REQUEST, 1)?;
        cod.ctl(unsafe_libopus::OPUS_SET_VBR_CONSTRAINT_REQUEST, 0)?;
        cod.ctl(unsafe_libopus::OPUS_SET_COMPLEXITY_REQUEST, 10)?;
        let pre_skip = cod.atraso()?.max(0) as u64;

        let mut cabeca = Vec::with_capacity(21 + canais);
        cabeca.extend_from_slice(b"OpusHead");
        cabeca.push(1);
        cabeca.push(canais as u8);
        cabeca.extend_from_slice(&(pre_skip as u16).to_le_bytes());
        cabeca.extend_from_slice(&taxa.to_le_bytes());
        cabeca.extend_from_slice(&0i16.to_le_bytes()); // ganho de saída: o ReplayGain vai nas tags
        if canais <= 2 {
            cabeca.push(0);
        } else {
            cabeca.push(1);
            cabeca.push(fluxos as u8);
            cabeca.push(acoplados as u8);
            cabeca.extend_from_slice(&mapa[..canais]);
        }

        let tags = OpusTags {
            fornecedor: format!("Audiophile, {}", unsafe_libopus::opus_get_version_string()).into_bytes(),
            linhas: linhas_tags(comentarios, imagens),
            guardar: Vec::new(),
        };

        let parcial = ogg::parcial_de(destino);
        let arquivo = File::create(&parcial)?;
        let serie = serie_de(destino);
        let mut og = EscritorOgg::novo(BufWriter::with_capacity(1 << 16, arquivo), serie);
        let r = (|| {
            og.pacote(&cabeca, 0)?;
            og.fluir(false)?;
            og.pacote(&tags.pacote(ogg::FOLGA), 0)?;
            og.fluir(false)
        })();
        if let Err(e) = r {
            let _ = std::fs::remove_file(&parcial);
            return Err(e);
        }
        let reamostrar = if taxa == 48_000 {
            None
        } else {
            match Reamostrador::novo(taxa, canais) {
                Ok(r) => Some(r),
                Err(e) => {
                    let _ = std::fs::remove_file(&parcial);
                    return Err(e);
                }
            }
        };
        Ok(EscritorOpus {
            cod,
            ogg: Some(og),
            parcial,
            destino: destino.to_path_buf(),
            canais,
            ordem: ordem_vorbis(canais),
            reamostrar,
            a48: Vec::new(),
            pre_skip,
            codificados: 0,
            reais: 0,
            na_pagina: 0,
            bytes: 0,
            pacote: vec![0; PACOTE_MAX],
            terminado: false,
        })
    }

    /// Pre-skip gravado no cabeçalho (quadros de 48 kHz).
    pub fn pre_skip(&self) -> u64 {
        self.pre_skip
    }

    /// Mais áudio, intercalado, na taxa da fonte.
    pub fn escrever(&mut self, amostras: &[f32]) -> io::Result<()> {
        let antes = self.a48.len();
        match self.reamostrar.as_mut() {
            Some(r) => r.empurrar(amostras, &mut self.a48)?,
            None => self.a48.extend_from_slice(amostras),
        }
        self.reais += ((self.a48.len() - antes) / self.canais) as u64;
        self.codificar_prontos(None)
    }

    /// Codifica os quadros inteiros que esperam. `final_`: no fim, o grânulo exato da fonte; os pacotes
    /// que passam dele (o preenchimento) ficam todos na última página, cujo grânulo corta o excesso.
    fn codificar_prontos(&mut self, final_: Option<u64>) -> io::Result<()> {
        let por_quadro = QUADRO * self.canais;
        let inteiros = self.a48.len() / por_quadro * por_quadro;
        let mut quadro = vec![0f32; por_quadro];
        for i in (0..inteiros).step_by(por_quadro) {
            let bloco = &self.a48[i..i + por_quadro];
            if self.ordem.is_empty() {
                quadro.copy_from_slice(bloco);
            } else {
                for (q, f) in quadro
                    .chunks_exact_mut(self.canais)
                    .zip(bloco.chunks_exact(self.canais))
                {
                    for (j, &de) in self.ordem.iter().enumerate() {
                        q[j] = f[de];
                    }
                }
            }
            let n = self.cod.codificar(&quadro, &mut self.pacote)?;
            self.bytes += n as u64;
            let fim_do_pacote = self.codificados + QUADRO as u64;
            let og = self.ogg.as_mut().expect("aberto");
            match final_ {
                Some(f) if fim_do_pacote > f => {
                    // primeiro pacote de preenchimento: fecha a página das reais antes
                    if self.codificados <= f && og.pendente() {
                        og.fluir(false)?;
                    }
                    og.pacote(&self.pacote[..n], f as i64)?;
                }
                _ => {
                    og.pacote(&self.pacote[..n], fim_do_pacote as i64)?;
                    self.na_pagina += QUADRO as u64;
                    if self.na_pagina >= POR_PAGINA {
                        og.fluir(false)?;
                        self.na_pagina = 0;
                    }
                }
            }
            self.codificados = fim_do_pacote;
        }
        self.a48.drain(..inteiros);
        Ok(())
    }

    /// Põe no disco o que já foi codificado e diz quantos bytes o arquivo parcial tem: quem toca enquanto a conversão
    /// anda lê até aí.
    pub fn escoar(&mut self) -> io::Result<u64> {
        self.ogg.as_mut().expect("aberto").escoar()
    }

    /// Bytes de áudio já codificados (perto do tamanho do arquivo).
    pub fn escritos(&self) -> u64 {
        self.bytes
    }

    /// O arquivo que está sendo escrito (vira o destino em [`terminar`](Self::terminar)).
    pub fn parcial(&self) -> &Path {
        &self.parcial
    }

    /// Fecha o arquivo: esvazia o reamostrador, completa o atraso do codificador com silêncio, grava a
    /// última página com o grânulo exato e renomeia para o nome final.
    pub fn terminar(mut self) -> io::Result<PathBuf> {
        if let Some(mut r) = self.reamostrar.take() {
            let antes = self.a48.len();
            r.terminar(&mut self.a48)?;
            self.reais += ((self.a48.len() - antes) / self.canais) as u64;
        }
        let final_ = self.pre_skip + self.reais;
        // o atraso do codificador e o resto do último quadro: silêncio, cortado pelo grânulo
        let pendentes = (self.a48.len() / self.canais) as u64;
        let precisa = final_.saturating_sub(self.codificados).max(pendentes).max(1);
        let completar = (precisa as usize).div_ceil(QUADRO) * QUADRO;
        self.a48.resize(completar * self.canais, 0.0);
        self.codificar_prontos(Some(final_))?;
        let mut og = self.ogg.take().expect("aberto");
        og.fluir(true)?;
        let arquivo = og.terminar()?.into_inner().map_err(|e| e.into_error())?;
        arquivo.sync_all()?;
        drop(arquivo);
        if self.parcial != self.destino {
            std::fs::rename(&self.parcial, &self.destino)?;
        }
        self.terminado = true;
        Ok(self.destino.clone())
    }
}

impl Drop for EscritorOpus {
    fn drop(&mut self) {
        if !self.terminado {
            self.ogg.take();
            let _ = std::fs::remove_file(&self.parcial);
        }
    }
}

/// Número de série do fluxo: derivado do nome (estável, e diferente entre arquivos).
fn serie_de(destino: &Path) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in destino.to_string_lossy().bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    h
}

/// As linhas do `OpusTags`: os comentários (menos imagens antigas) e as imagens em
/// `METADATA_BLOCK_PICTURE`.
pub fn linhas_tags(comentarios: &[(String, String)], imagens: &[Imagem]) -> Vec<Vec<u8>> {
    let mut v: Vec<Vec<u8>> = comentarios
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("METADATA_BLOCK_PICTURE") && !k.eq_ignore_ascii_case("COVERART"))
        .map(|(k, val)| format!("{}={val}", k.to_ascii_uppercase()).into_bytes())
        .collect();
    for im in imagens {
        let b64 = base64::engine::general_purpose::STANDARD.encode(corpo_imagem(im));
        v.push(format!("METADATA_BLOCK_PICTURE={b64}").into_bytes());
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;
    use core_audio::decodificar::Decodificador;

    fn seno(taxa: u32, canais: usize, quadros: usize, hz: f32) -> Vec<f32> {
        let mut v = Vec::with_capacity(quadros * canais);
        for i in 0..quadros {
            let s = (i as f32 * hz * std::f32::consts::TAU / taxa as f32).sin() * 0.5;
            for c in 0..canais {
                v.push(if c % 2 == 0 { s } else { -s });
            }
        }
        v
    }

    fn gravar(destino: &Path, taxa: u32, canais: usize, amostras: &[f32], tags: &[(String, String)]) -> PathBuf {
        let mut e = EscritorOpus::novo(destino, taxa, canais, Ajustes::default(), tags, &[]).unwrap();
        // pedaços de tamanho estranho, como o decodificador entrega
        for p in amostras.chunks(4093 * canais) {
            e.escrever(p).unwrap();
        }
        e.terminar().unwrap()
    }

    fn decodificar(p: &Path) -> (u32, usize, Vec<f32>) {
        let mut d = Decodificador::abrir(p).unwrap();
        let mut v = Vec::new();
        while d.ler(&mut v).unwrap() > 0 {}
        (d.taxa, d.canais, v)
    }

    /// Quadros que o ffmpeg decodifica (respeita o pre-skip e o corte do fim pelo grânulo).
    fn quadros_ffmpeg(p: &Path, canais: usize) -> Option<usize> {
        let ff = crate::ffmpeg::achar()?;
        let out = std::process::Command::new(ff)
            .args(["-v", "error", "-i"])
            .arg(p)
            .args(["-f", "f32le", "-"])
            .output()
            .ok()?;
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        Some(out.stdout.len() / 4 / canais)
    }

    /// Melhor correlação entre a fonte (já em 48 kHz) e o decodificado, num atraso de até ±64 quadros.
    fn correlacao(a: &[f32], b: &[f32]) -> f32 {
        let n = a.len().min(b.len());
        (-64i64..=64)
            .map(|d| {
                let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
                for (i, &xa) in a.iter().enumerate().take(n.saturating_sub(2000)).skip(2000) {
                    let j = i as i64 + d;
                    if j < 0 || j as usize >= b.len() {
                        continue;
                    }
                    let (x, y) = (f64::from(xa), f64::from(b[j as usize]));
                    ab += x * y;
                    aa += x * x;
                    bb += y * y;
                }
                (ab / (aa.sqrt() * bb.sqrt()).max(1e-12)) as f32
            })
            .fold(f32::MIN, f32::max)
    }

    #[test]
    fn duracao_exata_e_som_parecido_a_48k() {
        let t = Tmp::new("opus-48");
        let fonte = seno(48_000, 2, 48_000 + 123, 1000.0);
        let p = gravar(&t.0.join("a.opus"), 48_000, 2, &fonte, &[]);
        assert!(!ogg::parcial_de(&p).exists());
        let (taxa, canais, dec) = decodificar(&p);
        assert_eq!((taxa, canais), (48_000, 2));
        if let Some(n) = quadros_ffmpeg(&p, 2) {
            assert_eq!(n, 48_123, "o ffmpeg tira o pre-skip e o fim pelo grânulo");
        }
        let esq: Vec<f32> = fonte.iter().step_by(2).copied().collect();
        let dec_esq: Vec<f32> = dec.iter().step_by(2).copied().collect();
        let c = correlacao(&esq, &dec_esq);
        assert!(c > 0.99, "correlação {c}");
    }

    #[test]
    fn reamostra_44k_com_duracao_exata() {
        let t = Tmp::new("opus-44");
        let quadros = 44_100 * 2 + 777;
        let fonte = seno(44_100, 2, quadros, 440.0);
        let p = gravar(&t.0.join("b.opus"), 44_100, 2, &fonte, &[]);
        let esperado = quadros * 48_000 / 44_100;
        if let Some(n) = quadros_ffmpeg(&p, 2) {
            assert_eq!(n, esperado);
        }
        let ref48 = seno(48_000, 1, esperado, 440.0);
        let (_, _, dec) = decodificar(&p);
        let dec_esq: Vec<f32> = dec.iter().step_by(2).copied().collect();
        let c = correlacao(&ref48, &dec_esq);
        assert!(c > 0.99, "correlação {c}");
        // o cabeçalho guarda a taxa original
        let bytes = std::fs::read(&p).unwrap();
        let i = bytes.windows(8).position(|w| w == b"OpusHead").unwrap();
        assert_eq!(u32::from_le_bytes(bytes[i + 12..i + 16].try_into().unwrap()), 44_100);
    }

    #[test]
    fn mono_curto_e_vazio() {
        let t = Tmp::new("opus-curto");
        let p = gravar(&t.0.join("c.opus"), 48_000, 1, &seno(48_000, 1, 100, 300.0), &[]);
        if let Some(n) = quadros_ffmpeg(&p, 1) {
            assert_eq!(n, 100);
        }
        let v = gravar(&t.0.join("v.opus"), 22_050, 1, &[], &[]);
        if let Some(n) = quadros_ffmpeg(&v, 1) {
            assert_eq!(n, 0);
        }
    }

    #[test]
    fn surround_5_1_na_ordem_do_vorbis() {
        let t = Tmp::new("opus-51");
        // só o canal central (3º no WAV) com som
        let quadros = 48_000;
        let mut fonte = vec![0f32; quadros * 6];
        for i in 0..quadros {
            fonte[i * 6 + 2] = (i as f32 * 500.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5;
        }
        let p = gravar(&t.0.join("s.opus"), 48_000, 6, &fonte, &[]);
        let bytes = std::fs::read(&p).unwrap();
        let i = bytes.windows(8).position(|w| w == b"OpusHead").unwrap();
        assert_eq!(bytes[i + 9], 6);
        assert_eq!(bytes[i + 18], 1, "família 1");
        let Some(ff) = crate::ffmpeg::achar() else { return };
        // o ffmpeg devolve na ordem do WAV: a energia tem de estar no 3º canal
        let out = std::process::Command::new(ff)
            .args(["-v", "error", "-i"])
            .arg(&p)
            .args(["-f", "f32le", "-"])
            .output()
            .unwrap();
        let am: Vec<f32> = out
            .stdout
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        let energia = |c: usize| am.iter().skip(c).step_by(6).map(|x| x * x).sum::<f32>();
        let centro = energia(2);
        for c in [0, 1, 3, 4, 5] {
            assert!(
                energia(c) < centro * 0.01,
                "canal {c}: {} vs centro {centro}",
                energia(c)
            );
        }
    }

    #[test]
    fn tags_e_capa_e_troca_no_lugar_e_inteira() {
        let t = Tmp::new("opus-tags");
        let capa = Imagem {
            tipo: 3,
            mime: "image/png".into(),
            descricao: String::new(),
            dados: png_2x3(),
        };
        let tags = vec![
            ("title".to_string(), "Ação".to_string()),
            ("METADATA_BLOCK_PICTURE".into(), "velha".into()),
        ];
        let mut e = EscritorOpus::novo(&t.0.join("t.opus"), 48_000, 2, Ajustes::default(), &tags, &[capa]).unwrap();
        e.escrever(&seno(48_000, 2, 96_000, 800.0)).unwrap();
        let p = e.terminar().unwrap();
        let lidas = ogg::ler_tags(&p).unwrap();
        assert!(String::from_utf8_lossy(&lidas.fornecedor).contains("libopus"));
        assert_eq!(lidas.linhas[0], "TITLE=Ação".as_bytes());
        assert_eq!(
            lidas.linhas.len(),
            2,
            "a imagem velha do comentário não passa; a nova sim"
        );
        let pic = String::from_utf8(lidas.linhas[1].clone()).unwrap();
        let corpo = base64::engine::general_purpose::STANDARD
            .decode(pic.strip_prefix("METADATA_BLOCK_PICTURE=").unwrap())
            .unwrap();
        assert_eq!(u32::from_be_bytes(corpo[0..4].try_into().unwrap()), 3);
        let fim_mime = 8 + 9;
        assert_eq!(&corpo[8..fim_mime], b"image/png");
        // descrição vazia (4 bytes de tamanho), depois largura e altura
        let dims = fim_mime + 4;
        assert_eq!(u32::from_be_bytes(corpo[dims..dims + 4].try_into().unwrap()), 2);
        assert_eq!(u32::from_be_bytes(corpo[dims + 4..dims + 8].try_into().unwrap()), 3);

        let tamanho = std::fs::metadata(&p).unwrap().len();
        let antes = std::fs::read(&p).unwrap();
        // pequena: cabe na folga, o arquivo não muda de tamanho e o áudio fica igual
        assert!(
            ogg::editar_tags(&p, |l| {
                l.push(b"R128_TRACK_GAIN=-1234".to_vec());
                true
            })
            .unwrap()
        );
        let depois = std::fs::read(&p).unwrap();
        assert_eq!(depois.len() as u64, tamanho);
        let audio = antes.len() - 20_000;
        assert_eq!(antes[audio..], depois[audio..], "as páginas de áudio não mudam");
        assert!(
            ogg::ler_tags(&p)
                .unwrap()
                .linhas
                .iter()
                .any(|l| l == b"R128_TRACK_GAIN=-1234")
        );
        // grande: não cabe, regrava inteiro e continua tocando inteiro
        let enorme = format!("COMMENT={}", "x".repeat(5000));
        assert!(
            ogg::editar_tags(&p, |l| {
                l.push(enorme.clone().into_bytes());
                true
            })
            .unwrap()
        );
        assert!(std::fs::metadata(&p).unwrap().len() > tamanho + 4000);
        let l = ogg::ler_tags(&p).unwrap().linhas;
        assert!(l.iter().any(|x| x == enorme.as_bytes()) && l.iter().any(|x| x == b"R128_TRACK_GAIN=-1234"));
        if let Some(n) = quadros_ffmpeg(&p, 2) {
            assert_eq!(n, 96_000);
        }
        assert!(!ogg::editar_tags(&p, |_| false).unwrap(), "sem mudança não grava");
    }

    #[test]
    fn abandonado_nao_deixa_resto() {
        let t = Tmp::new("opus-abandono");
        let destino = t.0.join("x.opus");
        let mut e = EscritorOpus::novo(&destino, 44_100, 2, Ajustes::default(), &[], &[]).unwrap();
        e.escrever(&seno(44_100, 2, 10_000, 100.0)).unwrap();
        assert!(ogg::parcial_de(&destino).exists());
        drop(e);
        assert!(!ogg::parcial_de(&destino).exists() && !destino.exists());
    }

    /// PNG de 2×3 pixels.
    pub(crate) fn png_2x3() -> Vec<u8> {
        let img = image::RgbImage::from_pixel(2, 3, image::Rgb([200, 10, 10]));
        let mut v = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut io::Cursor::new(&mut v), image::ImageFormat::Png)
            .unwrap();
        v
    }
}
