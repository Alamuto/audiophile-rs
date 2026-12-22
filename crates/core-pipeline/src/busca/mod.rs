//! Busca automática no Soulseek (R4.6): ranquear o que a rede responde, escolher e baixar, trocar de fonte,
//! wishlist, discografia, versão melhor e o que falta na coleção. Porte do `hub/ranking.py`,
//! `discography.py`, `downloads.py`, `searches.py` e de parte do `curation.py`.
//!
//! As partes puras ficam aqui; o fluxo dos pedidos (estados, troca de fonte, wishlist) mora na esteira
//! (`esteira::pedir`), e fala com a rede por [`Rede`], que o motor implementa sobre o cliente Soulseek.

pub mod discografia;
pub mod faltando;
pub mod qualidade;
pub mod ranqueamento;

use std::path::{Path, PathBuf};

pub use ranqueamento::{ArquivoFonte, Candidato, Confianca, Resposta, Tipo};

/// Em que pé está uma transferência.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Situacao {
    /// esperando a vez (na fila do outro lado ou pausada)
    Fila,
    Ativa,
    Concluida,
    Falhou(String),
}

/// Um download que a rede conhece.
#[derive(Debug, Clone, PartialEq)]
pub struct Transf {
    pub usuario: String,
    /// caminho virtual
    pub caminho: String,
    /// pasta de destino
    pub pasta: PathBuf,
    pub tamanho: u64,
    pub feito: u64,
    /// bytes/s agora
    pub velocidade: u64,
    pub situacao: Situacao,
}

/// O que a esteira usa do Soulseek.
pub trait Rede: Send {
    /// A conta está ligada e completa (usuário e senha). `false`: nenhuma busca vai sair até a pessoa
    /// configurar o Soulseek, e o pedido espera por isso em vez de esperar a vez. Cair da rede não conta:
    /// isso passa sozinho.
    fn configurada(&self) -> bool {
        true
    }
    /// Começa uma busca; o token identifica as respostas. `Err`: desconectado.
    fn buscar(&self, termo: &str) -> Result<u32, String>;
    /// Começa uma busca automática (Spotify, wishlist, novas tentativas) pelo canal que o servidor dá
    /// para isso, uma por intervalo dele. `Err`: ainda não é a vez (diz quando), ou desconectado.
    fn buscar_automatica(&self, termo: &str) -> Result<u32, String>;
    /// As respostas a partir da posição `desde`.
    fn respostas(&self, token: u32, desde: usize) -> Vec<Resposta>;
    /// Para de juntar respostas desta busca.
    fn encerrar(&self, token: u32);
    /// Põe na fila os arquivos de `usuario`, para a pasta `pasta`.
    fn baixar(&self, usuario: &str, arquivos: &[ArquivoFonte], pasta: &Path) -> Result<(), String>;
    /// Os downloads de `usuario` na lista.
    fn transferencias(&self, usuario: &str) -> Vec<Transf>;
    /// Cancela e tira da lista.
    fn cancelar(&self, usuario: &str, caminhos: &[String]);
}
