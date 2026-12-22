//! Os programas que o app se recusa a usar, como navegador ou como plugin que dependa deles.
//!
//! Os nomes ficam em arquivos, nunca no código: o `bloqueio.toml` que vem com o app e todo `.toml` da pasta
//! `plugins/bloqueio` da pessoa, que só soma. Vale o que está declarado e o nome dos arquivos do pacote; o que um programa faz
//! por dentro, sem dizer, não dá para ver daqui.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use super::regras::{Decisao, Efeito};
use super::{Ficha, FichaNavegador, NAV_MAX_ARQUIVOS, Plugins};

const DO_APP: &str = include_str!("bloqueio.toml");
/// Menos que isto casaria com quase tudo.
const MENOR: usize = 4;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bloqueio {
    nome: String,
    /// O que procurar; vazio, o próprio nome.
    #[serde(default)]
    contem: Vec<String>,
    #[serde(default)]
    motivo: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Arquivo {
    #[serde(default)]
    bloqueio: Vec<Bloqueio>,
}

/// Só letras e números, em minúsculas: "Nome-X", "nome x" e "NOME_X_HOME" dão no mesmo.
fn simples(t: &str) -> String {
    t.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn ler(t: &str) -> Result<Vec<Bloqueio>, String> {
    let mut v = toml::from_str::<Arquivo>(t).map_err(|e| e.to_string())?.bloqueio;
    for b in &mut v {
        if b.contem.is_empty() {
            b.contem.push(b.nome.clone());
        }
        b.contem = b.contem.iter().map(|c| simples(c)).collect();
        if b.contem.iter().any(|c| c.chars().count() < MENOR) {
            return Err(format!("{}: use nomes com {MENOR} letras ou mais", b.nome));
        }
    }
    Ok(v)
}

#[derive(Debug, Clone, Default)]
pub struct Bloqueios {
    lista: Vec<Bloqueio>,
    /// Um arquivo que não deu para ler. Enquanto houver um, nada que use navegador passa.
    pub erro: Option<String>,
}

impl Bloqueios {
    fn de(pasta: &Path) -> Self {
        let mut b = Bloqueios {
            lista: ler(DO_APP).expect("bloqueio.toml do app"),
            erro: None,
        };
        let mut arquivos: Vec<PathBuf> = std::fs::read_dir(pasta)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml")))
            .collect();
        arquivos.sort();
        for a in arquivos {
            match std::fs::read_to_string(&a)
                .map_err(|e| e.to_string())
                .and_then(|t| ler(&t))
            {
                Ok(mais) => b.lista.extend(mais),
                Err(e) => {
                    let nome = a.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    b.erro.get_or_insert(format!("{nome}: {e}"));
                }
            }
        }
        b
    }

    fn acha<'a>(&self, textos: impl IntoIterator<Item = &'a str>) -> Option<&Bloqueio> {
        if self.lista.is_empty() {
            return None;
        }
        textos.into_iter().map(simples).find_map(|t| {
            self.lista
                .iter()
                .find(|b| b.contem.iter().any(|c| t.contains(c.as_str())))
        })
    }

    fn decidir<'a>(
        &self,
        pasta: &Path,
        usa_navegador: bool,
        textos: impl IntoIterator<Item = &'a str>,
    ) -> Option<Decisao> {
        let recusa = |regra: String, motivo: String| Decisao {
            efeito: Efeito::Recusar,
            regra,
            motivo,
        };
        let achado = self.acha(textos).or_else(|| {
            let nomes = if self.lista.is_empty() { vec![] } else { nomes_em(pasta) };
            self.acha(nomes.iter().map(String::as_str))
        });
        if let Some(b) = achado {
            let motivo = match b.motivo.trim() {
                "" => i18n::tr!("bloqueado em bloqueio.toml").to_owned(),
                m => m.to_owned(),
            };
            return Some(recusa(b.nome.clone(), motivo));
        }
        let e = self.erro.as_ref().filter(|_| usa_navegador)?;
        Some(recusa(i18n::tr!("Lista de bloqueio com erro").to_owned(), e.clone()))
    }

    pub(super) fn ficha(&self, pasta: &Path, f: &Ficha) -> Option<Decisao> {
        let textos = [&f.id, &f.nome]
            .into_iter()
            .chain(f.executavel.values())
            .chain(&f.args)
            .chain(f.lista.iter().flatten())
            .chain(f.opcoes.iter().flat_map(|o| &o.args))
            .chain(f.ambiente.iter().flat_map(|(k, v)| [k, v]));
        self.decidir(pasta, f.navegador, textos.map(String::as_str))
    }

    pub(super) fn navegador(&self, pasta: &Path, f: &FichaNavegador) -> Option<Decisao> {
        // os campos de compatibilidade valem como o `env` de uma ficha de plugin
        let subpasta = f.subpasta().ok().flatten().unwrap_or_default();
        let textos = [&f.id, &f.nome, &f.protocolo, &f.home_env, &f.home_layout, &subpasta]
            .into_iter()
            .chain(f.executavel.values())
            .chain(&f.args);
        self.decidir(pasta, true, textos.map(String::as_str))
    }

    /// Tira do ambiente do plugin as variáveis bloqueadas que o app tenha herdado do computador.
    pub(super) fn limpar(&self, cmd: &mut Command) {
        for (k, _) in std::env::vars_os() {
            if self.acha(k.to_str()).is_some() {
                cmd.env_remove(k);
            }
        }
    }
}

/// Os nomes de arquivos e pastas de um pacote já aberto.
fn nomes_em(pasta: &Path) -> Vec<String> {
    let (mut v, mut faltam) = (Vec::new(), vec![pasta.to_owned()]);
    while let Some(d) = faltam.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            v.push(e.file_name().to_string_lossy().into_owned());
            if v.len() > NAV_MAX_ARQUIVOS * 2 {
                return v;
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                faltam.push(e.path());
            }
        }
    }
    v
}

impl Plugins {
    pub fn pasta_de_bloqueio(&self) -> PathBuf {
        self.raiz.join("bloqueio")
    }

    pub fn bloqueios(&self) -> Bloqueios {
        Bloqueios::de(&self.pasta_de_bloqueio())
    }

    /// Cria o `bloqueio.toml` da pessoa com o exemplo, se ainda não existe.
    pub fn criar_bloqueio(&self) -> std::io::Result<PathBuf> {
        let f = self.pasta_de_bloqueio().join("bloqueio.toml");
        if !f.exists() {
            std::fs::create_dir_all(self.pasta_de_bloqueio())?;
            std::fs::write(&f, EXEMPLO)?;
        }
        Ok(f)
    }
}

const EXEMPLO: &str = "\
# O que o Audiophile não pode usar: nem como navegador dos plugins, nem num plugin que dependa dele.
# Todo arquivo .toml desta pasta vale, assim que você salva. Soma-se à lista do app.
#
# [[bloqueio]]
# nome = \"Navegador Exemplo\"
# contem = [\"navegadorexemplo\"]   # opcional: sem a linha, procura o nome
# motivo = \"a frase que aparece na tela\"
#
# Maiúsculas, espaços e sinais não contam: \"navegadorexemplo\" também acha NAVEGADOR_EXEMPLO_HOME.
";
