//! Decodificação em fluxo: lê pacote a pacote e entrega `f32` intercalado, com o início e o fim exatos
//! da faixa (pre-skip do Opus, enchimento do último quadro). É isso que permite emendar faixas sem
//! intervalo. Fontes inteiras viram `f32` sem perder nada até 24 bits (ver `docs/R2.md`).

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::well_known::{CODEC_ID_ALAC, CODEC_ID_OPUS};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};
use symphonia_opus::OpusDecoder;

/// 2^-31: leva um inteiro alinhado à esquerda em 32 bits para [-1, 1) sem arredondar.
const ESCALA_I32: f32 = 1.0 / 2_147_483_648.0;

#[derive(Debug, thiserror::Error)]
pub enum ErroDecodificar {
    #[error("não consegui abrir o arquivo: {0}")]
    Abrir(#[from] std::io::Error),
    #[error("formato não reconhecido ou arquivo danificado: {0}")]
    Formato(String),
    #[error("o arquivo não tem faixa de áudio")]
    SemAudio,
    /// O arquivo abre, mas o app não sabe decodificar o que há dentro.
    #[error("codec não suportado: {0}")]
    SemCodec(String),
}

fn formato_err(e: SymError) -> ErroDecodificar {
    ErroDecodificar::Formato(e.to_string())
}

fn codecs() -> &'static CodecRegistry {
    use std::sync::LazyLock;
    static REG: LazyLock<CodecRegistry> = LazyLock::new(|| {
        let mut reg = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut reg);
        reg.register_audio_decoder::<OpusDecoder>();
        reg
    });
    &REG
}

fn ts_quadros(base: Option<TimeBase>, taxa: u32, ts: i64) -> i64 {
    match base {
        Some(b) if b.numer.get() == 1 && b.denom.get() == taxa => ts,
        Some(b) => (ts as f64 * f64::from(b.numer.get()) / f64::from(b.denom.get()) * f64::from(taxa)) as i64,
        None => ts,
    }
}

/// Bits por amostra do ALAC, lidos do `ALACSpecificConfig` (às vezes dentro de um átomo `alac`):
/// tamanho do quadro (4 bytes), versão (1) e então os bits (1).
fn bits_do_alac(extra: &[u8]) -> Option<u32> {
    let cfg = match extra.get(4..8) {
        Some(b"alac") => extra.get(12..)?,
        _ => extra,
    };
    let b = u32::from(*cfg.get(5)?);
    matches!(b, 16 | 20 | 24 | 32).then_some(b)
}

pub struct Decodificador {
    formato: Box<dyn FormatReader>,
    dec: Box<dyn AudioDecoder>,
    trilha: u32,
    base: Option<TimeBase>,
    pub taxa: u32,
    pub canais: usize,
    /// Bits da fonte inteira (16, 24…); `None` para fontes com perdas.
    pub bits: Option<u32>,
    /// Quadros da faixa, quando o contêiner sabe.
    pub quadros_total: Option<u64>,
    sem_perdas: bool,
    /// Quadros do começo ainda por descartar (atraso do codificador que os pacotes não cortaram).
    atraso: usize,
    algo_saiu: bool,
    /// Depois de uma busca: descartar até este carimbo de tempo.
    descartar_ate: Option<Timestamp>,
    tmp_i: Vec<i32>,
    tmp_f: Vec<f32>,
    /// Quadros já entregues desde o começo da faixa (ou desde a busca).
    pub posicao: u64,
}

impl Decodificador {
    pub fn abrir(caminho: &Path) -> Result<Self, ErroDecodificar> {
        let arquivo = File::open(caminho)?;
        let mss = MediaSourceStream::new(Box::new(arquivo), Default::default());
        let mut dica = Hint::new();
        if let Some(ext) = caminho.extension().and_then(|e| e.to_str()) {
            dica.with_extension(ext);
        }
        let formato = symphonia::default::get_probe()
            .probe(&dica, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(formato_err)?;
        let t = formato
            .default_track(TrackType::Audio)
            .ok_or(ErroDecodificar::SemAudio)?;
        let trilha = t.id;
        let atraso = t.delay.map_or(0, |d| d as usize);
        let base = t.time_base;
        let quadros_total = t.num_frames;
        let params = t
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or(ErroDecodificar::SemAudio)?
            .clone();
        let dec = codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(true))
            .map_err(|e| match e {
                SymError::Unsupported(q) => ErroDecodificar::SemCodec(q.to_string()),
                e => formato_err(e),
            })?;
        // o MP4 não informa os bits do ALAC (o FLAC e o PCM, sim): estão no "magic cookie"
        let bits = params.bits_per_sample.or_else(|| {
            (params.codec == CODEC_ID_ALAC)
                .then(|| params.extra_data.as_deref().and_then(bits_do_alac))
                .flatten()
        });
        let sem_perdas = bits.is_some() && params.codec != CODEC_ID_OPUS;
        Ok(Self {
            formato,
            dec,
            trilha,
            base,
            taxa: params.sample_rate.unwrap_or(0),
            canais: params.channels.as_ref().map_or(0, |c| c.count()),
            bits: if sem_perdas { bits } else { None },
            quadros_total,
            sem_perdas,
            atraso,
            algo_saiu: false,
            descartar_ate: None,
            tmp_i: Vec::new(),
            tmp_f: Vec::new(),
            posicao: 0,
        })
    }

    /// Duração em segundos, quando conhecida.
    pub fn duracao(&self) -> Option<f64> {
        let q = self.quadros_total?;
        (self.taxa > 0).then(|| q as f64 / f64::from(self.taxa))
    }

    fn ts_em_quadros(&self, ts: i64) -> i64 {
        ts_quadros(self.base, self.taxa, ts)
    }

    /// Acrescenta o próximo pedaço a `destino` e devolve quantos quadros entraram. `Ok(0)` é o fim.
    /// Pacote danificado no meio é pulado (como os players fazem); só um erro de leitura para tudo.
    pub fn ler(&mut self, destino: &mut Vec<f32>) -> Result<usize, ErroDecodificar> {
        let sem_perdas = self.sem_perdas;
        self.proximo(|buf, util, tmp_i, tmp_f| {
            if sem_perdas {
                buf.copy_to_vec_interleaved(&mut *tmp_i);
                destino.extend(tmp_i[util].iter().map(|&a| a as f32 * ESCALA_I32));
            } else {
                buf.copy_to_vec_interleaved(&mut *tmp_f);
                destino.extend_from_slice(&tmp_f[util]);
            }
        })
    }

    /// Como [`ler`](Self::ler), mas com as amostras inteiras exatas da fonte, nos bits dela (16 bits: de
    /// −32768 a 32767). Só para fontes sem perdas (`bits` presente): é o que permite regravar em FLAC sem
    /// mudar uma amostra.
    pub fn ler_inteiro(&mut self, destino: &mut Vec<i32>) -> Result<usize, ErroDecodificar> {
        let Some(bits) = self.bits.filter(|b| (1..=32).contains(b)) else {
            return Err(ErroDecodificar::Formato(
                "fonte com perdas não tem amostras inteiras".into(),
            ));
        };
        let deslocar = 32 - bits;
        self.proximo(|buf, util, tmp_i, _| {
            buf.copy_to_vec_interleaved(&mut *tmp_i);
            destino.extend(tmp_i[util].iter().map(|&a| a >> deslocar));
        })
    }

    /// O laço comum: acha o próximo pacote com áudio útil, corta o começo e o fim exatos e entrega o
    /// trecho (em amostras intercaladas) para `usar`. Devolve os quadros entregues; 0 é o fim.
    fn proximo(
        &mut self,
        mut usar: impl FnMut(
            &symphonia::core::audio::GenericAudioBufferRef<'_>,
            std::ops::Range<usize>,
            &mut Vec<i32>,
            &mut Vec<f32>,
        ),
    ) -> Result<usize, ErroDecodificar> {
        loop {
            let pacote = match self.formato.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) | Err(SymError::ResetRequired) => return Ok(0),
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(0),
                Err(e) => return Err(formato_err(e)),
            };
            if pacote.track_id != self.trilha {
                continue;
            }
            let buf = match self.dec.decode(&pacote) {
                Ok(b) => b,
                Err(SymError::DecodeError(_)) => continue,
                Err(e) => return Err(formato_err(e)),
            };
            let spec = buf.spec();
            self.taxa = spec.rate();
            self.canais = spec.channels().count();
            let c = self.canais;
            let quadros = buf.frames();
            let mut ini = usize::try_from(pacote.trim_start.get())
                .unwrap_or(usize::MAX)
                .min(quadros);
            let fim = quadros
                - usize::try_from(pacote.trim_end.get())
                    .unwrap_or(usize::MAX)
                    .min(quadros - ini);
            if !self.algo_saiu {
                // o atraso que o contêiner informa e o pacote não cortou sai daqui
                let resto = self.atraso.saturating_sub(ini);
                let extra = resto.min(fim - ini);
                self.atraso = resto - extra;
                ini += extra;
            }
            if let Some(alvo) = self.descartar_ate {
                let inicio_pacote = ts_quadros(self.base, self.taxa, pacote.pts.get());
                let falta = ts_quadros(self.base, self.taxa, alvo.get()) - inicio_pacote;
                if falta >= fim as i64 {
                    continue;
                }
                ini = ini.max(falta.max(0) as usize);
                self.descartar_ate = None;
            }
            if fim <= ini {
                continue;
            }
            self.algo_saiu = true;
            usar(&buf, ini * c..fim * c, &mut self.tmp_i, &mut self.tmp_f);
            let n = fim - ini;
            self.posicao += n as u64;
            return Ok(n);
        }
    }

    /// Vai para `segundos` com precisão de quadro. Devolve a posição alcançada, em quadros.
    pub fn buscar(&mut self, segundos: f64) -> Result<u64, ErroDecodificar> {
        let segundos = segundos.max(0.0);
        let tempo =
            Time::try_from_secs_f64(segundos).ok_or_else(|| ErroDecodificar::Formato("tempo inválido".into()))?;
        let r = self
            .formato
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: tempo,
                    track_id: Some(self.trilha),
                },
            )
            .map_err(formato_err)?;
        self.dec.reset();
        self.descartar_ate = Some(r.required_ts);
        // depois de uma busca o atraso inicial já não se aplica
        self.algo_saiu = true;
        self.atraso = 0;
        self.posicao = self.ts_em_quadros(r.required_ts.get()).max(0) as u64;
        Ok(self.posicao)
    }
}

/// Resultado de [`conferir`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conferencia {
    /// Quadros decodificados.
    pub quadros: u64,
    /// Quadros que o contêiner diz ter, quando sabe.
    pub quadros_esperados: Option<u64>,
    /// Pacotes que não decodificaram.
    pub pacotes_ruins: u32,
    /// MD5 do áudio conferido com o que o arquivo guarda (FLAC); `None` quando o formato não tem.
    pub md5_ok: Option<bool>,
}

impl Conferencia {
    /// O arquivo está inteiro: nenhum pacote ruim, o MD5 (se houver) bate e não falta áudio.
    pub fn integro(&self) -> bool {
        self.pacotes_ruins == 0
            && self.md5_ok != Some(false)
            && self.quadros > 0
            && self.quadros_esperados.is_none_or(|e| self.quadros + 1 >= e)
    }

    /// Por que reprovou, em português; vazio se está íntegro.
    pub fn problema(&self) -> String {
        if self.quadros == 0 {
            return "nenhum áudio decodificado".into();
        }
        if self.pacotes_ruins > 0 {
            return format!("{} trecho(s) danificado(s)", self.pacotes_ruins);
        }
        if self.md5_ok == Some(false) {
            return "o áudio não bate com o MD5 gravado no arquivo".into();
        }
        if let Some(e) = self.quadros_esperados
            && self.quadros + 1 < e
        {
            let falta = (e - self.quadros) as f64;
            return format!("arquivo cortado: faltam {falta:.0} amostras");
        }
        String::new()
    }
}

/// Decodifica o arquivo inteiro sem tocar, contando o que não decodificou e conferindo o MD5 do FLAC.
/// É a verificação de integridade da esteira; pula a conversão para `f32`.
pub fn conferir(caminho: &Path, cancelar: &std::sync::atomic::AtomicBool) -> Result<Conferencia, ErroDecodificar> {
    use std::sync::atomic::Ordering;
    let arquivo = File::open(caminho)?;
    let mss = MediaSourceStream::new(Box::new(arquivo), Default::default());
    let mut dica = Hint::new();
    if let Some(ext) = caminho.extension().and_then(|e| e.to_str()) {
        dica.with_extension(ext);
    }
    let mut formato = symphonia::default::get_probe()
        .probe(&dica, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(formato_err)?;
    let t = formato
        .default_track(TrackType::Audio)
        .ok_or(ErroDecodificar::SemAudio)?;
    let trilha = t.id;
    let esperados = t.num_frames;
    let params = t
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(ErroDecodificar::SemAudio)?
        .clone();
    let mut dec = codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default().verify(true))
        .map_err(formato_err)?;
    let mut c = Conferencia {
        quadros: 0,
        quadros_esperados: esperados,
        pacotes_ruins: 0,
        md5_ok: None,
    };
    loop {
        if cancelar.load(Ordering::Relaxed) {
            return Err(ErroDecodificar::Formato("cancelado".into()));
        }
        let pacote = match formato.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) | Err(SymError::ResetRequired) => break,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            // depois de um trecho ruim o leitor pode não achar o próximo quadro: conta e para
            Err(_) => {
                c.pacotes_ruins += 1;
                break;
            }
        };
        if pacote.track_id != trilha {
            continue;
        }
        match dec.decode(&pacote) {
            Ok(b) => c.quadros += b.frames() as u64,
            Err(SymError::DecodeError(_)) => c.pacotes_ruins += 1,
            Err(e) => return Err(formato_err(e)),
        }
    }
    c.md5_ok = dec.finalize().verify_ok;
    Ok(c)
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;

    /// WAV PCM com `quadros` amostras por canal, valores em rampa (para conferir cada amostra).
    pub fn wav(caminho: &Path, taxa: u32, canais: u16, bits: u16, quadros: u32) -> Vec<i32> {
        let bps = u32::from(bits / 8);
        let dados = quadros * u32::from(canais) * bps;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + dados).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&canais.to_le_bytes());
        v.extend_from_slice(&taxa.to_le_bytes());
        v.extend_from_slice(&(taxa * u32::from(canais) * bps).to_le_bytes());
        v.extend_from_slice(&(canais * bits / 8).to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&dados.to_le_bytes());
        let mut amostras = Vec::new();
        let max = (1i64 << (bits - 1)) - 1;
        for q in 0..quadros {
            for c in 0..canais {
                // rampa que usa todos os bits, diferente por canal
                let x = ((i64::from(q) * 7919 + i64::from(c) * 104_729) % (2 * max)) - max;
                amostras.push(x as i32);
                let b = (x as i32).to_le_bytes();
                v.extend_from_slice(&b[..bits as usize / 8]);
            }
        }
        std::fs::write(caminho, v).unwrap();
        amostras
    }

    pub fn dir(nome: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("audiophile-audio-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn tudo(d: &mut Decodificador) -> Vec<f32> {
        let mut v = Vec::new();
        while d.ler(&mut v).unwrap() > 0 {}
        v
    }

    #[test]
    fn wav_24_bits_chega_exato_em_f32() {
        let d = dir("dec24");
        let p = d.join("a.wav");
        let orig = wav(&p, 96_000, 2, 24, 20_000);
        let mut dec = Decodificador::abrir(&p).unwrap();
        assert_eq!((dec.taxa, dec.canais, dec.bits), (96_000, 2, Some(24)));
        let v = tudo(&mut dec);
        assert_eq!(v.len(), orig.len());
        for (i, (&f, &o)) in v.iter().zip(&orig).enumerate() {
            // f32 → 24 bits de volta, sem arredondar
            let volta = (f * 8_388_608.0) as i32;
            assert_eq!(volta, o, "amostra {i}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn inteiro_exato_em_16_e_24_bits() {
        let d = dir("int");
        for bits in [16u16, 24] {
            let p = d.join(format!("a{bits}.wav"));
            let orig = wav(&p, 44_100, 2, bits, 30_000);
            let mut dec = Decodificador::abrir(&p).unwrap();
            let mut v = Vec::new();
            while dec.ler_inteiro(&mut v).unwrap() > 0 {}
            assert_eq!(v, orig, "{bits} bits");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bits_do_alac_no_cookie() {
        let mut cfg = vec![0, 0, 16, 0, 0, 24];
        assert_eq!(bits_do_alac(&cfg), Some(24));
        let mut atomo = vec![0, 0, 0, 36];
        atomo.extend_from_slice(b"alac");
        atomo.extend_from_slice(&[0; 4]);
        cfg[5] = 16;
        atomo.extend_from_slice(&cfg);
        assert_eq!(bits_do_alac(&atomo), Some(16));
        assert_eq!(bits_do_alac(&[1, 2]), None);
    }

    #[test]
    fn busca_cai_no_quadro_certo() {
        let d = dir("busca");
        let p = d.join("a.wav");
        let orig = wav(&p, 48_000, 2, 16, 96_000);
        let mut dec = Decodificador::abrir(&p).unwrap();
        assert!((dec.duracao().unwrap() - 2.0).abs() < 1e-9);
        let pos = dec.buscar(1.25).unwrap();
        assert_eq!(pos, 60_000);
        let mut v = Vec::new();
        dec.ler(&mut v).unwrap();
        let primeira = (v[0] * 32_768.0) as i32;
        assert_eq!(primeira, orig[60_000 * 2]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
