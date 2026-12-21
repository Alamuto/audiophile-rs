//! O que um plugin precisa para abrir (programas no PATH) e se o serviço dele funciona agora.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use super::ficha::RespostaStatus;
use super::rodar::{Aviso, ErroRodar, Trabalho, rodar};
use super::{Ficha, Plugin, Plugins};

const PRAZO_STATUS: Duration = Duration::from_secs(30);

/// Onde está um programa do PATH; `None` se não está.
pub fn no_path(nome: &str) -> Option<PathBuf> {
    let extensoes: Vec<String> = if cfg!(windows) {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        std::iter::once(String::new())
            .chain(pathext.split(';').filter(|e| !e.is_empty()).map(str::to_owned))
            .collect()
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&std::env::var_os("PATH")?).find_map(|d| {
        extensoes
            .iter()
            .map(|e| d.join(format!("{nome}{e}")))
            .find(|c| c.is_file())
    })
}

/// O que um plugin disse do serviço dele.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saude {
    /// Os serviços que funcionam agora (vazio: nenhum).
    Servicos(Vec<String>),
    Funciona,
    Fora(String),
}

impl Plugins {
    /// O primeiro programa exigido que falta.
    pub fn falta_programa(&self, f: &Ficha) -> Option<String> {
        f.requer.iter().find(|p| no_path(p).is_none()).cloned()
    }

    /// Se dá para abrir este plugin agora: navegador, se pede, e os programas que exige.
    pub(super) fn pronto_para(&self, f: &Ficha) -> Result<(), ErroRodar> {
        self.tem_navegador_para(f)?;
        match self.falta_programa(f) {
            Some(programa) => Err(ErroRodar::FaltaPrograma {
                plugin: f.nome.clone(),
                programa,
            }),
            None => Ok(()),
        }
    }

    /// Pergunta ao plugin (ou ao endereço de status dele) o que funciona agora. `None`: ele não sabe dizer.
    pub fn conferir(&self, p: &Plugin, cancelar: &AtomicBool) -> Option<Saude> {
        let f = &p.ficha;
        if !f.status.is_empty() {
            return Some(self.pelo_programa(p, cancelar));
        }
        let endereco = f.endereco_status.as_deref()?;
        Some(pelo_endereco(endereco, f.resposta_status.as_ref()))
    }

    fn pelo_programa(&self, p: &Plugin, cancelar: &AtomicBool) -> Saude {
        let mut p = p.clone();
        p.ficha.args = std::mem::take(&mut p.ficha.status);
        let b = match super::usar::Bancada::em(&self.raiz.join("tmp")) {
            Ok(b) => b,
            Err(e) => return Saude::Fora(e.to_string()),
        };
        let t = Trabalho {
            link: "",
            arquivo: std::path::Path::new(""),
            saida: &b.0,
            opcoes: &[],
            prazo: PRAZO_STATUS,
        };
        let mut ditos = None;
        if let Err(e) = rodar(self, &p, &t, cancelar, |a| {
            if let Aviso::Servicos(v) = a {
                ditos = Some(v.clone());
            }
        }) {
            return Saude::Fora(e.to_string());
        }
        match ditos {
            // as regras valem aqui também: o que elas recusam não aparece como funcionando
            Some(v) => {
                let mut f = Ficha {
                    servicos: v,
                    ..p.ficha.clone()
                };
                self.regras().0.ficha(&mut f);
                Saude::Servicos(f.servicos)
            }
            None => Saude::Funciona,
        }
    }
}

pub(super) fn pelo_endereco(endereco: &str, resposta: Option<&RespostaStatus>) -> Saude {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into();
    let mut r = match agente.get(endereco).call() {
        Ok(r) => r,
        Err(e) => return Saude::Fora(e.to_string()),
    };
    let codigo = r.status();
    if !codigo.is_success() {
        return Saude::Fora(format!("HTTP {}", codigo.as_u16()));
    }
    match resposta {
        None | Some(RespostaStatus::Health) => Saude::Funciona,
        Some(RespostaStatus::NonemptyArray { field }) => {
            let json: Option<serde_json::Value> = r.body_mut().with_config().limit(1024 * 1024).read_json().ok();
            if json
                .as_ref()
                .and_then(|j| j[field.as_str()].as_array())
                .is_some_and(|a| !a.is_empty())
            {
                Saude::Funciona
            } else {
                Saude::Fora(i18n::tr!("o serviço não respondeu o esperado").to_owned())
            }
        }
    }
}
