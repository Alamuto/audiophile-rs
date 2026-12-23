//! Uma conexão com moldura (servidor, P ou D): uma tarefa lê e avisa o núcleo, outra escreve o
//! que o núcleo manda. O núcleo fecha a conexão largando o canal de saída e abortando a leitura.

use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use core_model::trava::Trava as _;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedWriteHalf;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;

use crate::limites::{Leitura, Reserva, Vaga};
use crate::quadro;

/// Como as mensagens dessa conexão são emolduradas.
#[derive(Clone, Debug)]
pub(crate) enum Moldura {
    /// servidor: código de 4 bytes, limite grande
    Servidor,
    /// P: código de 4 bytes, limite pelo código e pelo que pedimos
    Par(Leitura),
    /// D: código de 1 byte, limite curto
    Distribuida,
}

/// O que as tarefas de conexão contam ao núcleo.
pub(crate) enum Aviso {
    Quadro {
        id: u64,
        codigo: u32,
        corpo: Vec<u8>,
        /// a parte dela no orçamento de memória, até ela ser tratada
        conta: Option<Reserva>,
    },
    Fechou {
        id: u64,
    },
}

pub(crate) struct Laco {
    pub saida: mpsc::UnboundedSender<Vec<u8>>,
    pub leitor: AbortHandle,
    pub andamento: Arc<Andamento>,
}

/// O quanto uma conexão andou, para fechar só a que parou de verdade.
#[derive(Debug)]
pub(crate) struct Andamento {
    ultimo: Mutex<Instant>,
    enviando: AtomicBool,
}

impl Andamento {
    fn novo() -> Self {
        Self {
            ultimo: Mutex::new(Instant::now()),
            enviando: AtomicBool::new(false),
        }
    }

    pub fn andou(&self) {
        *self.ultimo.trava() = Instant::now();
    }

    /// Nada chega há mais de `prazo` e nada está saindo (o envio tem o prazo dele).
    pub fn ociosa(&self, prazo: Duration) -> bool {
        !self.enviando.load(Ordering::Relaxed) && self.parada_ha() > prazo
    }

    pub fn parada_ha(&self) -> Duration {
        self.ultimo.trava().elapsed()
    }
}

/// Buffer de envio das conexões P. No tamanho automático ele chega a vários MB, e num par lento passaria minutos
/// sem aceitar nada, igual a um par parado.
const BUFFER_ENVIO: usize = 256 * 1024;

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

/// Escreve aos pedaços; cada um tem `prazo` para sair. `false`: a conexão parou.
async fn escrever(w: &mut OwnedWriteHalf, b: &[u8], prazo: Duration) -> io::Result<bool> {
    for p in b.chunks(quadro::PEDACO) {
        match tokio::time::timeout(prazo, w.write_all(p)).await {
            Ok(r) => r?,
            Err(_) => return Ok(false),
        }
    }
    Ok(true)
}

/// `prazo_envio`: quanto um pedaço pode demorar para sair (`None`: sem prazo). `vaga` fica com quem escreve, que é
/// o último a largar o soquete.
pub(crate) fn iniciar(
    id: u64,
    stream: TcpStream,
    moldura: Moldura,
    avisos: mpsc::UnboundedSender<Aviso>,
    prazo_envio: Option<Duration>,
    vaga: Option<Vaga>,
) -> Laco {
    if prazo_envio.is_some() {
        let _ = socket2::SockRef::from(&stream).set_send_buffer_size(BUFFER_ENVIO);
    }
    let andamento = Arc::new(Andamento::novo());
    let (anda_le, anda_escreve, avisos_escreve) = (andamento.clone(), andamento.clone(), avisos.clone());
    let (mut le, mut escreve) = stream.into_split();
    let (saida, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    tokio::spawn(async move {
        let _vaga = vaga;
        while let Some(b) = rx.recv().await {
            anda_escreve.enviando.store(true, Ordering::Relaxed);
            let r = match prazo_envio {
                Some(p) => escrever(&mut escreve, &b, p).await,
                None => escreve.write_all(&b).await.map(|()| true),
            };
            anda_escreve.andou();
            anda_escreve.enviando.store(false, Ordering::Relaxed);
            match r {
                Ok(true) => {}
                Ok(false) => {
                    tracing::debug!("conexão {id}: o par não lê o que mandamos, fechada");
                    // o par não lê: descarta o que ficou no buffer em vez de esperar por ele
                    let _ = socket2::SockRef::from(escreve.as_ref()).set_linger(Some(Duration::ZERO));
                    let _ = avisos_escreve.send(Aviso::Fechou { id });
                    return;
                }
                Err(e) => {
                    tracing::debug!("conexão {id}: envio acabou: {e}");
                    break;
                }
            }
        }
        let _ = escreve.shutdown().await;
    });
    let leitor = tokio::spawn(async move {
        loop {
            let r = match &moldura {
                Moldura::Servidor => quadro::ler_longo(&mut le, |_| quadro::LIMITE_GRANDE)
                    .await
                    .map(|(c, b)| (c, b, None)),
                Moldura::Par(l) => quadro::ler_par(&mut le, |c| l.limite(c), || anda_le.andou()).await,
                Moldura::Distribuida => quadro::ler_curto(&mut le, quadro::LIMITE_CURTO)
                    .await
                    .map(|(c, b)| (u32::from(c), b, None)),
            };
            match r {
                Ok((codigo, corpo, conta)) => {
                    let a = Aviso::Quadro {
                        id,
                        codigo,
                        corpo,
                        conta,
                    };
                    if avisos.send(a).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    tracing::debug!("conexão {id}: leitura acabou: {e}");
                    let _ = avisos.send(Aviso::Fechou { id });
                    return;
                }
            }
        }
    })
    .abort_handle();
    Laco {
        saida,
        leitor,
        andamento,
    }
}

/// Endereço IPv4 do outro lado (o protocolo só fala IPv4).
pub(crate) fn ipv4(a: SocketAddr) -> std::net::Ipv4Addr {
    match a {
        SocketAddr::V4(v) => *v.ip(),
        SocketAddr::V6(v) => v.ip().to_ipv4_mapped().unwrap_or(std::net::Ipv4Addr::UNSPECIFIED),
    }
}
