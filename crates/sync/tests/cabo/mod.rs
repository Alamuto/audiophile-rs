//! O "cabo" dos testes: um proxy UDP entre o aparelho e o PC, que corta, limita a banda, atrasa e perde pacotes.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::net::UdpSocket;

/// Proxy UDP: o aparelho fala com `addr`, o cabo repassa ao PC.
pub struct Cabo {
    pub addr: SocketAddr,
    pub cortado: Arc<AtomicBool>,
    /// bytes por segundo em cada sentido (0 = sem limite)
    pub banda: Arc<AtomicU64>,
    /// pacotes perdidos por mil
    pub perda: Arc<AtomicU32>,
    /// atraso de ida, em ms
    pub atraso: Arc<AtomicU64>,
}

impl Cabo {
    pub async fn ligar(pc: SocketAddr) -> Self {
        // o aparelho só tem IPv6 e o PC só IPv4: o único caminho é este cabo (senão o iroh acha o
        // endereço do PC dentro da conexão e passa por fora)
        let lado_ap = Arc::new(UdpSocket::bind("[::1]:0").await.unwrap());
        let lado_pc = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let addr = lado_ap.local_addr().unwrap();
        let cortado = Arc::new(AtomicBool::new(false));
        let banda = Arc::new(AtomicU64::new(0));
        let perda = Arc::new(AtomicU32::new(0));
        let atraso = Arc::new(AtomicU64::new(0));
        let aparelho: Arc<Mutex<Option<SocketAddr>>> = Default::default();
        // aparelho → PC
        {
            let (de, para, ap) = (lado_ap.clone(), lado_pc.clone(), aparelho.clone());
            let tx = sentido(para, cortado.clone(), banda.clone(), perda.clone(), atraso.clone(), 1);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                loop {
                    // no Windows um ICMP "porta fechada" vira erro no próximo recv: segue
                    let r = de.recv_from(&mut buf).await;
                    let Ok((n, de_onde)) = r else { continue };
                    *ap.lock().unwrap() = Some(de_onde);
                    let _ = tx.send((buf[..n].to_vec(), pc));
                }
            });
        }
        // PC → aparelho
        {
            let (de, para, ap) = (lado_pc.clone(), lado_ap.clone(), aparelho.clone());
            let tx = sentido(para, cortado.clone(), banda.clone(), perda.clone(), atraso.clone(), 2);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                loop {
                    let r = de.recv_from(&mut buf).await;
                    let Ok((n, _)) = r else { continue };
                    let alvo = *ap.lock().unwrap();
                    if let Some(a) = alvo {
                        let _ = tx.send((buf[..n].to_vec(), a));
                    }
                }
            });
        }
        Self {
            addr,
            cortado,
            banda,
            perda,
            atraso,
        }
    }

    pub fn cortar(&self, c: bool) {
        self.cortado.store(c, Ordering::SeqCst);
    }
}

/// Um sentido do cabo: fila com ritmo (banda), atraso, perda e um buffer de roteador (256 KB).
fn sentido(
    sock: Arc<UdpSocket>,
    cortado: Arc<AtomicBool>,
    banda: Arc<AtomicU64>,
    perda: Arc<AtomicU32>,
    atraso: Arc<AtomicU64>,
    semente: u64,
) -> tokio::sync::mpsc::UnboundedSender<(Vec<u8>, SocketAddr)> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(Vec<u8>, SocketAddr)>();
    let na_fila = Arc::new(AtomicU64::new(0));
    let (tx2, mut rx2) = tokio::sync::mpsc::unbounded_channel::<(Instant, Vec<u8>, SocketAddr)>();
    // entrada: decide perda, ritmo e hora de saída
    {
        let na_fila = na_fila.clone();
        tokio::spawn(async move {
            let mut livre = Instant::now();
            let mut x = 0x9E37_79B9_7F4A_7C15u64 ^ semente;
            while let Some((p, para)) = rx.recv().await {
                if cortado.load(Ordering::SeqCst) {
                    continue;
                }
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                if (x % 1000) < perda.load(Ordering::Relaxed) as u64 {
                    continue;
                }
                let agora = Instant::now();
                let b = banda.load(Ordering::Relaxed);
                if b > 0 {
                    if na_fila.load(Ordering::Relaxed) > 256 * 1024 {
                        continue; // buffer cheio: o roteador joga fora
                    }
                    livre = livre.max(agora) + Duration::from_secs_f64(p.len() as f64 / b as f64);
                } else {
                    livre = agora;
                }
                let sai = livre + Duration::from_millis(atraso.load(Ordering::Relaxed));
                na_fila.fetch_add(p.len() as u64, Ordering::Relaxed);
                let _ = tx2.send((sai, p, para));
            }
        });
    }
    // saída, na ordem e na hora: uma linha própria esperando com o relógio fino (o timer do tokio no
    // Windows tem ~15 ms e soltava os pacotes em rajadas, o que enchia o buffer do UDP e falseava a medida)
    std::thread::spawn(move || {
        while let Some((sai, p, para)) = rx2.blocking_recv() {
            while Instant::now() < sai {
                if sai - Instant::now() > Duration::from_millis(2) {
                    std::thread::sleep(Duration::from_micros(500));
                } else {
                    std::hint::spin_loop();
                }
            }
            na_fila.fetch_sub(p.len() as u64, Ordering::Relaxed);
            let _ = sock.try_send_to(&p, para);
        }
    });
    tx
}
