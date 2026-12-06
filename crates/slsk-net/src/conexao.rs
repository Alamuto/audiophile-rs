//! Uma conexão com moldura (servidor, P ou D): uma tarefa lê e avisa o núcleo, outra escreve o
//! que o núcleo manda. O núcleo fecha a conexão largando o canal de saída e abortando a leitura.

use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;

use crate::quadro;

/// Como as mensagens dessa conexão são emolduradas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Moldura {
    /// servidor: código de 4 bytes, limite grande
    Servidor,
    /// P: código de 4 bytes, limite pelo código
    Par,
    /// D: código de 1 byte, limite curto
    Distribuida,
}

/// O que as tarefas de conexão contam ao núcleo.
pub(crate) enum Aviso {
    Quadro { id: u64, codigo: u32, corpo: Vec<u8> },
    Fechou { id: u64 },
}

pub(crate) struct Laco {
    pub saida: mpsc::UnboundedSender<Vec<u8>>,
    pub leitor: AbortHandle,
}

/// Ajustes de soquete: sem atraso de Nagle e, no servidor, keepalive para notar queda em segundos.
pub(crate) fn ajustar(s: &TcpStream, keepalive: bool) {
    let _ = s.set_nodelay(true);
    if keepalive {
        let k = socket2::TcpKeepalive::new()
            .with_time(Duration::from_secs(10))
            .with_interval(Duration::from_secs(2));
        let _ = socket2::SockRef::from(s).set_tcp_keepalive(&k);
    }
}

pub(crate) fn iniciar(id: u64, stream: TcpStream, moldura: Moldura, avisos: mpsc::UnboundedSender<Aviso>) -> Laco {
    let (mut le, mut escreve) = stream.into_split();
    let (saida, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    tokio::spawn(async move {
        while let Some(b) = rx.recv().await {
            if escreve.write_all(&b).await.is_err() {
                break;
            }
        }
        let _ = escreve.shutdown().await;
    });
    let leitor = tokio::spawn(async move {
        loop {
            let r = match moldura {
                Moldura::Servidor => quadro::ler_longo(&mut le, |_| quadro::LIMITE_GRANDE).await,
                Moldura::Par => quadro::ler_longo(&mut le, quadro::limite_par).await,
                Moldura::Distribuida => quadro::ler_curto(&mut le, quadro::LIMITE_CURTO)
                    .await
                    .map(|(c, b)| (u32::from(c), b)),
            };
            match r {
                Ok((codigo, corpo)) => {
                    if avisos.send(Aviso::Quadro { id, codigo, corpo }).is_err() {
                        return;
                    }
                }
                Err(_) => {
                    let _ = avisos.send(Aviso::Fechou { id });
                    return;
                }
            }
        }
    })
    .abort_handle();
    Laco { saida, leitor }
}

/// Endereço IPv4 do outro lado (o protocolo só fala IPv4).
pub(crate) fn ipv4(a: SocketAddr) -> std::net::Ipv4Addr {
    match a {
        SocketAddr::V4(v) => *v.ip(),
        SocketAddr::V6(v) => v.ip().to_ipv4_mapped().unwrap_or(std::net::Ipv4Addr::UNSPECIFIED),
    }
}
