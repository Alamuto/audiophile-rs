//! Buscas, filas, compartilhamento, chat e amigos: a API do Soulseek para o motor (plano, A7).
//!
//! [`Cliente::iniciar`] sobe uma thread com o runtime da rede; a interface manda [`Pedido`]s
//! (síncronos, não bloqueiam) e ouve [`Evento`]s num canal que serve tanto para código síncrono
//! quanto assíncrono.

pub mod busca;
pub mod compartilhar;
pub mod config;
pub mod conversa;
pub mod download;
pub mod envio;
pub mod filtro;
mod nucleo;
pub mod pais;
pub mod transferencia;
pub mod vez;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub use config::ConfigSoulseek;
use core_model::trava::Trava as _;
pub use nucleo::{Evento, Pedido, PedidoSocial};
pub use slsk_net::porta::url_teste;
pub use slsk_net::proto::tipos::{Arquivo, Pasta};
pub use slsk_net::{Estado, InfoDistribuida, SEM_RESPOSTA};
use tokio::sync::mpsc;

// dependências ligadas desde a R0 (as camadas do plano, seção 6.4)
use core_model as _;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "slsk-client";

/// Ponta do cliente. Ao cair, o cliente sai da rede e a thread termina.
pub struct Cliente {
    tx: mpsc::UnboundedSender<Pedido>,
    eventos: async_channel::Receiver<Evento>,
    tokens: Arc<AtomicU32>,
    vez: Arc<Mutex<vez::Vez>>,
    thread: Option<JoinHandle<()>>,
}

impl Cliente {
    /// Sobe o cliente com a configuração (não conecta sozinho: mande [`Pedido::Conectar`]).
    pub fn iniciar(config: ConfigSoulseek, pasta_dados: std::path::PathBuf) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::unbounded_channel();
        let (tx_ev, eventos) = async_channel::unbounded();
        let tokens = Arc::new(AtomicU32::new(fastrand::u32(1 << 20..1 << 30)));
        let t = tokens.clone();
        let vez = Arc::new(Mutex::new(vez::Vez::default()));
        let v = vez.clone();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("soulseek")
            .enable_all()
            .build()?;
        let thread = std::thread::Builder::new().name("soulseek".into()).spawn(move || {
            rt.block_on(nucleo::Nucleo::novo(config, pasta_dados, tx_ev, t, v).rodar(rx));
        })?;
        Ok(Self {
            tx,
            eventos,
            tokens,
            vez,
            thread: Some(thread),
        })
    }

    pub fn pedir(&self, p: Pedido) {
        let _ = self.tx.send(p);
    }

    /// Começa uma busca e devolve o token dela (os resultados chegam com ele).
    pub fn buscar(&self, termo: &str, modo: busca::Modo) -> u32 {
        let token = self.novo_token();
        self.pedir(Pedido::Buscar {
            token,
            termo: termo.to_owned(),
            modo,
            auto: false,
        });
        token
    }

    /// Começa uma busca automática (esteira, Spotify) pela wishlist do servidor, se for a vez dela
    /// ([`vez`]). `Err` diz por que ainda não; `token` (de [`Self::novo_token`]) identifica os resultados.
    pub fn buscar_automatica(&self, token: u32, termo: &str) -> Result<(), String> {
        self.vez.trava().reservar(std::time::Instant::now())?;
        self.pedir(Pedido::Buscar {
            token,
            termo: termo.to_owned(),
            modo: busca::Modo::Desejo,
            auto: true,
        });
        Ok(())
    }

    /// Como estão as buscas automáticas: o intervalo do servidor, quanto falta e se estão pausadas.
    pub fn vez(&self) -> vez::Vez {
        self.vez.trava().clone()
    }

    pub fn novo_token(&self) -> u32 {
        self.tokens.fetch_add(1, Ordering::Relaxed)
    }

    pub fn eventos(&self) -> async_channel::Receiver<Evento> {
        self.eventos.clone()
    }
}

impl Drop for Cliente {
    fn drop(&mut self) {
        let _ = self.tx.send(Pedido::Encerrar);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
