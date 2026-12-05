//! Prova 4 da R0: dois aparelhos se acham só pela chave pública e trocam dados cifrados (QUIC), direto
//! quando a rede deixa e por relay quando não deixa. Cada transferência é conferida por BLAKE3.
//!
//!   iroh-transfer receber                       mostra a chave deste aparelho e espera
//!   iroh-transfer enviar <chave> [--mb N] [--relay]
//!   iroh-transfer local [--mb N] [--relay]      os dois lados neste processo (medição)

use std::time::{Duration, Instant};

use iroh::address_lookup::AddrFilter;
use iroh::endpoint::{Connection, presets};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointId};

const ALPN: &[u8] = b"audiophile/prova4/1";
const BLOCO: usize = 1 << 20;

type Res<T> = Result<T, String>;

fn e<E: std::fmt::Display>(contexto: &'static str) -> impl Fn(E) -> String {
    move |err| format!("{contexto}: {err}")
}

async fn ponto(so_relay: bool) -> Res<Endpoint> {
    let mut b = Endpoint::builder(presets::N0);
    if so_relay {
        b = b.clear_ip_transports().addr_filter(AddrFilter::relay_only());
    }
    b.bind().await.map_err(e("abrir o ponto iroh"))
}

/// Dados de teste determinísticos (xorshift), rápidos de gerar e impossíveis de comprimir.
struct Gerador(u64);

impl Gerador {
    fn encher(&mut self, buf: &mut [u8]) {
        for c in buf.as_chunks_mut::<8>().0 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            *c = self.0.to_le_bytes();
        }
    }
}

#[derive(Debug, Clone)]
struct Receptor;

impl ProtocolHandler for Receptor {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let quem = conn.remote_id();
        let (mut envio, mut recepcao) = conn.accept_bi().await?;
        let mut cab = [0u8; 8];
        recepcao.read_exact(&mut cab).await.map_err(AcceptError::from_err)?;
        let total = u64::from_le_bytes(cab);
        let mut h = blake3::Hasher::new();
        let mut buf = vec![0u8; BLOCO];
        let mut recebidos = 0u64;
        while recebidos < total {
            let falta = (total - recebidos).min(BLOCO as u64) as usize;
            match recepcao.read(&mut buf[..falta]).await.map_err(AcceptError::from_err)? {
                Some(n) => {
                    h.update(&buf[..n]);
                    recebidos += n as u64;
                }
                None => break,
            }
        }
        envio
            .write_all(h.finalize().as_bytes())
            .await
            .map_err(AcceptError::from_err)?;
        envio.finish()?;
        println!(
            "[receptor] {} MB de {} conferidos",
            recebidos / 1_000_000,
            quem.fmt_short()
        );
        conn.closed().await;
        Ok(())
    }
}

fn caminho(conn: &Connection) -> String {
    match conn.paths().iter().find(|p| p.is_selected()) {
        Some(p) if p.is_relay() => format!(
            "relay ({:?}), RTT {:.1} ms",
            p.remote_addr(),
            p.rtt().as_secs_f64() * 1000.0
        ),
        Some(p) => format!(
            "direto ({:?}), RTT {:.1} ms",
            p.remote_addr(),
            p.rtt().as_secs_f64() * 1000.0
        ),
        None => "nenhum caminho selecionado".into(),
    }
}

async fn enviar(ep: &Endpoint, para: EndpointId, mb: u64) -> Res<()> {
    let t0 = Instant::now();
    let conn = tokio::time::timeout(Duration::from_secs(30), ep.connect(para, ALPN))
        .await
        .map_err(|_| "não achei o outro aparelho em 30 s".to_string())?
        .map_err(e("conectar"))?;
    println!(
        "[envio] conectado em {} ms, só pela chave pública; caminho: {}",
        t0.elapsed().as_millis(),
        caminho(&conn)
    );
    let (mut envio, mut recepcao) = conn.open_bi().await.map_err(e("abrir canal"))?;
    let total = mb * 1_000_000;
    envio
        .write_all(&total.to_le_bytes())
        .await
        .map_err(e("enviar cabeçalho"))?;
    let mut g = Gerador(0x00a0_d10f_11e5_eed5);
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; BLOCO];
    let t1 = Instant::now();
    let mut enviados = 0u64;
    let mut aviso = Instant::now();
    while enviados < total {
        let n = (total - enviados).min(BLOCO as u64) as usize;
        g.encher(&mut buf[..n]);
        h.update(&buf[..n]);
        envio.write_all(&buf[..n]).await.map_err(e("enviar"))?;
        enviados += n as u64;
        if aviso.elapsed() > Duration::from_secs(2) {
            println!("[envio] {} MB · {}", enviados / 1_000_000, caminho(&conn));
            aviso = Instant::now();
        }
    }
    envio.finish().map_err(e("fechar envio"))?;
    let mut resumo = [0u8; 32];
    recepcao.read_exact(&mut resumo).await.map_err(e("ler conferência"))?;
    let segundos = t1.elapsed().as_secs_f64();
    let ok = &resumo == h.finalize().as_bytes();
    println!(
        "[envio] {mb} MB em {segundos:.1} s = {:.1} MB/s ({:.0} Mbit/s); caminho no fim: {}",
        mb as f64 / segundos,
        mb as f64 * 8.0 / segundos,
        caminho(&conn)
    );
    println!(
        "[envio] BLAKE3 do outro lado {}",
        if ok { "IGUAL: nenhum byte alterado" } else { "DIFERENTE" }
    );
    conn.close(0u32.into(), b"ok");
    if ok { Ok(()) } else { Err("conferência falhou".into()) }
}

fn opcoes(args: &[String]) -> (u64, bool) {
    let mb = args
        .iter()
        .position(|a| a == "--mb")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(1000);
    (mb, args.iter().any(|a| a == "--relay"))
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("receber") => receber().await,
        Some("enviar") if args.len() > 1 => {
            let (mb, relay) = opcoes(&args);
            match args[1].parse::<EndpointId>() {
                Ok(id) => match ponto(relay).await {
                    Ok(ep) => {
                        let r = enviar(&ep, id, mb).await;
                        ep.close().await;
                        r
                    }
                    Err(x) => Err(x),
                },
                Err(x) => Err(format!("chave inválida: {x}")),
            }
        }
        Some("local") => {
            let (mb, relay) = opcoes(&args);
            local(mb, relay).await
        }
        _ => Err("uso: iroh-transfer receber | enviar <chave> [--mb N] [--relay] | local [--mb N] [--relay]".into()),
    };
    match r {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(x) => {
            eprintln!("erro: {x}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn receber() -> Res<()> {
    let ep = ponto(false).await?;
    let router = Router::builder(ep).accept(ALPN, Receptor).spawn();
    router.endpoint().online().await;
    println!(
        "chave deste aparelho (é tudo que o outro precisa):\n{}\n",
        router.endpoint().id()
    );
    println!("esperando… (Ctrl+C para sair)");
    tokio::signal::ctrl_c().await.map_err(e("esperar"))?;
    router.shutdown().await.map_err(e("encerrar"))?;
    Ok(())
}

async fn local(mb: u64, relay: bool) -> Res<()> {
    let receptor = Router::builder(ponto(relay).await?).accept(ALPN, Receptor).spawn();
    receptor.endpoint().online().await;
    let id = receptor.endpoint().id();
    println!(
        "receptor {} pronto{}",
        id.fmt_short(),
        if relay { " (só relay)" } else { "" }
    );
    let ep = ponto(relay).await?;
    ep.online().await;
    let r = enviar(&ep, id, mb).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    ep.close().await;
    receptor.shutdown().await.map_err(e("encerrar"))?;
    r
}
