//! Pareamento, canal iroh com os aparelhos (celular, outro PC), sincronização de álbuns e streaming.
//!
//! - [`protocolo`]: as operações (as rotas da API v1 do hub) e os quadros no fio;
//! - [`pareamento`]: o QR e o código de uso único;
//! - [`servidor`]: o lado do PC (quem pode o quê, fila sem rede, eventos);
//! - [`aparelho`]: o lado do aparelho (o app do celular e o aparelho de teste).

pub mod aparelho;
pub mod aparelhos;
pub mod catalogo;
pub mod celular;
pub mod ipv6;
pub mod manifesto;
pub mod pareamento;
pub mod ponto;
pub mod protocolo;
pub mod proxy;
pub mod qr;
pub mod quadro;
pub mod recepcao;
pub mod selecao;
pub mod servidor;

pub use iroh::{EndpointAddr, EndpointId, SecretKey};

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "sync";

#[cfg(test)]
mod tests {
    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "sync");
    }
}
