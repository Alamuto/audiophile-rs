//! Conexões Soulseek (plano, A7): sessão com o servidor, conexões diretas e indiretas com os
//! pares (P, F, D), rede distribuída, mapeamento de porta e um servidor falso para os testes.
//!
//! Quem usa manda [`Comando`]s a uma [`Rede`] e ouve [`Evento`]s; buscas, filas e chat ficam no
//! `slsk-client`.

mod conexao;
pub mod falso;
mod limites;
pub mod porta;
pub mod quadro;
mod rede;

pub use rede::{
    ArquivoEntrada, ArquivoSaida, Comando, Estado, Evento, InfoDistribuida, Opcoes, Rede, SEM_RESPOSTA, max_filhos,
};
pub use slsk_proto as proto;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "slsk-net";
