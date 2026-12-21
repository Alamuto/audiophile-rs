//! Regras de arquivo da esteira: o que é áudio de origem, o que se guarda junto do álbum, o que é resto de
//! trabalho e como fica um nome válido no Windows.

use std::path::{Component, Path, PathBuf};

pub use core_model::arquivos::{
    ACOMPANHANTES, AUDIO_DE_ORIGEM, MARCA_PARCIAL, PASTAS_INTERNAS, PREFIXO_IMPORTANDO, e_acompanhante, extensao,
    parcial_ou_lixo,
};

/// Limite por componente do caminho: folga para os 260 caracteres do Windows.
pub const NOME_MAX: usize = 150;

pub fn e_fonte(p: &Path) -> bool {
    AUDIO_DE_ORIGEM.contains(&extensao(p).as_str())
}

/// Vai junto na importação (áudio ou acompanhante).
pub fn fica(p: &Path) -> bool {
    e_fonte(p) || e_acompanhante(p)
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
