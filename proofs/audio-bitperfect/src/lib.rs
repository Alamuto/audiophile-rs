//! Prova 2 da R0: decodificar FLAC e Opus sem intervalo e entregar à saída exclusiva sem mexer num bit.
//!
//! O caminho é curto de propósito: decodificador → fila sem intervalo → empacotador → buffer do WASAPI.
//! Nada de volume digital, mixagem, reamostragem ou *dither* no meio. O que chega ao dispositivo é o
//! que estava no arquivo, e os testes conferem isso amostra por amostra (teste de anulação).

use std::fmt;
use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia_opus::OpusDecoder;

#[cfg(windows)]
pub mod saida;

/// Amostras decodificadas, intercaladas.
#[derive(Clone, PartialEq)]
pub enum Amostras {
    /// Fonte sem perdas (FLAC, WAV): inteiros alinhados à esquerda em 32 bits (o bit mais alto é o sinal).
    /// Uma fonte de 16 bits tem os 16 bits de baixo sempre zerados.
    Inteiras(Vec<i32>),
    /// Fonte com perdas (Opus): o decodificador produz ponto flutuante.
    Flutuantes(Vec<f32>),
}

impl Amostras {
    pub fn len(&self) -> usize {
        match self {
            Self::Inteiras(v) => v.len(),
            Self::Flutuantes(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl fmt::Debug for Amostras {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inteiras(v) => write!(f, "Inteiras({} amostras)", v.len()),
            Self::Flutuantes(v) => write!(f, "Flutuantes({} amostras)", v.len()),
        }
    }
}

/// Uma faixa decodificada inteira.
#[derive(Clone, Debug, PartialEq)]
pub struct Faixa {
    pub taxa: u32,
    pub canais: usize,
    /// Bits por amostra da fonte (16, 24…); `None` para Opus.
    pub bits: Option<u32>,
    pub amostras: Amostras,
}

impl Faixa {
    pub fn quadros(&self) -> usize {
        self.amostras.len() / self.canais.max(1)
    }

    /// Mesmo formato de saída: pode emendar sem reabrir o dispositivo.
    pub fn mesmo_formato(&self, outra: &Faixa) -> bool {
        self.taxa == outra.taxa
            && self.canais == outra.canais
            && self.bits == outra.bits
            && matches!(
                (&self.amostras, &outra.amostras),
                (Amostras::Inteiras(_), Amostras::Inteiras(_)) | (Amostras::Flutuantes(_), Amostras::Flutuantes(_))
            )
    }
}

#[derive(Debug)]
pub enum ErroDecodificar {
    Abrir(std::io::Error),
    Formato(String),
    SemFaixaDeAudio,
}

impl fmt::Display for ErroDecodificar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Abrir(e) => write!(f, "não consegui abrir o arquivo: {e}"),
            Self::Formato(e) => write!(f, "formato não reconhecido ou arquivo danificado: {e}"),
            Self::SemFaixaDeAudio => write!(f, "o arquivo não tem faixa de áudio"),
        }
    }
}

impl std::error::Error for ErroDecodificar {}

fn codecs() -> CodecRegistry {
    let mut reg = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut reg);
    reg.register_audio_decoder::<OpusDecoder>();
    reg
}

/// Decodifica um arquivo inteiro, respeitando o início e o fim exatos da faixa (pre-skip do Opus,
/// enchimento do último quadro): é isso que permite emendar faixas sem intervalo.
pub fn decodificar(caminho: &Path) -> Result<Faixa, ErroDecodificar> {
    let arquivo = File::open(caminho).map_err(ErroDecodificar::Abrir)?;
    let mss = MediaSourceStream::new(Box::new(arquivo), Default::default());
    let mut dica = Hint::new();
    if let Some(ext) = caminho.extension().and_then(|e| e.to_str()) {
        dica.with_extension(ext);
    }
    let fmt_opts = FormatOptions::default();
    let mut formato = symphonia::default::get_probe()
        .probe(&dica, mss, fmt_opts, MetadataOptions::default())
        .map_err(|e| ErroDecodificar::Formato(e.to_string()))?;
    let faixa = formato
        .default_track(TrackType::Audio)
        .ok_or(ErroDecodificar::SemFaixaDeAudio)?;
    let id = faixa.id;
    // Atraso do codificador (pre-skip do Opus) que o contêiner informa na faixa e não nos pacotes.
    let atraso = faixa.delay.map_or(0, |d| d as usize);
    let params = faixa
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(ErroDecodificar::SemFaixaDeAudio)?
        .clone();
    let reg = codecs();
    let mut dec = reg
        .make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(true))
        .map_err(|e| ErroDecodificar::Formato(e.to_string()))?;
    let sem_perdas =
        params.bits_per_sample.is_some() && params.codec != symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;

    let mut taxa = params.sample_rate.unwrap_or(0);
    let mut canais = params.channels.as_ref().map(|c| c.count()).unwrap_or(0);
    let mut inteiras: Vec<i32> = Vec::new();
    let mut flutuantes: Vec<f32> = Vec::new();
    let mut tmp_i: Vec<i32> = Vec::new();
    let mut tmp_f: Vec<f32> = Vec::new();
    let mut cortado_no_inicio = 0usize; // quadros já descartados do começo pelos pacotes
    let mut algo_saiu = false;
    loop {
        let pacote = match formato.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(ErroDecodificar::Formato(e.to_string())),
        };
        if pacote.track_id != id {
            continue;
        }
        let buf = match dec.decode(&pacote) {
            Ok(b) => b,
            Err(SymError::DecodeError(e)) => return Err(ErroDecodificar::Formato(e.to_string())),
            Err(e) => return Err(ErroDecodificar::Formato(e.to_string())),
        };
        taxa = buf.spec().rate();
        canais = buf.spec().channels().count();
        // O formato diz quantos quadros do começo e do fim do pacote não fazem parte da faixa
        // (pre-skip do Opus, enchimento do último quadro); o symphonia 0.6 deixa o corte para quem decodifica.
        let quadros = buf.frames();
        let ini = usize::try_from(pacote.trim_start.get())
            .unwrap_or(usize::MAX)
            .min(quadros);
        let fim = quadros
            - usize::try_from(pacote.trim_end.get())
                .unwrap_or(usize::MAX)
                .min(quadros - ini);
        if !algo_saiu {
            cortado_no_inicio += ini;
        }
        algo_saiu |= fim > ini;
        let faixa_util = ini * canais..fim * canais;
        if sem_perdas {
            buf.copy_to_vec_interleaved(&mut tmp_i);
            inteiras.extend_from_slice(&tmp_i[faixa_util]);
        } else {
            buf.copy_to_vec_interleaved(&mut tmp_f);
            flutuantes.extend_from_slice(&tmp_f[faixa_util]);
        }
    }
    // O que o atraso pede e os pacotes não cortaram sai agora do começo.
    let resto = atraso.saturating_sub(cortado_no_inicio) * canais;
    if sem_perdas {
        inteiras.drain(..resto.min(inteiras.len()));
    } else {
        flutuantes.drain(..resto.min(flutuantes.len()));
    }
    let amostras = if sem_perdas {
        Amostras::Inteiras(inteiras)
    } else {
        Amostras::Flutuantes(flutuantes)
    };
    Ok(Faixa {
        taxa,
        canais,
        bits: if sem_perdas { params.bits_per_sample } else { None },
        amostras,
    })
}

/// Fonte com perdas para a saída exclusiva: arredonda para 24 bits (erro abaixo de −140 dBFS, sem *dither*,
/// muito abaixo do ruído do próprio Opus). Não é bit-perfect porque a fonte não é; é só o caminho mais curto.
pub fn para_24_bits(f: &Faixa) -> Faixa {
    let amostras = match &f.amostras {
        Amostras::Inteiras(v) => Amostras::Inteiras(v.clone()),
        Amostras::Flutuantes(v) => Amostras::Inteiras(
            v.iter()
                .map(|&x| ((f64::from(x) * 8_388_608.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32) << 8)
                .collect(),
        ),
    };
    Faixa {
        bits: Some(f.bits.unwrap_or(24)),
        amostras,
        ..f.clone()
    }
}

/// Fila sem intervalo: entrega quadros em blocos do tamanho que o dispositivo pedir, atravessando o fim de
/// uma faixa e o começo da próxima no mesmo bloco, sem silêncio, sem quadro repetido, sem quadro perdido.
pub struct Fila<'a> {
    faixas: &'a [Faixa],
    atual: usize,
    pos: usize, // em amostras dentro da faixa atual
}

impl<'a> Fila<'a> {
    /// Todas as faixas precisam ter o mesmo formato (senão o dispositivo é reaberto entre elas,
    /// e isso não é sem intervalo; o motor real faz isso só quando o formato muda).
    pub fn nova(faixas: &'a [Faixa]) -> Result<Self, String> {
        if let Some(primeira) = faixas.first()
            && let Some(dif) = faixas.iter().position(|f| !primeira.mesmo_formato(f))
        {
            return Err(format!(
                "a faixa {} tem outro formato; a fila sem intervalo exige o mesmo formato",
                dif + 1
            ));
        }
        Ok(Self {
            faixas,
            atual: 0,
            pos: 0,
        })
    }

    pub fn canais(&self) -> usize {
        self.faixas.first().map_or(2, |f| f.canais)
    }

    /// Copia até `quadros` quadros para `destino` (inteiros) e diz quantos copiou. Zero = acabou.
    pub fn proximos_inteiros(&mut self, quadros: usize, destino: &mut Vec<i32>) -> usize {
        let canais = self.canais();
        let mut faltam = quadros * canais;
        destino.clear();
        while faltam > 0 && self.atual < self.faixas.len() {
            let Amostras::Inteiras(v) = &self.faixas[self.atual].amostras else {
                break;
            };
            let n = faltam.min(v.len() - self.pos);
            destino.extend_from_slice(&v[self.pos..self.pos + n]);
            self.pos += n;
            faltam -= n;
            if self.pos == v.len() {
                self.atual += 1;
                self.pos = 0;
            }
        }
        destino.len() / canais
    }

    /// Igual a [`Fila::proximos_inteiros`], para fontes com perdas.
    pub fn proximos_flutuantes(&mut self, quadros: usize, destino: &mut Vec<f32>) -> usize {
        let canais = self.canais();
        let mut faltam = quadros * canais;
        destino.clear();
        while faltam > 0 && self.atual < self.faixas.len() {
            let Amostras::Flutuantes(v) = &self.faixas[self.atual].amostras else {
                break;
            };
            let n = faltam.min(v.len() - self.pos);
            destino.extend_from_slice(&v[self.pos..self.pos + n]);
            self.pos += n;
            faltam -= n;
            if self.pos == v.len() {
                self.atual += 1;
                self.pos = 0;
            }
        }
        destino.len() / canais
    }
}

/// Como as amostras vão para o buffer do dispositivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conteiner {
    /// Bytes por amostra no buffer (2, 3 ou 4).
    pub bytes: u8,
    /// Bits válidos (16, 24 ou 32).
    pub bits_validos: u8,
}

impl Conteiner {
    pub const S16: Self = Self {
        bytes: 2,
        bits_validos: 16,
    };
    pub const S24: Self = Self {
        bytes: 3,
        bits_validos: 24,
    };
    pub const S24_EM_32: Self = Self {
        bytes: 4,
        bits_validos: 24,
    };
    pub const S32: Self = Self {
        bytes: 4,
        bits_validos: 32,
    };

    /// Conteineres que guardam uma fonte de `bits` sem perder nada, do mais justo ao mais folgado.
    pub fn candidatos(bits: u32) -> &'static [Conteiner] {
        match bits {
            0..=16 => &[Self::S16, Self::S24, Self::S24_EM_32, Self::S32],
            17..=24 => &[Self::S24, Self::S24_EM_32, Self::S32],
            _ => &[Self::S32],
        }
    }
}

/// Empacota inteiros alinhados à esquerda no formato do dispositivo (little-endian). Recusa, em vez de
/// arredondar, se algum bit significativo fosse cortado: bit-perfect ou nada.
pub fn empacotar(amostras: &[i32], c: Conteiner, saida: &mut Vec<u8>) -> Result<(), String> {
    let cortados = 32 - u32::from(c.bits_validos);
    let mascara = if cortados == 0 { 0 } else { (1u32 << cortados) - 1 };
    saida.clear();
    saida.reserve(amostras.len() * usize::from(c.bytes));
    for &a in amostras {
        if (a as u32) & mascara != 0 {
            return Err(format!(
                "a fonte tem mais de {} bits significativos; empacotar cortaria informação",
                c.bits_validos
            ));
        }
        let b = a.to_le_bytes(); // [b0 (mais baixo) .. b3 (mais alto)]
        match (c.bytes, c.bits_validos) {
            (2, 16) => saida.extend_from_slice(&b[2..4]),
            (3, 24) => saida.extend_from_slice(&b[1..4]),
            (4, 24) | (4, 32) => saida.extend_from_slice(&b), // 24 em 32: alinhado à esquerda, byte baixo zero
            _ => return Err(format!("contêiner não suportado: {c:?}")),
        }
    }
    Ok(())
}

/// O inverso de [`empacotar`], usado no teste de anulação.
pub fn desempacotar(bytes: &[u8], c: Conteiner) -> Vec<i32> {
    bytes
        .chunks_exact(usize::from(c.bytes))
        .map(|s| match c.bytes {
            2 => i32::from_le_bytes([0, 0, s[0], s[1]]),
            3 => i32::from_le_bytes([0, s[0], s[1], s[2]]),
            _ => i32::from_le_bytes([s[0], s[1], s[2], s[3]]),
        })
        .collect()
}

/// Impressão digital (FNV-1a 64) de um fluxo de bytes: compara o que foi entregue ao dispositivo com o
/// que deveria ter sido, sem guardar tudo na memória.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Impressao(pub u64);

impl Default for Impressao {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Impressao {
    pub fn somar(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

/// Impressão do fluxo inteiro que uma fila deveria entregar, empacotado em `c`.
pub fn impressao_esperada(faixas: &[Faixa], c: Conteiner) -> Result<Impressao, String> {
    let mut imp = Impressao::default();
    let mut buf = Vec::new();
    for f in faixas {
        let Amostras::Inteiras(v) = &f.amostras else {
            return Err("só fontes sem perdas são bit-perfect".into());
        };
        empacotar(v, c, &mut buf)?;
        imp.somar(&buf);
    }
    Ok(imp)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn faixa(v: Vec<i32>) -> Faixa {
        Faixa {
            taxa: 44_100,
            canais: 2,
            bits: Some(16),
            amostras: Amostras::Inteiras(v),
        }
    }

    #[test]
    fn empacotar_e_desempacotar_e_identidade() {
        let fonte16: Vec<i32> = [i16::MIN, -1, 0, 1, i16::MAX]
            .iter()
            .map(|&s| i32::from(s) << 16)
            .collect();
        for c in Conteiner::candidatos(16) {
            let mut b = Vec::new();
            empacotar(&fonte16, *c, &mut b).unwrap();
            assert_eq!(b.len(), fonte16.len() * usize::from(c.bytes));
            assert_eq!(desempacotar(&b, *c), fonte16, "{c:?}");
        }
        let fonte24: Vec<i32> = [-(1 << 23), -1, 0, 1, (1 << 23) - 1]
            .iter()
            .map(|&s: &i32| s << 8)
            .collect();
        for c in Conteiner::candidatos(24) {
            let mut b = Vec::new();
            empacotar(&fonte24, *c, &mut b).unwrap();
            assert_eq!(desempacotar(&b, *c), fonte24, "{c:?}");
        }
    }

    #[test]
    fn empacotar_recusa_cortar_bits() {
        let fonte24 = vec![0x0000_0100]; // bit 8 ligado: precisa de 24 bits
        assert!(empacotar(&fonte24, Conteiner::S16, &mut Vec::new()).is_err());
        assert!(empacotar(&fonte24, Conteiner::S24, &mut Vec::new()).is_ok());
    }

    #[test]
    fn fila_atravessa_faixas_em_qualquer_tamanho_de_bloco() {
        let a: Vec<i32> = (0..2 * 1001).collect();
        let b: Vec<i32> = (2 * 1001..2 * 1777).collect();
        let faixas = [faixa(a), faixa(b)];
        for bloco in [1, 7, 64, 441, 480, 1000, 5000] {
            let mut fila = Fila::nova(&faixas).unwrap();
            let mut tudo = Vec::new();
            let mut tmp = Vec::new();
            while fila.proximos_inteiros(bloco, &mut tmp) > 0 {
                tudo.extend_from_slice(&tmp);
            }
            assert_eq!(tudo, (0..2 * 1777).collect::<Vec<_>>(), "bloco {bloco}");
        }
    }

    #[test]
    fn fila_recusa_formatos_diferentes() {
        let mut b = faixa(vec![0; 4]);
        b.taxa = 48_000;
        assert!(Fila::nova(&[faixa(vec![0; 4]), b]).is_err());
    }
}
