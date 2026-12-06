//! Regras de arquivo da esteira: o que é áudio de origem, o que se guarda junto do álbum, o que é resto de
//! trabalho e como fica um nome válido no Windows.

use std::path::{Component, Path, PathBuf};

/// Prefixo da pasta oculta onde um álbum é montado antes de ganhar o nome final.
pub const PREFIXO_IMPORTANDO: &str = ".importando-";
/// Pastas de trabalho dentro da coleção: nunca são origem de nada.
pub const PASTAS_INTERNAS: &[&str] = &["_quarentena", "_substituidos", "_lixeira"];
/// Marca de arquivo em andamento (`musica.part.opus`), renomeado só ao terminar.
pub const MARCA_PARCIAL: &str = ".part";
/// Limite por componente do caminho: folga para os 260 caracteres do Windows.
pub const NOME_MAX: usize = 150;

/// Extensões de áudio que a esteira aceita como origem.
pub const EXTENSOES_FONTE: &[&str] = &[
    "flac", "wav", "aiff", "aif", "ape", "wv", "mp3", "aac", "m4a", "ogg", "oga", "opus", "wma", "mka", "alac", "dsf",
    "dff",
];

/// O que mais acompanha o álbum na importação (o resto, como `.exe` e `.url`, fica para trás).
pub const EXTENSOES_JUNTO: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "cue", "log", "lrc", "m3u", "m3u8", "txt", "pdf", "accurip", "md5", "sfv", "ffp",
];

pub fn extensao(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

pub fn e_fonte(p: &Path) -> bool {
    EXTENSOES_FONTE.contains(&extensao(p).as_str())
}

/// Vai junto na importação (áudio ou acompanhante).
pub fn fica(p: &Path) -> bool {
    let e = extensao(p);
    EXTENSOES_FONTE.contains(&e.as_str()) || EXTENSOES_JUNTO.contains(&e.as_str())
}

/// Nunca é origem: `._arquivo` do macOS, pastas de trabalho da esteira e `x.part.ext`.
pub fn parcial_ou_lixo(p: &Path) -> bool {
    let nome = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if nome.starts_with("._") {
        return true;
    }
    if let Some(pai) = p.parent()
        && pai.components().any(|c| match c {
            Component::Normal(s) => {
                let s = s.to_string_lossy();
                PASTAS_INTERNAS.contains(&s.as_ref()) || s.starts_with(PREFIXO_IMPORTANDO)
            }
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

const RESERVADOS: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Nome válido como arquivo ou pasta no Windows: proibidos viram `_` (sem repetir), sem espaço, ponto ou
/// `_` nas pontas, no máximo [`NOME_MAX`] caracteres, nomes reservados (`CON`, `NUL`…) ganham `_`.
pub fn limpar_nome(nome: &str) -> String {
    let mut s = String::with_capacity(nome.len());
    for c in nome.chars() {
        let c = if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
            '_'
        } else {
            c
        };
        if c == '_' && s.ends_with('_') {
            continue;
        }
        s.push(c);
    }
    let mut s = s.trim_matches([' ', '.', '_']).to_owned();
    if s.chars().count() > NOME_MAX {
        s = s
            .chars()
            .take(NOME_MAX)
            .collect::<String>()
            .trim_end_matches([' ', '.', '_'])
            .to_owned();
    }
    let raiz = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    if RESERVADOS.contains(&raiz.as_str()) {
        s.insert(0, '_');
    }
    if s.is_empty() { "sem_nome".into() } else { s }
}

/// Caminho absoluto e comparável: sem `.`/`..` e, no Windows, sem diferença de maiúsculas.
pub(crate) fn chave(p: &Path) -> String {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let mut partes: Vec<String> = Vec::new();
    for c in abs.components() {
        match c {
            Component::ParentDir => {
                partes.pop();
            }
            Component::CurDir => {}
            Component::RootDir => {}
            outro => partes.push(outro.as_os_str().to_string_lossy().into_owned()),
        }
    }
    let s = partes.join("/");
    if cfg!(windows) { s.to_lowercase() } else { s }
}

/// `p` está dentro de `raiz` (ou é ela).
pub fn dentro_de(p: &Path, raiz: &Path) -> bool {
    let (p, r) = (chave(p), chave(raiz));
    p == r || p.strip_prefix(&r).is_some_and(|resto| resto.starts_with('/'))
}

/// Os dois caminhos são o mesmo lugar.
pub fn mesmo_lugar(a: &Path, b: &Path) -> bool {
    chave(a) == chave(b)
}

/// `alvo` se estiver livre; senão `nome [2]`, `nome [3]`… (antes da extensão, para arquivos).
pub fn livre(alvo: &Path) -> PathBuf {
    if !alvo.exists() {
        return alvo.to_path_buf();
    }
    let pasta = alvo.is_dir() || alvo.extension().is_none();
    let base = if pasta { alvo.file_name() } else { alvo.file_stem() }
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = if pasta {
        String::new()
    } else {
        alvo.extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default()
    };
    (2..)
        .map(|n| alvo.with_file_name(format!("{base} [{n}]{ext}")))
        .find(|c| !c.exists())
        .expect("sempre acha um nome livre")
}

/// Arquivos de áudio de origem na pasta (recursivo), em ordem, sem restos de trabalho. Os restos são
/// julgados dentro da pasta: um álbum guardado na quarentena continua sendo lido quando é ela a pasta.
pub fn audio_em(pasta: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = walkdir::WalkDir::new(pasta)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(walkdir::DirEntry::into_path)
        .filter(|p| e_fonte(p) && !parcial_ou_lixo(p.strip_prefix(pasta).unwrap_or(p)))
        .collect();
    v.sort();
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_validos_no_windows() {
        assert_eq!(limpar_nome("AC/DC: Live?"), "AC_DC_ Live");
        assert_eq!(limpar_nome("a___b"), "a_b");
        assert_eq!(limpar_nome(" .nome. "), "nome");
        assert_eq!(limpar_nome("CON"), "_CON");
        assert_eq!(limpar_nome("nul.txt"), "_nul.txt");
        assert_eq!(limpar_nome("..."), "sem_nome");
        assert_eq!(limpar_nome(&"á".repeat(200)).chars().count(), NOME_MAX);
        assert_eq!(limpar_nome("(1993) Álbum"), "(1993) Álbum");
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
    fn restos_julgados_dentro_da_pasta() {
        let t = crate::testes_comuns::Tmp::new("restos");
        let q = t.0.join("_quarentena").join("Alb (r1)");
        std::fs::create_dir_all(q.join(".importando-x")).unwrap();
        std::fs::write(q.join("01.flac"), b"a").unwrap();
        std::fs::write(q.join("02.part.flac"), b"a").unwrap();
        std::fs::write(q.join(".importando-x").join("03.flac"), b"a").unwrap();
        let nomes: Vec<_> = audio_em(&q).iter().map(|p| p.file_name().unwrap().to_owned()).collect();
        assert_eq!(nomes, ["01.flac"]);
        assert!(audio_em(&t.0).is_empty());
    }

    #[test]
    fn dentro_e_fora() {
        let r = Path::new("C:/M/flacs");
        assert!(dentro_de(Path::new("C:/M/flacs/a/b.flac"), r));
        assert!(dentro_de(Path::new("C:/M/flacs"), r));
        assert!(!dentro_de(Path::new("C:/M/flacs2/a"), r));
        assert!(!dentro_de(Path::new("C:/M/x/../flacs2"), r));
        assert!(dentro_de(Path::new("C:/M/x/../flacs/a"), r));
        #[cfg(windows)]
        assert!(dentro_de(Path::new(r"c:\m\FLACS\a"), r));
    }
}
