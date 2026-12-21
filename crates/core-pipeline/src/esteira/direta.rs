//! A fonte direta: quem traz um pedido sem passar pela busca na rede (o site de um link, um plugin de baixar). Quando existe, é
//! a primeira tentativa de todo pedido; o Soulseek fica de reserva para quando ela não tem ou falha.
//!
//! A fonte trabalha por conta própria e o relógio da esteira pergunta como vai: nada aqui espera.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::{ErroAcao, Esteira};
use crate::arquivos;
use crate::busca::Tipo;
use crate::estados::Estado;
use crate::pedidos::{Mudar, Pedido, Res, Tipo as TipoPedido};

/// O que a fonte precisa saber do pedido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encomenda {
    pub pedido: String,
    /// O que procurar: palavras, ou um link.
    pub consulta: String,
    pub faixa: bool,
}

/// Como vai uma encomenda.
#[derive(Debug, Clone, PartialEq)]
pub enum Andamento {
    /// Vendo se tem, e de onde.
    Procurando,
    /// O link é desta música; a consulta em palavras serve para o resto do caminho.
    Identificou {
        consulta: String,
        /// só se sabe o nome: a pessoa confirma antes de baixar da rede
        incerto: bool,
    },
    /// (nome da fonte, 0 a 1)
    Baixando(String, f32),
    /// (nome da fonte, pasta com o que chegou)
    Chegou(String, PathBuf),
    /// Não tem, ou falhou: por quê.
    Nada(String),
}

pub trait Direta: Send {
    /// Aceita a encomenda. `false`: não há o que tentar (nenhum plugin ligado), e a busca segue como sempre.
    fn comecar(&self, e: Encomenda) -> bool;
    /// `None`: não conhece esta encomenda (o app reabriu).
    fn ver(&self, pedido: &str) -> Option<Andamento>;
    fn cancelar(&self, pedido: &str);
}

/// A pessoa colou um link em vez de escrever.
pub fn e_link(consulta: &str) -> bool {
    let c = consulta.trim();
    (c.starts_with("https://") || c.starts_with("http://")) && !c.contains(char::is_whitespace)
}

fn tentada(p: &Pedido) -> bool {
    p.laudo.pointer("/direta/tentada").and_then(Value::as_bool) == Some(true)
}

/// O pedido está vindo pela fonte direta.
pub fn vem_direto(p: &Pedido) -> bool {
    p.estado == Estado::Baixando && p.laudo.pointer("/direta/fonte").is_some() && !tentada(p)
}

impl Esteira {
    /// Liga a fonte direta (os plugins de baixar).
    pub fn com_direta(mut self, d: Box<dyn Direta>) -> Self {
        self.direta = Some(d);
        self
    }

    fn mexer_direta(&self, id: &str, f: impl FnOnce(&mut Map<String, Value>)) -> Res<Pedido> {
        self.mexer_laudo(id, |m| {
            let mut d = m.get("direta").and_then(Value::as_object).cloned().unwrap_or_default();
            f(&mut d);
            m.insert("direta".into(), Value::Object(d));
        })
    }

    /// Uma tentativa nova começa do zero.
    pub(super) fn esquecer_direta(&self, id: &str) -> Res<()> {
        if self.exigir(id)?.laudo.get("direta").is_some() {
            self.mexer_laudo(id, |m| {
                m.remove("direta");
            })?;
        }
        Ok(())
    }

    /// Tenta a fonte direta antes da rede. Devolve se ela ficou com o pedido.
    pub(super) fn tentar_direta(&mut self, p: &Pedido) -> Res<bool> {
        let Some(d) = &self.direta else { return Ok(false) };
        // vindo de outro estado (novo, wishlist) é outra tentativa
        if p.estado == Estado::Buscando {
            if tentada(p) {
                return Ok(false);
            }
            if d.ver(&p.id).is_some() {
                return Ok(true);
            }
        }
        let tipo = p.laudo.pointer("/busca/tipo").and_then(Value::as_str).unwrap_or("");
        let consulta = p.consulta.clone().unwrap_or_else(|| p.titulo.clone());
        // só quem compara candidatos serve para uma versão melhor, umas faixas que faltam ou uma discografia
        if tipo == Tipo::Artista.chave() || p.laudo.get("melhorar").is_some() || p.laudo.get("faltam").is_some() {
            return Ok(false);
        }
        let aceitou = d.comecar(Encomenda {
            pedido: p.id.clone(),
            consulta,
            faixa: tipo == Tipo::Faixa.chave(),
        });
        if !aceitou {
            return Ok(false);
        }
        self.esquecer_direta(&p.id)?;
        if p.estado != Estado::Buscando {
            self.pedidos
                .mover(&p.id, Estado::Buscando, "procurando no site do link e nos plugins")?;
        }
        Ok(true)
    }

    /// Relógio: como vão as encomendas.
    pub(super) fn conferir_direta(&mut self) -> Res<()> {
        if self.direta.is_none() {
            return Ok(());
        }
        for p in self.pedidos.listar(&[Estado::Buscando, Estado::Baixando], 500)? {
            let como = self.direta.as_ref().and_then(|d| d.ver(&p.id));
            match como {
                // reabriu no meio: começa de novo
                None if vem_direto(&p) => {
                    let p = self.pedidos.mover(&p.id, Estado::Buscando, "retomando do começo")?;
                    self.iniciar_busca(&p)?;
                }
                None | Some(Andamento::Procurando) => {}
                Some(Andamento::Identificou { consulta, incerto }) => self.identificou(&p, &consulta, incerto)?,
                Some(Andamento::Baixando(fonte, f)) => self.direta_baixando(&p, &fonte, f)?,
                Some(Andamento::Chegou(fonte, pasta)) => self.direta_chegou(&p, &fonte, pasta)?,
                Some(Andamento::Nada(motivo)) => {
                    self.largar_direta(&p, &motivo)?;
                }
            }
        }
        Ok(())
    }

    fn identificou(&mut self, p: &Pedido, consulta: &str, incerto: bool) -> Res<()> {
        if p.consulta.as_deref() == Some(consulta) {
            return Ok(());
        }
        let era_link = p.titulo == p.consulta.as_deref().unwrap_or_default() || e_link(&p.titulo);
        let link = p.consulta.clone();
        self.pedidos.alterar(
            &p.id,
            &Mudar {
                consulta: Some(consulta.to_owned()),
                titulo: era_link.then(|| consulta.to_owned()),
                ..Default::default()
            },
        )?;
        self.mexer_laudo(&p.id, |m| {
            m.insert("link".into(), json!(link));
            if incerto && let Some(Value::Object(b)) = m.get_mut("busca") {
                b.insert("auto".into(), json!(false));
            }
        })?;
        self.log(format!("{consulta}: identificado pelo link"));
        self.pedidos.contar(&p.id)?;
        Ok(())
    }

    fn direta_baixando(&mut self, p: &Pedido, fonte: &str, f: f32) -> Res<()> {
        let f = (f64::from(f.clamp(0.0, 1.0)) * 50.0).round() / 50.0;
        if p.estado == Estado::Baixando && p.laudo.pointer("/direta/progresso").and_then(Value::as_f64) == Some(f) {
            return Ok(());
        }
        self.mexer_direta(&p.id, |m| {
            m.insert("fonte".into(), json!(fonte));
            m.insert("progresso".into(), json!(f));
        })?;
        if p.estado == Estado::Buscando {
            self.pedidos
                .mover(&p.id, Estado::Baixando, &format!("baixando de {fonte}"))?;
        } else {
            self.pedidos.contar(&p.id)?;
        }
        Ok(())
    }

    fn direta_chegou(&mut self, p: &Pedido, fonte: &str, pasta: PathBuf) -> Res<()> {
        let audio = arquivos::audio_em(&pasta);
        if audio.is_empty() {
            let _ = std::fs::remove_dir_all(&pasta);
            return self.largar_direta(p, "não veio nenhuma música").map(drop);
        }
        if let Some(d) = &self.direta {
            d.cancelar(&p.id); // já é da esteira
        }
        self.direta_baixando(p, fonte, 1.0)?;
        let n = audio.len();
        // de um link que ninguém soube dizer o que era: o nome do que chegou diz mais que o endereço
        let titulo = pasta
            .file_name()
            .filter(|_| e_link(&p.titulo))
            .map(|n| n.to_string_lossy().into_owned());
        self.pedidos.alterar(
            &p.id,
            &Mudar {
                titulo,
                pasta_fonte: Some(pasta),
                arquivos: (p.tipo == TipoPedido::Faixas).then_some(audio),
                ..Default::default()
            },
        )?;
        self.pedidos
            .mover(&p.id, Estado::Verificando, &format!("{n} música(s) de {fonte}"))?;
        self.andar(&p.id);
        Ok(())
    }

    /// A fonte direta não serviu: o pedido segue para a busca na rede, com o motivo na linha do tempo.
    fn largar_direta(&mut self, p: &Pedido, motivo: &str) -> Res<Pedido> {
        if let Some(d) = &self.direta {
            d.cancelar(&p.id);
        }
        self.mexer_direta(&p.id, |m| {
            m.insert("tentada".into(), json!(true));
            m.insert("motivo".into(), json!(motivo));
        })?;
        // um link que ninguém soube dizer o que é não vira busca: as palavras dele não são de música nenhuma
        if p.consulta.as_deref().is_some_and(e_link) {
            if p.estado == Estado::Baixando {
                self.pedidos.mover(&p.id, Estado::Buscando, motivo)?;
            }
            return self.pedidos.mover(&p.id, Estado::SemResultado, motivo);
        }
        if p.estado == Estado::Baixando {
            self.pedidos.mover(
                &p.id,
                Estado::Buscando,
                &format!("não deu certo ({motivo}); buscando no Soulseek"),
            )?;
        } else {
            self.log(format!("{}: não deu certo ({motivo}); vai para o Soulseek", p.titulo));
        }
        let era_busca = p.estado == Estado::Buscando;
        let p = self.exigir(&p.id)?;
        self.iniciar_busca(&p)?;
        let p = self.exigir(&p.id)?;
        if era_busca && p.estado == Estado::Buscando {
            // sem isto a tela continuaria dizendo que procura nos plugins
            let agora = if self.buscando_na_rede(&p.id) {
                "buscando no Soulseek"
            } else {
                "esperando a vez de buscar no Soulseek"
            };
            return self
                .pedidos
                .mover(&p.id, Estado::Buscando, &format!("não deu certo ({motivo}); {agora}"));
        }
        Ok(p)
    }

    /// A pessoa prefere o Soulseek para este pedido.
    pub(super) fn trocar_direta(&mut self, p: &Pedido) -> Result<Pedido, ErroAcao> {
        Ok(self.largar_direta(p, "trocado pelo usuário")?)
    }
}
