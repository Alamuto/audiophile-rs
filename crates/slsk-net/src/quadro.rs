//! Leitura das molduras do protocolo direto do soquete, com limite de tamanho por tipo de conexão.
//! O corpo é lido aos poucos: um tamanho declarado enorme não reserva memória antes de os bytes
//! chegarem de verdade.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt};

use crate::limites::Reserva;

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

/// Pedaço da leitura e da escrita: é o máximo que um corpo ocupa antes de entrar na conta do orçamento e o que
/// precisa passar inteiro, dentro do prazo, para a conexão contar como viva (um byte por vez não conta).
pub(crate) const PEDACO: usize = 16 * 1024;

async fn ler_corpo<R: AsyncRead + Unpin>(
    r: &mut R,
    n: usize,
    mut conta: Option<&mut Reserva>,
    avancou: impl Fn(),
) -> io::Result<Vec<u8>> {
    let mut v = Vec::with_capacity(n.min(PEDACO));
    while v.len() < n {
        let pedir = (n - v.len()).min(PEDACO);
        let lidos = (&mut *r).take(pedir as u64).read_to_end(&mut v).await?;
        if lidos != pedir {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if conta.as_mut().is_some_and(|c| !c.mais(lidos)) {
            return Err(io::Error::other("mensagens demais na memória"));
        }
        avancou();
    }
    Ok(v)
}

/// `u32 tamanho | u32 código | corpo` (servidor e conexão P).
pub async fn ler_longo<R: AsyncRead + Unpin>(r: &mut R, limite: impl Fn(u32) -> usize) -> io::Result<(u32, Vec<u8>)> {
    ler_par(r, |c| (limite(c), None), || ())
        .await
        .map(|(c, corpo, _)| (c, corpo))
}

/// O mesmo, com a parte da mensagem no orçamento de memória (vive até a mensagem ser tratada). `avancou` é chamada
/// a cada pedaço completo do corpo.
pub(crate) async fn ler_par<R: AsyncRead + Unpin>(
    r: &mut R,
    limite: impl Fn(u32) -> (usize, Option<Reserva>),
    avancou: impl Fn(),
) -> io::Result<(u32, Vec<u8>, Option<Reserva>)> {
    let tamanho = r.read_u32_le().await? as usize;
    if tamanho < 4 {
        return Err(invalido("mensagem sem código"));
    }
    let codigo = r.read_u32_le().await?;
    let corpo = tamanho - 4;
    let (max, mut conta) = limite(codigo);
    if corpo > max {
        return Err(invalido("mensagem grande demais"));
    }
    let b = ler_corpo(r, corpo, conta.as_mut(), avancou).await?;
    Ok((codigo, b, conta))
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
    Ok((codigo, ler_corpo(r, tamanho - 1, None, || ()).await?))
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
