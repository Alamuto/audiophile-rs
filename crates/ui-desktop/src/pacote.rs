//! Pacotes de tema (plano, seção 4.1, nível 1): uma pasta `temas/<nome>/` ao lado da configuração que
//! troca tokens, ícones e fontes sem recompilar.
//!
//! ```text
//! temas/meu-tema/
//!   tokens.toml        só as chaves que mudam (mesmo formato de design/tokens.toml)
//!   icones/<nome>.svg  substitui o ícone de mesmo nome
//!   fontes/*.ttf|otf   fontes do pacote; `type.family` no tokens.toml diz qual família usar
//! ```
//!
//! Um pacote quebrado nunca impede o app de abrir: o que não carrega volta ao padrão, com um aviso.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
static AVISOS: OnceLock<std::sync::Mutex<Vec<String>>> = OnceLock::new();

/// Escolhe o pacote desta execução (uma vez, antes de ler os tokens). `None` ou pasta que não existe:
/// o tema padrão.
pub fn definir(dir: Option<PathBuf>) {
    let dir = dir.filter(|d| {
        let ok = d.is_dir();
        if !ok {
            avisar(format!(
                "O pacote de tema {} não foi encontrado; usando o padrão.",
                d.display()
            ));
        }
        ok
    });
    let _ = DIR.set(dir);
}

pub fn dir() -> Option<&'static Path> {
    DIR.get().and_then(|d| d.as_deref())
}

/// Um arquivo do pacote, se existe.
pub fn arquivo(relativo: &str) -> Option<PathBuf> {
    let p = dir()?.join(relativo);
    p.is_file().then_some(p)
}

pub fn avisar(texto: String) {
    if let Ok(mut v) = AVISOS.get_or_init(Default::default).lock() {
        v.push(texto);
    }
}

/// Os avisos acumulados (lidos uma vez, ao abrir a janela).
pub fn avisos() -> Vec<String> {
    AVISOS
        .get_or_init(Default::default)
        .lock()
        .map(|mut v| std::mem::take(&mut *v))
        .unwrap_or_default()
}

/// Mistura `sobre` em `base`, tabela por tabela: o pacote só precisa das chaves que muda.
pub fn mesclar(base: &mut toml::Table, sobre: toml::Table) {
    for (k, v) in sobre {
        match (base.get_mut(&k), v) {
            (Some(toml::Value::Table(b)), toml::Value::Table(s)) => mesclar(b, s),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

/// Os bytes das fontes do pacote (`fontes/*.ttf`, `*.otf`).
pub fn fontes() -> Vec<Vec<u8>> {
    let Some(d) = dir().map(|d| d.join("fontes")) else {
        return Vec::new();
    };
    let Ok(ler) = std::fs::read_dir(&d) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = ler
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf"))
        })
        .collect();
    v.sort();
    v.into_iter().filter_map(|p| std::fs::read(p).ok()).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mesclar_troca_so_o_que_o_pacote_traz() {
        let mut base: toml::Table = toml::from_str("[a]\nx = 1\ny = 2\n[b]\nz = 3\n").unwrap();
        let sobre: toml::Table = toml::from_str("[a]\ny = 20\nw = 4\n").unwrap();
        mesclar(&mut base, sobre);
        assert_eq!(
            base,
            toml::from_str::<toml::Table>("[a]\nx = 1\ny = 20\nw = 4\n[b]\nz = 3\n").unwrap()
        );
    }
}
