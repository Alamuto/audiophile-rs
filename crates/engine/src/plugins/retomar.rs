//! Continuar um download de onde parou: o plugin manda um marcador opaco (`checkpoint`), e a próxima tentativa do
//! mesmo link, com o mesmo plugin, versão e escolhas, recebe a mesma pasta e o marcador de volta.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Plugin;

const ARQUIVO: &str = ".audiophile-retomar.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Marca {
    plugin: String,
    versao: String,
    link: String,
    opcoes: Vec<(String, String)>,
    #[serde(skip)]
    aceita: bool,
}

#[derive(Serialize, Deserialize)]
struct Guardado {
    #[serde(flatten)]
    marca: Marca,
    ponto: String,
}

impl Marca {
    pub(super) fn de(p: &Plugin, link: &str, opcoes: &[(String, String)]) -> Self {
        let mut opcoes = opcoes.to_vec();
        opcoes.sort();
        Marca {
            plugin: p.ficha.id.clone(),
            versao: p.ficha.versao.clone(),
            link: link.to_owned(),
            opcoes,
            aceita: p.ficha.retomar.iter().any(|a| a == "{checkpoint}"),
        }
    }

    /// O plugin sabe continuar.
    pub(super) fn serve(&self) -> bool {
        self.aceita
    }
}

/// A pasta e o marcador de uma tentativa anterior igual a esta.
pub(super) fn achar(raiz: &Path, m: &Marca) -> Option<(PathBuf, String)> {
    if !m.aceita {
        return None;
    }
    std::fs::read_dir(raiz).ok()?.flatten().find_map(|e| {
        let pasta = e.path();
        let mut g: Guardado = serde_json::from_slice(&std::fs::read(pasta.join(ARQUIVO)).ok()?).ok()?;
        // `aceita` não vai para o arquivo
        g.marca.aceita = m.aceita;
        // uma vez só: se esta tentativa também parar, ela grava o marcador novo
        (g.marca == *m && std::fs::remove_file(pasta.join(ARQUIVO)).is_ok()).then_some((pasta, g.ponto))
    })
}

pub(super) fn guardar(pasta: &Path, m: &Marca, ponto: &str) -> std::io::Result<()> {
    let g = Guardado {
        marca: m.clone(),
        ponto: ponto.to_owned(),
    };
    std::fs::write(pasta.join(ARQUIVO), serde_json::to_vec(&g)?)
}

pub(super) fn esquecer(pasta: &Path) {
    let _ = std::fs::remove_file(pasta.join(ARQUIVO));
}

/// O link é deste serviço ("Rede Exemplo" e `rede-exemplo.example`): só letras e números contam.
pub(super) fn do_link(servico: &str, link: &str) -> bool {
    let simples = |t: &str| -> String {
        t.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let s = simples(servico);
    !s.is_empty() && super::regras::site_do_link(link).is_some_and(|h| simples(&h).contains(&s))
}
