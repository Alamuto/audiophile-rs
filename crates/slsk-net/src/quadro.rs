//! Leitura das molduras do protocolo direto do soquete, com limite de tamanho por tipo de conexão.
//! O corpo é lido aos poucos: um tamanho declarado enorme não reserva memória antes de os bytes
//! chegarem de verdade.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt};

/// Abertura de conexão entre pares e mensagens da rede distribuída (o mesmo do Nicotine+).
pub const LIMITE_CURTO: usize = 16 * 1024;
/// Servidor, listas de compartilhamento e perfis (listas grandes de verdade existem).
pub const LIMITE_GRANDE: usize = 448 * 1024 * 1024;
/// Resultados de busca, conteúdo de pasta e mensagens desconhecidas.
pub const LIMITE_MEDIO: usize = 16 * 1024 * 1024;
/// As outras mensagens entre pares.
pub const LIMITE_PEQUENO: usize = 1024 * 1024;

/// Limite de uma mensagem P pelo código.
pub fn limite_par(codigo: u32) -> usize {
    match codigo {
        5 | 16 => LIMITE_GRANDE,
        9 | 37 => LIMITE_MEDIO,
        4 | 8 | 15 | 36 | 40..=44 | 46 | 50..=52 => LIMITE_PEQUENO,
        _ => LIMITE_MEDIO,
    }
}

fn invalido(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_owned())
}

async fn ler_corpo<R: AsyncRead + Unpin>(r: &mut R, n: usize) -> io::Result<Vec<u8>> {
    let mut v = Vec::with_capacity(n.min(64 * 1024));
    let lidos = (&mut *r).take(n as u64).read_to_end(&mut v).await?;
    if lidos != n {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(v)
}

/// `u32 tamanho | u32 código | corpo` (servidor e conexão P).
pub async fn ler_longo<R: AsyncRead + Unpin>(r: &mut R, limite: impl Fn(u32) -> usize) -> io::Result<(u32, Vec<u8>)> {
    let tamanho = r.read_u32_le().await? as usize;
    if tamanho < 4 {
        return Err(invalido("mensagem sem código"));
    }
    let codigo = r.read_u32_le().await?;
    let corpo = tamanho - 4;
    if corpo > limite(codigo) {
        return Err(invalido("mensagem grande demais"));
    }
    Ok((codigo, ler_corpo(r, corpo).await?))
}

/// `u32 tamanho | u8 código | corpo` (abertura e conexão D).
pub async fn ler_curto<R: AsyncRead + Unpin>(r: &mut R, limite: usize) -> io::Result<(u8, Vec<u8>)> {
    let tamanho = r.read_u32_le().await? as usize;
    if tamanho < 1 {
        return Err(invalido("mensagem sem código"));
    }
    if tamanho - 1 > limite {
        return Err(invalido("mensagem grande demais"));
    }
    let codigo = r.read_u8().await?;
    Ok((codigo, ler_corpo(r, tamanho - 1).await?))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[tokio::test]
    async fn le_moldura_longa_e_curta() {
        let mut b: &[u8] = &[6, 0, 0, 0, 9, 0, 0, 0, 1, 2, 3, 0, 0, 0, 7, 9, 9];
        assert_eq!(ler_longo(&mut b, |_| 10).await.unwrap(), (9, vec![1, 2]));
        assert_eq!(ler_curto(&mut b, 10).await.unwrap(), (7, vec![9, 9]));
    }

    #[tokio::test]
    async fn recusa_tamanho_absurdo_sem_reservar() {
        let mut b: &[u8] = &[0xff, 0xff, 0xff, 0x7f, 9, 0, 0, 0];
        let e = ler_longo(&mut b, |_| LIMITE_PEQUENO).await.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        // dentro do limite, mas os bytes não chegam: erro de fim, sem travar nem reservar tudo
        let mut b: &[u8] = &[0x00, 0x00, 0x10, 0x00, 9, 0, 0, 0, 1];
        let e = ler_longo(&mut b, |_| LIMITE_GRANDE).await.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof);
        let mut b: &[u8] = &[0, 0, 0, 0];
        assert!(ler_curto(&mut b, 10).await.is_err());
    }

    #[test]
    fn limites_por_codigo() {
        assert_eq!(limite_par(5), LIMITE_GRANDE);
        assert_eq!(limite_par(9), LIMITE_MEDIO);
        assert_eq!(limite_par(40), LIMITE_PEQUENO);
        assert_eq!(limite_par(9999), LIMITE_MEDIO);
    }
}
