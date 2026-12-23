//! Quadros no fluxo do QUIC: tamanho (u32, little-endian) e o JSON.

use iroh::endpoint::{RecvStream, SendStream};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::protocolo::MAX_QUADRO;

/// Erro de transporte (o canal caiu, quadro estragado ou grande demais).
#[derive(Debug, thiserror::Error)]
pub enum ErroQuadro {
    #[error("o canal fechou")]
    Fechado,
    #[error("quadro grande demais ({0} bytes)")]
    Grande(usize),
    #[error("quadro inválido: {0}")]
    Invalido(String),
    #[error("canal: {0}")]
    Canal(String),
}

/// Manda um quadro.
pub async fn escrever<T: Serialize>(s: &mut SendStream, v: &T) -> Result<(), ErroQuadro> {
    let b = serde_json::to_vec(v).map_err(|e| ErroQuadro::Invalido(e.to_string()))?;
    if b.len() > MAX_QUADRO {
        return Err(ErroQuadro::Grande(b.len()));
    }
    let mut q = Vec::with_capacity(4 + b.len());
    q.extend_from_slice(&(b.len() as u32).to_le_bytes());
    q.extend_from_slice(&b);
    s.write_all(&q).await.map_err(|e| ErroQuadro::Canal(e.to_string()))
}

/// Lê um quadro. `Ok(None)` se o outro lado terminou o fluxo antes de um quadro novo.
pub async fn ler<T: DeserializeOwned>(r: &mut RecvStream) -> Result<Option<T>, ErroQuadro> {
    ler_de(r, || true).await
}

/// O maior quadro de quem ainda não foi permitido: saúde, parear e `eu` cabem com muita folga.
pub const MAX_DE_DESCONHECIDO: usize = 64 * 1024;
/// Pedaço da leitura: o tamanho declarado não reserva memória antes de os bytes chegarem.
const PEDACO: usize = 64 * 1024;

/// Como [`ler`], mas um quadro maior que [`MAX_DE_DESCONHECIDO`] só entra se `permitido` (perguntado só aí).
pub async fn ler_de<T: DeserializeOwned>(
    r: &mut RecvStream,
    permitido: impl FnOnce() -> bool,
) -> Result<Option<T>, ErroQuadro> {
    let mut cab = [0u8; 4];
    match r.read_exact(&mut cab).await {
        Ok(()) => {}
        Err(iroh::endpoint::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(iroh::endpoint::ReadExactError::FinishedEarly(_)) => return Err(ErroQuadro::Fechado),
        Err(e) => return Err(ErroQuadro::Canal(e.to_string())),
    }
    let n = u32::from_le_bytes(cab) as usize;
    if n > MAX_QUADRO || (n > MAX_DE_DESCONHECIDO && !permitido()) {
        return Err(ErroQuadro::Grande(n));
    }
    let mut b = Vec::new();
    while b.len() < n {
        let tem = b.len();
        b.resize(n.min(tem + PEDACO), 0);
        r.read_exact(&mut b[tem..]).await.map_err(|e| match e {
            iroh::endpoint::ReadExactError::FinishedEarly(_) => ErroQuadro::Fechado,
            e => ErroQuadro::Canal(e.to_string()),
        })?;
    }
    serde_json::from_slice(&b)
        .map(Some)
        .map_err(|e| ErroQuadro::Invalido(e.to_string()))
}
