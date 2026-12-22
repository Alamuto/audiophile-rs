//! De onde as verificações perguntam: SOMENTE os plugins da pessoa. Nenhuma fonte aberta embutida (MusicBrainz,
//! LRCLIB, as consultas públicas dos sites) e nenhum Soulseek: a linha de execução das verificações roda com a
//! guarda [`core_meta::http::sentinela::SoPlugins`], que recusa (e conta) qualquer tentativa.
//!
//! [`FontesFalsas`] responde sem processo nenhum, para os testes e a bancada: uma versão melhor, metadados com
//! divergências e letras sincronizada, simples e "instrumental".

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use core_pipeline::metadados::editor::{self, Campo};
use tracing::debug;

use super::Faixa;
use super::letras::Resposta;
use super::metadados::DadosDePlugin;
use super::qualidade::Oferta;
use crate::plugins::{Plugins, Tipo};

/// Quem responde às verificações.
pub trait Fontes: Send + Sync {
    /// As versões que os plugins de baixar acham desta faixa.
    fn versoes(&self, f: &Faixa, cancelar: &AtomicBool) -> Vec<Oferta>;
    /// O que cada plugin de metadados diz da faixa.
    fn dados(&self, f: &Faixa, cancelar: &AtomicBool) -> Vec<DadosDePlugin>;
    /// A letra de cada plugin de letra que respondeu.
    fn letras(&self, f: &Faixa, cancelar: &AtomicBool) -> Vec<Resposta>;
    /// Há plugins para esta verificação? (sem nenhum, ela nem começa)
    fn tem(&self, tipo: super::Tipo) -> bool;
}

/// Os plugins instalados e ligados.
pub struct FontesDePlugins(pub Plugins);

impl Fontes for FontesDePlugins {
    fn versoes(&self, f: &Faixa, cancelar: &AtomicBool) -> Vec<Oferta> {
        let q = format!("{} {}", f.artista, core_pipeline::esteira::titulo_de_busca(&f.titulo));
        match self.0.procurar(q.trim(), cancelar) {
            Ok(v) => v
                .into_iter()
                .map(|r| Oferta {
                    titulo: r.titulo,
                    artista: r.artista,
                    album: r.album,
                    qualidade: r.qualidade,
                    link: r.link,
                    plugin: r.plugin,
                })
                .collect(),
            Err(e) => {
                debug!(erro = %e, "versões pelos plugins");
                Vec::new()
            }
        }
    }

    fn dados(&self, f: &Faixa, cancelar: &AtomicBool) -> Vec<DadosDePlugin> {
        let arquivo = Path::new(&f.caminho);
        let mut v = Vec::new();
        for p in self.0.ativos(Tipo::Dados) {
            if cancelar.load(Ordering::Relaxed) {
                break;
            }
            let antes = editor::capa(arquivo).map(|i| i.dados);
            let r = self.0.dados(&p, arquivo, "", cancelar, |copia| {
                let capa = editor::capa(copia)
                    .map(|i| i.dados)
                    .filter(|c| Some(c) != antes.as_ref());
                (editor::ler(copia), capa)
            });
            match r {
                Ok((campos, capa)) => v.push(DadosDePlugin {
                    plugin: p.ficha.nome.clone(),
                    campos,
                    capa,
                }),
                Err(e) => debug!(plugin = %p.ficha.id, erro = %e, "metadados pelos plugins"),
            }
        }
        v
    }

    fn letras(&self, f: &Faixa, cancelar: &AtomicBool) -> Vec<Resposta> {
        self.0
            .letras(Path::new(&f.caminho), cancelar)
            .into_iter()
            .map(|(plugin, texto)| Resposta { plugin, texto })
            .collect()
    }

    fn tem(&self, tipo: super::Tipo) -> bool {
        let t = match tipo {
            super::Tipo::Versoes => Tipo::Baixar,
            super::Tipo::Metadados => Tipo::Dados,
            super::Tipo::Letras => Tipo::Letras,
        };
        let ativos = self.0.ativos(t);
        // versões precisam de quem saiba procurar por palavras
        if tipo == super::Tipo::Versoes {
            ativos.iter().any(|p| p.ficha.busca.is_some())
        } else {
            !ativos.is_empty()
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
    fn versoes(&self, f: &Faixa, _: &AtomicBool) -> Vec<Oferta> {
        vec![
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
        ]
    }

    fn dados(&self, f: &Faixa, _: &AtomicBool) -> Vec<DadosDePlugin> {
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
        vec![DadosDePlugin {
            plugin: PLUGIN_FALSO.into(),
            campos,
            capa: None,
        }]
    }

    fn letras(&self, f: &Faixa, _: &AtomicBool) -> Vec<Resposta> {
        let texto = match f.numero % 3 {
            0 => "[00:01.00]primeira linha\n[00:05.00]segunda linha".to_owned(),
            1 => "primeira linha\nsegunda linha".to_owned(),
            _ => "[instrumental]".to_owned(),
        };
        vec![Resposta {
            plugin: PLUGIN_FALSO.into(),
            texto,
        }]
    }

    fn tem(&self, _: super::Tipo) -> bool {
        true
    }
}
