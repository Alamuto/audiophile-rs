//! De onde as verificações perguntam: SOMENTE os plugins da pessoa. Nenhuma fonte aberta embutida (MusicBrainz,
//! LRCLIB, as consultas públicas dos sites) e nenhum Soulseek: cada linha de execução das verificações roda com a
//! guarda [`core_meta::http::sentinela::SoPlugins`], que recusa (e conta) qualquer tentativa.
//!
//! A pergunta é feita a um plugin por vez ([`Fontes::perguntar`]): a rodada ([`super::rodada`]) dá a cada um a
//! sua fila, o seu limite de chamadas juntas e o seu ritmo.
//!
//! [`FontesFalsas`] responde sem processo nenhum, para os testes e a bancada: uma versão melhor, metadados com
//! divergências e letras sincronizada, simples e "instrumental".

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use core_pipeline::metadados::editor::{self, Campo};

use super::metadados::DadosDePlugin;
use super::qualidade::Oferta;
use super::{Faixa, Tipo};
use crate::plugins::rodar::ErroRodar;
use crate::plugins::{Plugin, Plugins, Regras};

/// Um plugin que responde a uma verificação.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fonte {
    pub id: String,
    pub nome: String,
    pub versao: String,
}

/// O que um plugin respondeu.
#[derive(Debug, Clone, PartialEq)]
pub enum Resposta {
    Ofertas(Vec<Oferta>),
    /// as tags (e a capa nova) que o plugin gravou na cópia
    Dados(DadosDePlugin),
    /// a letra; `None`: rodou e não achou
    Letra {
        plugin: String,
        texto: Option<String>,
    },
}

/// Por que um plugin não respondeu.
#[derive(Debug, Clone, PartialEq)]
pub enum Falha {
    /// a rodada pausou ou cancelou: a pergunta volta para a fila
    Interrompida,
    /// o serviço pediu para esperar (429, "espere"): a pergunta volta para a fila, depois
    Limite(String),
    Demorou,
    Erro(String),
}

impl Falha {
    pub fn de(e: ErroRodar) -> Self {
        match e {
            ErroRodar::Cancelado => Falha::Interrompida,
            ErroRodar::Demorou => Falha::Demorou,
            e => {
                let t = e.to_string();
                if e_limite(&t) { Falha::Limite(t) } else { Falha::Erro(t) }
            }
        }
    }
}

/// O texto de um erro diz "espere" (o serviço tem limite de pedidos)?
pub fn e_limite(t: &str) -> bool {
    let t = t.to_lowercase();
    [
        "429",
        "rate limit",
        "rate-limit",
        "too many",
        "espere",
        "aguarde",
        "try again later",
        "slow down",
    ]
    .iter()
    .any(|x| t.contains(x))
}

/// Os limites de uma rodada: por plugin e no total. Os de verdade são conservadores (os serviços por trás dos
/// plugins têm limite); os testes usam outros.
#[derive(Debug, Clone, PartialEq)]
pub struct Limites {
    /// chamadas juntas de um mesmo plugin
    pub por_plugin: usize,
    /// chamadas juntas de todos os plugins (a mesa de vagas pode baixar isso, nunca subir)
    pub total: usize,
    /// entre o começo de duas chamadas do mesmo plugin
    pub intervalo: Duration,
    /// falhas seguidas (erro ou prazo estourado) que tiram o plugin da rodada
    pub falhas_para_sair: u32,
    /// a primeira espera depois de um "espere"; dobra a cada novo, até `espera_max`
    pub espera: Duration,
    pub espera_max: Duration,
    /// a média das respostas acima disso: o plugin aparece como lento
    pub lento: Duration,
    /// a mesa de vagas da esteira vale (com plugins de verdade)
    pub mesa: bool,
}

impl Default for Limites {
    fn default() -> Self {
        Limites {
            por_plugin: 2,
            total: 4,
            intervalo: Duration::from_millis(1200),
            falhas_para_sair: 3,
            espera: Duration::from_secs(30),
            espera_max: Duration::from_secs(300),
            lento: Duration::from_secs(10),
            mesa: true,
        }
    }
}

/// Quem responde às verificações.
pub trait Fontes: Send + Sync {
    /// Os plugins desta verificação (sem nenhum, ela nem começa).
    fn fontes(&self, tipo: Tipo) -> Vec<Fonte>;
    /// Pergunta a um plugin sobre a faixa. `cancelar` encerra a chamada em voo.
    fn perguntar(&self, tipo: Tipo, fonte: &Fonte, f: &Faixa, cancelar: &AtomicBool) -> Result<Resposta, Falha>;
    fn limites(&self) -> Limites {
        Limites::default()
    }
}

/// A procura por palavras das versões de uma faixa (a mesma para faixas iguais: a resposta vale para todas).
pub fn consulta(f: &Faixa) -> String {
    format!("{} {}", f.artista, core_pipeline::esteira::titulo_de_busca(&f.titulo))
        .trim()
        .to_owned()
}

/// Os plugins instalados e ligados, lidos uma vez por rodada.
pub struct FontesDePlugins {
    plugins: Plugins,
    regras: Regras,
    por_id: HashMap<(Tipo, String), Plugin>,
}

impl FontesDePlugins {
    pub fn new(plugins: Plugins) -> Self {
        let regras = plugins.regras().0;
        let mut por_id = HashMap::new();
        for t in Tipo::TODOS {
            for p in plugins.ativos(tipo_do_plugin(t)) {
                // versões precisam de quem saiba procurar por palavras
                if t == Tipo::Versoes && p.ficha.busca.is_none() {
                    continue;
                }
                por_id.insert((t, p.ficha.id.clone()), p);
            }
        }
        FontesDePlugins {
            plugins,
            regras,
            por_id,
        }
    }
}

fn tipo_do_plugin(t: Tipo) -> crate::plugins::Tipo {
    match t {
        Tipo::Versoes => crate::plugins::Tipo::Baixar,
        Tipo::Metadados => crate::plugins::Tipo::Dados,
        Tipo::Letras => crate::plugins::Tipo::Letras,
    }
}

impl Fontes for FontesDePlugins {
    fn fontes(&self, tipo: Tipo) -> Vec<Fonte> {
        let mut v: Vec<Fonte> = self
            .por_id
            .iter()
            .filter(|((t, _), _)| *t == tipo)
            .map(|(_, p)| Fonte {
                id: p.ficha.id.clone(),
                nome: p.ficha.nome.clone(),
                versao: p.ficha.versao.clone(),
            })
            .collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        v
    }

    fn perguntar(&self, tipo: Tipo, fonte: &Fonte, f: &Faixa, cancelar: &AtomicBool) -> Result<Resposta, Falha> {
        let p = self
            .por_id
            .get(&(tipo, fonte.id.clone()))
            .cloned()
            .ok_or_else(|| Falha::Erro("plugin removido".into()))?;
        let arquivo = Path::new(&f.caminho);
        match tipo {
            Tipo::Versoes => self
                .plugins
                .procurar_em(p, &self.regras, &consulta(f), cancelar)
                .map(|v| {
                    Resposta::Ofertas(
                        v.into_iter()
                            .map(|r| Oferta {
                                titulo: r.titulo,
                                artista: r.artista,
                                album: r.album,
                                qualidade: r.qualidade,
                                link: r.link,
                                plugin: r.plugin,
                            })
                            .collect(),
                    )
                })
                .map_err(Falha::de),
            Tipo::Metadados => {
                // a cópia inteira continua: o plugin pode ouvir o áudio (impressão digital) e grava as tags nela
                let antes = editor::capa(arquivo).map(|i| i.dados);
                self.plugins
                    .dados(&p, arquivo, "", cancelar, |copia| {
                        let capa = editor::capa(copia)
                            .map(|i| i.dados)
                            .filter(|c| Some(c) != antes.as_ref());
                        (editor::ler(copia), capa)
                    })
                    .map(|(campos, capa)| {
                        Resposta::Dados(DadosDePlugin {
                            plugin: p.ficha.nome.clone(),
                            campos,
                            capa,
                        })
                    })
                    .map_err(Falha::de)
            }
            Tipo::Letras => self
                .plugins
                .letra_em(&p, arquivo, cancelar)
                .map(|texto| Resposta::Letra {
                    plugin: p.ficha.nome.clone(),
                    texto,
                })
                .map_err(Falha::de),
        }
    }
}

/// Plugins de mentira, sem processo: o de qualidade oferece "FLAC 24/96" de toda faixa abaixo disso; o de
/// metadados põe maiúscula no título e corrige o ano; o de letras responde, em rodízio pelo número da faixa,
/// uma sincronizada, uma simples e "instrumental".
pub struct FontesFalsas;

/// O nome dos plugins falsos (aparece nos resultados).
pub const PLUGIN_FALSO: &str = "Plugin de teste";

impl Fontes for FontesFalsas {
    fn fontes(&self, _: Tipo) -> Vec<Fonte> {
        vec![Fonte {
            id: "teste".into(),
            nome: PLUGIN_FALSO.into(),
            versao: "1".into(),
        }]
    }

    fn perguntar(&self, tipo: Tipo, _: &Fonte, f: &Faixa, _: &AtomicBool) -> Result<Resposta, Falha> {
        Ok(match tipo {
            Tipo::Versoes => Resposta::Ofertas(vec![
                Oferta {
                    titulo: f.titulo.clone(),
                    artista: f.artista.clone(),
                    album: "Outra edição".into(),
                    qualidade: "FLAC 16/44.1".into(),
                    link: format!("https://falso.example/a/{}", f.numero),
                    plugin: PLUGIN_FALSO.into(),
                },
                Oferta {
                    titulo: f.titulo.clone(),
                    artista: f.artista.clone(),
                    album: f.album.clone(),
                    qualidade: "FLAC 24/96".into(),
                    link: format!("https://falso.example/b/{}", f.numero),
                    plugin: PLUGIN_FALSO.into(),
                },
            ]),
            Tipo::Metadados => {
                let mut campos = std::collections::BTreeMap::new();
                let mut t = f.titulo.clone();
                if let Some(c) = t.get(..1) {
                    let c = c.to_uppercase();
                    t.replace_range(..1, &c);
                }
                campos.insert(Campo::Titulo, t);
                campos.insert(Campo::Artista, f.artista.clone());
                campos.insert(Campo::Data, (if f.ano > 0 { f.ano + 1 } else { 2001 }).to_string());
                campos.insert(Campo::Genero, "Rock".into());
                Resposta::Dados(DadosDePlugin {
                    plugin: PLUGIN_FALSO.into(),
                    campos,
                    capa: None,
                })
            }
            Tipo::Letras => Resposta::Letra {
                plugin: PLUGIN_FALSO.into(),
                texto: Some(match f.numero % 3 {
                    0 => "[00:01.00]primeira linha\n[00:05.00]segunda linha".to_owned(),
                    1 => "primeira linha\nsegunda linha".to_owned(),
                    _ => "[instrumental]".to_owned(),
                }),
            },
        })
    }

    fn limites(&self) -> Limites {
        Limites {
            por_plugin: 4,
            total: 8,
            intervalo: Duration::ZERO,
            mesa: false,
            ..Limites::default()
        }
    }
}
