//! O que cada plugin pode fazer, decidido por regras em arquivo (`regras.toml`), não no código.
//!
//! Duas camadas: as que vêm com o app e as da pessoa. Vale a mais rígida das que casam, então o arquivo
//! da pessoa soma e endurece, mas não afrouxa as do app.

use std::path::Path;

use serde::Deserialize;

use super::ficha::{Ficha, Tipo};

const DO_APP: &str = include_str!("regras.toml");

/// Do mais solto ao mais rígido (a ordem importa: vale o maior).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Efeito {
    Permitir,
    Avisar,
    Confirmar,
    Recusar,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regra {
    pub nome: String,
    #[serde(default)]
    pub servicos: Vec<String>,
    #[serde(default)]
    pub sites: Vec<String>,
    /// vazio: todos os tipos
    #[serde(default)]
    pub tipos: Vec<Tipo>,
    pub efeito: Efeito,
    #[serde(default)]
    pub motivo: String,
    /// veio com o app (e não do arquivo da pessoa)
    #[serde(skip)]
    pub do_app: bool,
}

impl Regra {
    fn do_tipo(&self, t: Tipo) -> bool {
        self.tipos.is_empty() || self.tipos.contains(&t)
    }

    fn casa_servico(&self, nome: &str) -> bool {
        self.servicos.iter().any(|s| s.trim().eq_ignore_ascii_case(nome.trim()))
    }

    fn casa_site(&self, site: &str) -> bool {
        self.sites.iter().any(|s| mesmo_site(s, site))
    }
}

/// `site` é `base` ou um subdomínio dele.
pub fn mesmo_site(base: &str, site: &str) -> bool {
    let limpo = |s: &str| s.trim().trim_end_matches('.').to_ascii_lowercase();
    let (base, site) = (limpo(base), limpo(site));
    !base.is_empty() && (site == base || site.strip_suffix(&base).is_some_and(|r| r.ends_with('.')))
}

/// O site de um link; `None` se não for um link com site.
pub fn site_do_link(link: &str) -> Option<String> {
    url::Url::parse(link.trim())
        .ok()?
        .host_str()
        .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Arquivo {
    #[serde(default)]
    regra: Vec<Regra>,
}

/// A decisão e a regra que mandou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decisao {
    pub efeito: Efeito,
    pub regra: String,
    pub motivo: String,
}

/// O motivo das regras do app, para o catálogo: o arquivo de dados guarda a mesma frase.
const _MOTIVO: &str = i18n::tr_chave!("é um serviço pago: o Audiophile não baixa dele");

impl Decisao {
    /// "Tidal: é um serviço pago…", no idioma da pessoa.
    pub fn frase(&self) -> String {
        match self.motivo.trim() {
            "" => self.regra.clone(),
            m => format!("{}: {}", self.regra, i18n::traduzir(m)),
        }
    }

    fn livre() -> Self {
        Decisao {
            efeito: Efeito::Permitir,
            regra: String::new(),
            motivo: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Regras(Vec<Regra>);

impl Regras {
    pub fn do_app() -> Self {
        let mut v = ler(DO_APP).expect("regras.toml do app");
        v.iter_mut().for_each(|r| r.do_app = true);
        Regras(v)
    }

    /// As do app e as do arquivo da pessoa (que pode não existir). Arquivo com erro não passa calado: quem
    /// chama mostra o erro, e as do app continuam valendo.
    pub fn com_arquivo(caminho: &Path) -> (Self, Option<String>) {
        let mut r = Self::do_app();
        match std::fs::read_to_string(caminho) {
            Ok(t) => match ler(&t) {
                Ok(mais) => r.0.extend(mais),
                Err(e) => return (r, Some(e)),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return (r, Some(e.to_string())),
        }
        (r, None)
    }

    pub fn todas(&self) -> &[Regra] {
        &self.0
    }

    fn decidir(&self, tipo: Tipo, casa: impl Fn(&Regra) -> bool) -> Decisao {
        let mut d = Decisao::livre();
        for r in self.0.iter().filter(|r| r.do_tipo(tipo) && casa(r)) {
            if r.efeito > d.efeito {
                d = Decisao {
                    efeito: r.efeito,
                    regra: r.nome.clone(),
                    motivo: r.motivo.clone(),
                };
            }
        }
        d
    }

    /// Um link que iria para um plugin deste tipo.
    pub fn link(&self, tipo: Tipo, link: &str) -> Decisao {
        match site_do_link(link) {
            Some(s) => self.decidir(tipo, |r| r.casa_site(&s)),
            None => Decisao::livre(),
        }
    }

    /// Aplica as regras a uma ficha: tira os serviços e sites recusados e devolve a decisão do que sobrou.
    /// Se não sobra nada do que ela declarava, o plugin inteiro é recusado.
    pub fn ficha(&self, f: &mut Ficha) -> Decisao {
        let tipo = f.tipo;
        let mut pior = Decisao::livre();
        let mut recusa = None;
        let mut passa = |d: Decisao| {
            if d.efeito == Efeito::Recusar {
                recusa.get_or_insert(d);
                return false;
            }
            if d.efeito > pior.efeito {
                pior = d;
            }
            true
        };
        let (tinha_servicos, tinha_sites) = (!f.servicos.is_empty(), !f.sites.is_empty());
        f.servicos.retain(|s| passa(self.decidir(tipo, |r| r.casa_servico(s))));
        f.sites.retain(|s| passa(self.decidir(tipo, |r| r.casa_site(s))));
        let acabou = (tinha_servicos && f.servicos.is_empty()) || (tinha_sites && f.sites.is_empty());
        match recusa {
            Some(d) if acabou => d,
            _ => pior,
        }
    }
}

/// Uma recusa de um serviço inventado, para os testes não dependerem do que o arquivo do app diz.
#[cfg(test)]
pub(super) fn recusar_loja_de_teste(casa: &super::Plugins) {
    let f = casa.arquivo_de_regras();
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(
        f,
        "[[regra]]\nnome='Loja'\nservicos=['Loja']\nsites=['loja.example']\ntipos=['baixar']\nefeito='recusar'\n",
    )
    .unwrap();
}

fn ler(t: &str) -> Result<Vec<Regra>, String> {
    toml::from_str::<Arquivo>(t).map(|a| a.regra).map_err(|e| e.to_string())
}
