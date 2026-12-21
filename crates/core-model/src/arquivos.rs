//! O que é música, o que acompanha um disco e o que é resto de trabalho: uma lista só, usada pela biblioteca,
//! pela importação e pelo compartilhamento.

use std::path::{Component, Path};

/// Extensões que a biblioteca lê: as do Dopamine (mp3, mp4, flac, ogg, m4a, opus, wav) e mais as que o lofty
/// também entende.
pub const AUDIO_DA_BIBLIOTECA: &[&str] = &[
    "flac", "mp3", "m4a", "mp4", "m4b", "aac", "ogg", "oga", "opus", "wav", "aif", "aiff", "wv", "ape", "mpc", "spx",
];

/// Extensões de áudio que a esteira aceita como origem.
pub const AUDIO_DE_ORIGEM: &[&str] = &[
    "flac", "wav", "aiff", "aif", "ape", "wv", "mp3", "aac", "m4a", "ogg", "oga", "opus", "wma", "mka", "alac", "dsf",
    "dff",
];

/// O que acompanha o disco: vai junto na importação e é compartilhado com ele (o resto, como `.exe` e `.url`,
/// fica para trás).
pub const ACOMPANHANTES: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "cue", "log", "lrc", "m3u", "m3u8", "txt", "nfo", "pdf", "accurip", "md5", "sfv",
    "ffp",
];

/// Prefixo da pasta oculta onde um álbum é montado antes de ganhar o nome final.
pub const PREFIXO_IMPORTANDO: &str = ".importando-";
/// Pastas de trabalho dentro da coleção: nunca são origem de nada.
pub const PASTAS_INTERNAS: &[&str] = &["_quarentena", "_substituidos", "_lixeira"];
/// Marca de arquivo em andamento (`musica.part.opus`), renomeado só ao terminar.
pub const MARCA_PARCIAL: &str = ".part";

pub fn extensao(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

/// Áudio que o app reconhece, na biblioteca ou na esteira.
pub fn e_audio(p: &Path) -> bool {
    let e = extensao(p);
    AUDIO_DA_BIBLIOTECA.contains(&e.as_str()) || AUDIO_DE_ORIGEM.contains(&e.as_str())
}

pub fn e_acompanhante(p: &Path) -> bool {
    ACOMPANHANTES.contains(&extensao(p).as_str())
}

/// Nunca é origem: `._arquivo` do macOS, pastas de trabalho da esteira e `x.part.ext`.
pub fn parcial_ou_lixo(p: &Path) -> bool {
    let nome = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if nome.starts_with("._") {
        return true;
    }
    if let Some(pai) = p.parent()
        && pai.components().any(|c| match c {
            Component::Normal(s) => pasta_de_trabalho(&s.to_string_lossy()),
            _ => false,
        })
    {
        return true;
    }
    // 'faixa.part.flac': a penúltima extensão é a marca
    let sem_ext = Path::new(nome).file_stem().map(Path::new);
    sem_ext.is_some_and(|s| {
        s.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(&MARCA_PARCIAL[1..]))
    })
}

/// Pasta de trabalho da esteira (quarentena, substituídos, lixeira, álbum sendo montado).
pub fn pasta_de_trabalho(nome: &str) -> bool {
    PASTAS_INTERNAS.contains(&nome) || nome.starts_with(PREFIXO_IMPORTANDO)
}

/// Palavras do nome, em minúsculas, com letras e números separados: `CD1` vira `cd`, `1`.
fn palavras(nome: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut antes = None;
    for c in nome.to_lowercase().chars() {
        let tipo = if c.is_numeric() {
            Some(true)
        } else if c.is_alphabetic() {
            Some(false)
        } else {
            None
        };
        if let Some(t) = tipo {
            if antes != Some(t) {
                v.push(String::new());
            }
            if let Some(p) = v.last_mut() {
                p.push(c);
            }
        }
        antes = tipo;
    }
    v
}

/// Um dos discos de um álbum: `CD1`, `Disc 2 - Bonus`, `Disco 03`, `CD Two`.
pub fn pasta_de_disco(nome: &str) -> bool {
    let p = palavras(nome);
    let numero = |s: &String| {
        s.chars().all(char::is_numeric)
            || ["one", "two", "three", "four", "i", "ii", "iii", "iv", "a", "b"].contains(&s.as_str())
    };
    p.first()
        .is_some_and(|s| ["cd", "disc", "disk", "disco", "dvd", "vinyl", "lp"].contains(&s.as_str()))
        && p.get(1).is_some_and(numero)
}

/// Pasta do que vem com o disco: `Scans`, `Artwork`, `Covers (HQ)`, `Encarte`, `Lyrics`...
pub fn pasta_de_anexos(nome: &str) -> bool {
    const NOMES: &[&str] = &[
        "scan",
        "scans",
        "art",
        "arts",
        "artwork",
        "artworks",
        "cover",
        "covers",
        "booklet",
        "booklets",
        "inlay",
        "sleeve",
        "sleeves",
        "digipak",
        "images",
        "image",
        "img",
        "pics",
        "pictures",
        "folder",
        "front",
        "back",
        "extra",
        "extras",
        "lyrics",
        "lyric",
        "letra",
        "letras",
        "capa",
        "capas",
        "encarte",
        "encartes",
        "arte",
        "imagens",
        "log",
        "logs",
        "cue",
        "cues",
        "playlist",
        "playlists",
        "info",
    ];
    palavras(nome).iter().any(|p| NOMES.contains(&p.as_str()))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_de_pastas() {
        for n in ["CD1", "cd 2", "Disc 01 - Live", "Disco 3", "CD Two", "Disk_4", "LP2"] {
            assert!(pasta_de_disco(n), "{n}");
        }
        for n in ["CDs", "Discografia", "Disco Music", "1999", "cdrom", "Lpzinho 2"] {
            assert!(!pasta_de_disco(n), "{n}");
        }
        for n in ["Scans", "ARTWORK", "Covers (HQ)", "booklet_600dpi", "Encarte", "Letras"] {
            assert!(pasta_de_anexos(n), "{n}");
        }
        for n in ["Documentos", "Trabalho", "Party", "Fotos da viagem", ""] {
            assert!(!pasta_de_anexos(n), "{n}");
        }
    }

    #[test]
    fn restos_de_trabalho() {
        assert!(parcial_ou_lixo(Path::new("a/._x.flac")));
        assert!(parcial_ou_lixo(Path::new("a/x.part.opus")));
        assert!(parcial_ou_lixo(Path::new("c/.importando-r1/x.flac")));
        assert!(parcial_ou_lixo(Path::new("c/_quarentena/a/x.flac")));
        assert!(!parcial_ou_lixo(Path::new("c/partes/x.flac")));
        assert!(!parcial_ou_lixo(Path::new("c/a/x.flac")));
    }

    #[test]
    fn listas_sem_sobreposicao() {
        for e in ACOMPANHANTES {
            assert!(!e_audio(Path::new(&format!("x.{e}"))), "{e}");
        }
        assert!(e_audio(Path::new("x.FLAC")) && e_audio(Path::new("x.wma")) && e_audio(Path::new("x.mpc")));
        for e in ["exe", "zip", "docx", "db", "url", "tmp", "html"] {
            let p = format!("x.{e}");
            assert!(!e_audio(Path::new(&p)) && !e_acompanhante(Path::new(&p)));
        }
    }
}
