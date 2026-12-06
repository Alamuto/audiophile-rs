//! Formatos de destino e a "cópia inteligente" (porte de `FORMAT_CONFIGS` e `choose_strategy` do
//! `converter.py`). Opus, FLAC e WAV são gravados por dentro; MP3, AAC (M4A), Ogg Vorbis e ALAC pelo
//! ffmpeg, com os mesmos argumentos do Python.

use std::path::Path;

use crate::arquivos::extensao;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gravador {
    Opus,
    Flac,
    Wav,
    Ffmpeg,
}

/// Um formato de destino.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Formato {
    pub nome: &'static str,
    /// Com ponto.
    pub ext: &'static str,
    /// Codec do ffmpeg (`-c:a`), também usado como família na cópia inteligente.
    pub codec: &'static str,
    pub taxa_padrao: Option<&'static str>,
    pub qualidade_padrao: Option<&'static str>,
    pub extras: &'static [&'static str],
    pub aceita_capa: bool,
    pub gravador: Gravador,
}

pub const FORMATOS: &[Formato] = &[
    Formato {
        nome: "opus",
        ext: ".opus",
        codec: "libopus",
        taxa_padrao: Some("160k"),
        qualidade_padrao: None,
        extras: &["-vbr", "on", "-compression_level", "10", "-application", "audio"],
        aceita_capa: true,
        gravador: Gravador::Opus,
    },
    Formato {
        nome: "mp3",
        ext: ".mp3",
        codec: "libmp3lame",
        taxa_padrao: None,
        qualidade_padrao: Some("0"),
        extras: &[],
        aceita_capa: true,
        gravador: Gravador::Ffmpeg,
    },
    Formato {
        nome: "m4a",
        ext: ".m4a",
        codec: "aac",
        taxa_padrao: Some("256k"),
        qualidade_padrao: None,
        extras: &["-movflags", "+faststart"],
        aceita_capa: true,
        gravador: Gravador::Ffmpeg,
    },
    Formato {
        nome: "flac",
        ext: ".flac",
        codec: "flac",
        taxa_padrao: None,
        qualidade_padrao: None,
        extras: &["-compression_level", "8"],
        aceita_capa: true,
        gravador: Gravador::Flac,
    },
    Formato {
        nome: "ogg",
        ext: ".ogg",
        codec: "libvorbis",
        taxa_padrao: None,
        qualidade_padrao: Some("8"),
        extras: &[],
        aceita_capa: true,
        gravador: Gravador::Ffmpeg,
    },
    Formato {
        nome: "wav",
        ext: ".wav",
        codec: "pcm_s16le",
        taxa_padrao: None,
        qualidade_padrao: None,
        extras: &[],
        aceita_capa: false,
        gravador: Gravador::Wav,
    },
    Formato {
        nome: "alac",
        ext: ".m4a",
        codec: "alac",
        taxa_padrao: None,
        qualidade_padrao: None,
        extras: &["-movflags", "+faststart"],
        aceita_capa: true,
        gravador: Gravador::Ffmpeg,
    },
];

/// Origens que a conversão aceita por padrão (as do Python).
pub const EXTENSOES_ORIGEM: &[&str] = &[
    "flac", "wav", "aiff", "aif", "ape", "wv", "mp3", "aac", "m4a", "ogg", "oga", "opus", "wma", "mka", "alac",
];

const COM_PERDAS: &[&str] = &["opus", "vorbis", "mp3", "aac"];
/// WAV fica de fora: quem pede WAV quer WAV (edição).
const SEM_PERDAS_COMPACTO: &[&str] = &["flac", "alac"];

/// O formato pelo nome (`aac` = m4a, `vorbis` = ogg).
pub fn resolver(nome: &str) -> Result<&'static Formato, String> {
    let n = nome.to_ascii_lowercase();
    let n = match n.as_str() {
        "aac" => "m4a",
        "vorbis" => "ogg",
        o => o,
    };
    FORMATOS.iter().find(|f| f.nome == n).ok_or_else(|| {
        let mut v: Vec<&str> = FORMATOS.iter().map(|f| f.nome).chain(["aac", "vorbis"]).collect();
        v.sort();
        format!("Formato de destino desconhecido: '{nome}'. Opções: {}", v.join(", "))
    })
}

/// Família do codec de destino ("opus", "mp3", "aac", "flac", "vorbis", "alac", "pcm").
pub fn familia_destino(f: &Formato) -> &'static str {
    match f.codec {
        "libopus" => "opus",
        "libvorbis" => "vorbis",
        "libmp3lame" => "mp3",
        "aac" | "libfdk_aac" => "aac",
        "pcm_s16le" => "pcm",
        o => o,
    }
}

/// Família do codec da origem, lida do cabeçalho; sem leitura, pela extensão (o `.m4a` fica sem resposta:
/// pode ser AAC ou ALAC).
pub fn familia_origem(p: &Path) -> Option<&'static str> {
    use lofty::file::{FileType, TaggedFileExt};
    if let Ok(f) = lofty::read_from_path(p) {
        let r = match f.file_type() {
            FileType::Opus => Some("opus"),
            FileType::Vorbis => Some("vorbis"),
            FileType::Mpeg => Some("mp3"),
            FileType::Flac => Some("flac"),
            FileType::Wav => Some("pcm"),
            FileType::Aac => Some("aac"),
            FileType::Mp4 => codec_mp4(p),
            _ => None,
        };
        if r.is_some() {
            return r;
        }
    }
    match extensao(p).as_str() {
        "opus" => Some("opus"),
        "mp3" => Some("mp3"),
        "aac" => Some("aac"),
        "flac" => Some("flac"),
        "wav" => Some("pcm"),
        "ogg" | "oga" => Some("vorbis"),
        _ => None,
    }
}

fn codec_mp4(p: &Path) -> Option<&'static str> {
    use lofty::mp4::{Mp4Codec, Mp4File};
    use lofty::prelude::*;
    let mut f = std::fs::File::open(p).ok()?;
    let m = Mp4File::read_from(&mut f, lofty::config::ParseOptions::new()).ok()?;
    match m.properties().codec() {
        Some(Mp4Codec::AAC) => Some("aac"),
        Some(Mp4Codec::ALAC) => Some("alac"),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// Recodifica.
    Codificar,
    /// Só troca o contêiner (`-c:a copy`).
    Copiar,
    /// Copia o arquivo como está.
    Manter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estrategia {
    pub modo: Modo,
    pub nota: String,
}

impl Estrategia {
    fn nova(modo: Modo, nota: impl Into<String>) -> Self {
        Estrategia {
            modo,
            nota: nota.into(),
        }
    }
}

/// O que pesa na escolha.
#[derive(Debug, Clone, Default)]
pub struct Pedido<'a> {
    pub sempre_recodificar: bool,
    pub normalizar: bool,
    pub taxa: Option<&'a str>,
    pub qualidade: Option<&'a str>,
    pub copiar_tags: bool,
    pub copiar_capa: bool,
    pub capa_max: u32,
}

fn padrao(valor: Option<&str>, padrao: Option<&str>) -> bool {
    valor.is_none_or(|v| v.trim().eq_ignore_ascii_case(padrao.unwrap_or("").trim()))
}

/// Decide o que fazer com uma origem que pode já estar comprimida:
/// - mesmo codec com perdas do destino (MP3 → MP3): só copia o áudio;
/// - com perdas → sem perdas compactado (MP3 → FLAC): mantém o original (o FLAC só seria maior);
/// - com perdas → outro com perdas (MP3 → Opus): recodifica, avisando que a qualidade pode cair.
pub fn escolher(origem: &Path, familia: Option<&str>, destino: &Formato, p: &Pedido<'_>) -> Estrategia {
    if p.sempre_recodificar {
        return Estrategia::nova(Modo::Codificar, "");
    }
    let Some(fam) = familia else {
        return Estrategia::nova(Modo::Codificar, "");
    };
    let alvo = familia_destino(destino);
    let perdas = COM_PERDAS.contains(&fam);
    if perdas && SEM_PERDAS_COMPACTO.contains(&alvo) {
        if p.normalizar || !(p.copiar_tags && p.copiar_capa) {
            return Estrategia::nova(
                Modo::Codificar,
                format!("{fam} -> {alvo}: o arquivo fica maior sem ganhar qualidade"),
            );
        }
        return Estrategia::nova(
            Modo::Manter,
            format!("origem já é {fam} (com perdas): mantida como está; {alvo} só aumentaria o arquivo"),
        );
    }
    if fam == alvo && perdas {
        if p.normalizar || !(padrao(p.taxa, destino.taxa_padrao) && padrao(p.qualidade, destino.qualidade_padrao)) {
            return Estrategia::nova(
                Modo::Codificar,
                format!("{fam} recomprimido (normalização ou qualidade escolhida)"),
            );
        }
        let mesma_ext = format!(".{}", extensao(origem)) == destino.ext;
        if mesma_ext && p.copiar_tags && p.copiar_capa && p.capa_max == 0 {
            return Estrategia::nova(Modo::Manter, format!("origem já é {fam}: copiada sem recodificar"));
        }
        return Estrategia::nova(
            Modo::Copiar,
            format!("origem já é {fam}: áudio copiado sem recodificar"),
        );
    }
    if perdas && COM_PERDAS.contains(&alvo) {
        return Estrategia::nova(
            Modo::Codificar,
            format!("aviso: {fam} -> {alvo} recomprime um áudio que já tem perdas"),
        );
    }
    Estrategia::nova(Modo::Codificar, "")
}

/// Mensagem de erro, ou `None` se as opções de codificação estão certas.
pub fn validar(taxa: Option<&str>, qualidade: Option<&str>) -> Option<String> {
    if let Some(t) = taxa.filter(|t| !t.is_empty())
        && taxa_bits(t).is_none()
    {
        return Some(format!("Bitrate inválido: '{t}'. Use algo como 160k, 320k ou 192000."));
    }
    if let Some(q) = qualidade.filter(|q| !q.is_empty()) {
        let ok = {
            let s = q.strip_prefix('-').unwrap_or(q);
            let mut partes = s.splitn(2, '.');
            let inteiro = partes.next().unwrap_or("");
            let frac = partes.next();
            !inteiro.is_empty()
                && inteiro.bytes().all(|b| b.is_ascii_digit())
                && frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()))
        };
        if !ok {
            return Some(format!(
                "Qualidade inválida: '{q}'. Use um número (ex: 0 para MP3 V0, 8 para Ogg)."
            ));
        }
    }
    None
}

/// "160k" → 160 000; "1m" → 1 000 000; "192000" → 192 000.
pub fn taxa_bits(t: &str) -> Option<i32> {
    let t = t.trim();
    let (num, mult) = match t.chars().last()? {
        'k' | 'K' => (&t[..t.len() - 1], 1_000),
        'm' | 'M' => (&t[..t.len() - 1], 1_000_000),
        _ => (t, 1),
    };
    if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    num.parse::<i64>().ok().and_then(|n| i32::try_from(n * mult).ok())
}

/// Tamanho de saída em relação à origem, para a estimativa de espaço (conservadora, pensando numa origem
/// sem perdas).
pub fn proporcao(destino: &Formato, origem: &Path) -> f64 {
    let perdas = matches!(
        extensao(origem).as_str(),
        "mp3" | "aac" | "m4a" | "ogg" | "oga" | "opus" | "wma"
    );
    match destino.ext {
        ".wav" if perdas => 10.0,
        ".flac" if perdas => 1.0,
        ".opus" => 0.3,
        ".mp3" => 0.45,
        ".m4a" => 0.5,
        ".ogg" => 0.45,
        ".flac" => 1.0,
        ".wav" => 1.6,
        _ => 1.0,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ped() -> Pedido<'static> {
        Pedido {
            copiar_tags: true,
            copiar_capa: true,
            ..Default::default()
        }
    }

    #[test]
    fn nomes_e_apelidos() {
        assert_eq!(resolver("AAC").unwrap().nome, "m4a");
        assert_eq!(resolver("vorbis").unwrap().ext, ".ogg");
        assert_eq!(resolver("alac").unwrap().ext, ".m4a");
        assert!(
            resolver("xyz")
                .unwrap_err()
                .contains("aac, alac, flac, m4a, mp3, ogg, opus, vorbis, wav")
        );
    }

    #[test]
    fn copia_inteligente_como_no_python() {
        let opus = resolver("opus").unwrap();
        let flac = resolver("flac").unwrap();
        let mp3 = resolver("mp3").unwrap();
        let m = |o: &str, f: Option<&str>, d: &Formato, p: &Pedido<'_>| escolher(Path::new(o), f, d, p).modo;
        assert_eq!(m("a.mp3", Some("mp3"), flac, &ped()), Modo::Manter);
        assert_eq!(
            m(
                "a.mp3",
                Some("mp3"),
                flac,
                &Pedido {
                    normalizar: true,
                    ..ped()
                }
            ),
            Modo::Codificar
        );
        assert_eq!(
            m(
                "a.mp3",
                Some("mp3"),
                flac,
                &Pedido {
                    copiar_capa: false,
                    ..ped()
                }
            ),
            Modo::Codificar
        );
        assert_eq!(m("a.mp3", Some("mp3"), mp3, &ped()), Modo::Manter);
        assert_eq!(
            m("a.mp3", Some("mp3"), mp3, &Pedido { capa_max: 600, ..ped() }),
            Modo::Copiar
        );
        assert_eq!(
            m(
                "a.mp3",
                Some("mp3"),
                mp3,
                &Pedido {
                    taxa: Some("320k"),
                    ..ped()
                }
            ),
            Modo::Codificar
        );
        assert_eq!(
            m("a.ogg", Some("opus"), opus, &ped()),
            Modo::Copiar,
            "Opus em .ogg só troca de contêiner"
        );
        assert_eq!(
            m(
                "a.opus",
                Some("opus"),
                opus,
                &Pedido {
                    taxa: Some("160K"),
                    ..ped()
                }
            ),
            Modo::Manter
        );
        let aviso = escolher(Path::new("a.mp3"), Some("mp3"), opus, &ped());
        assert_eq!(aviso.modo, Modo::Codificar);
        assert!(aviso.nota.starts_with("aviso: mp3 -> opus"));
        assert_eq!(m("a.flac", Some("flac"), opus, &ped()), Modo::Codificar);
        assert_eq!(
            m("a.m4a", None, flac, &ped()),
            Modo::Codificar,
            "sem saber o codec, recodifica"
        );
        assert_eq!(
            m(
                "a.mp3",
                Some("mp3"),
                flac,
                &Pedido {
                    sempre_recodificar: true,
                    ..ped()
                }
            ),
            Modo::Codificar
        );
        let wav = resolver("wav").unwrap();
        assert_eq!(
            m("a.mp3", Some("mp3"), wav, &ped()),
            Modo::Codificar,
            "quem pede WAV quer WAV"
        );
    }

    #[test]
    fn validacao_e_taxa() {
        assert_eq!(validar(Some("160k"), Some("0")), None);
        assert_eq!(validar(Some("192000"), Some("-1.5")), None);
        assert!(validar(Some("160kbps"), None).is_some());
        assert!(validar(None, Some("alto")).is_some());
        assert!(validar(None, Some("1.")).is_some());
        assert_eq!(taxa_bits("160k"), Some(160_000));
        assert_eq!(taxa_bits("1M"), Some(1_000_000));
        assert_eq!(taxa_bits("96000"), Some(96_000));
        assert_eq!(taxa_bits("k"), None);
    }
}
