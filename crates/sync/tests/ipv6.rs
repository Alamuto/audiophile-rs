//! O caminho direto por IPv6.
//!
//! Os testes comuns rodam em qualquer computador, pelo `::1`. O `laboratorio` é um papel (relay, PC ou celular) dos
//! roteiros `tools/rede/ipv6.sh` e `reconexao.sh`: no Docker, com dois roteadores e um firewall com estado em cada um.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sync::aparelhos::Aparelho;
use sync::celular::{Celular, PcPareado};
use sync::ponto::Rede;
use sync::protocolo::{ErroRemoto, Operacao, Qualidade};
use sync::proxy::{Preferencia, Proxy, escolher_qualidade};
use sync::servidor::{ConfigServidor, Fonte, Hub, Servidor};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Musica(PathBuf);

impl Hub for Musica {
    fn atender(&self, _: &Aparelho, op: Operacao) -> Result<Value, ErroRemoto> {
        Ok(json!({ "feito": op.nome() }))
    }

    fn ouvir(&self, _: &Aparelho, _faixa: &str, q: Qualidade) -> Result<Fonte, ErroRemoto> {
        let f = std::fs::File::open(&self.0).unwrap();
        Ok(Fonte {
            tamanho: Some(f.metadata().unwrap().len()),
            arquivo: Arc::new(f),
            crescendo: None,
            tipo: "audio/flac".into(),
            qualidade: q,
            rev: String::new(),
            duracao_ms: 1000,
        })
    }
}

async fn pc(dir: &Path, rede: Rede) -> Servidor {
    std::fs::create_dir_all(dir).unwrap();
    let som = dir.join("som.bin");
    let tamanho = std::env::var("TAMANHO").map_or(3_000_000, |v| v.parse().unwrap());
    std::fs::write(&som, vec![7u8; tamanho]).unwrap();
    Servidor::iniciar(
        ConfigServidor {
            chave: dir.join("pc.chave"),
            pareamento: dir.join("pareamento.json"),
            banco: dir.join("biblioteca.db"),
            nome: "PC".into(),
            rede,
        },
        Arc::new(Musica(som)),
    )
    .await
    .unwrap()
}

fn pasta(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ipv6-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// O tamanho que chegou de uma faixa.
async fn ouvir(cel: &Celular, q: Qualidade) -> usize {
    let op = Operacao::Ouvir {
        faixa: "abc".into(),
        qualidade: q,
        desde: 0,
        rev: String::new(),
    };
    let (_, b) = cel.cliente().baixar_corpo(op, 8 << 20).await.unwrap();
    b.len()
}

#[tokio::test(flavor = "multi_thread")]
async fn so_ipv6_e_o_original_toca_direto() {
    let dir = pasta("so");
    let v6: SocketAddr = "[::1]:0".parse().unwrap();
    let pc = pc(&dir.join("pc"), Rede::Fixo(v6)).await;
    let onde: Vec<_> = pc.endereco().ip_addrs().copied().collect();
    assert!(onde.iter().all(|a| a.is_ipv6()), "{onde:?}");
    let (cel, _) = Celular::parear(
        &dir.join("cel"),
        Rede::Fixo(v6),
        &pc.convite().link(),
        "Pixel",
        "celular",
        onde,
    )
    .await
    .unwrap();
    assert!(pc.permitir(&cel.cliente().id()));
    assert_eq!(cel.cliente().versao_ip(), "ipv6");
    let d = cel.chamar(Operacao::Diagnostico).await.unwrap();
    assert_eq!(d["ip"], "ipv6");
    let fora = Preferencia {
        fora: Qualidade::Original,
        ..Default::default()
    };
    let q = escolher_qualidade("direto", 0, 0, &fora);
    assert_eq!(q, Qualidade::Original);
    assert_eq!(ouvir(&cel, q).await, 3_000_000);
    cel.fechar().await;
    pc.fechar().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// O IPv6 guardado de ontem não vale mais: o IPv4 vivo responde sem a pessoa esperar por ele.
#[tokio::test(flavor = "multi_thread")]
async fn ipv6_morto_nao_atrasa_o_ipv4() {
    let dir = pasta("morto");
    let pc = pc(&dir.join("pc"), Rede::Loopback).await;
    let vivo = *pc
        .endereco()
        .ip_addrs()
        .find(|a| a.is_ipv4() && a.ip().is_loopback())
        .unwrap();
    let morto = std::net::UdpSocket::bind("[::1]:0").unwrap();
    let onde = vec![
        // ninguém responde nesta porta; e um endereço de internet que não existe mais
        morto.local_addr().unwrap(),
        "[2001:db8::dead]:4433".parse().unwrap(),
        vivo,
    ];
    let t = Instant::now();
    let (cel, _) = Celular::parear(
        &dir.join("cel"),
        Rede::Loopback,
        &pc.convite().link(),
        "Pixel",
        "celular",
        onde,
    )
    .await
    .unwrap();
    assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    assert!(pc.permitir(&cel.cliente().id()));
    // e o `eu` troca os endereços mortos pelos de agora
    cel.chamar(Operacao::Eu).await.unwrap();
    let guardados = Celular::pareado(&dir.join("cel")).unwrap().enderecos;
    assert!(!guardados.contains(&morto.local_addr().unwrap()), "{guardados:?}");
    cel.fechar().await;
    pc.fechar().await;
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------- o laboratório ----------

/// Em cada rede do laboratório o relay aparece em 127.0.0.1 (o `socat` leva até o de verdade).
const RELAY: &str = "http://127.0.0.1:3340";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "um papel do tools/rede/ipv6.sh"]
async fn laboratorio() {
    // RUST_LOG=iroh=debug VER=1 mostra o que cada lado fez
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_ansi(false)
        .init();
    let dir = PathBuf::from(std::env::var("LAB").expect("LAB: a pasta comum"));
    let relay = sync::ponto::ler_relay(RELAY).unwrap();
    match std::env::var("PAPEL").as_deref() {
        Ok("relay") => {
            let mut cfg = iroh_relay::server::ServerConfig::default();
            // escuta-todas-ignorado: o relay do laboratório (Linux, um namespace de rede por papel) precisa
            // ser alcançado das outras redes; o teste é `#[ignore]` e só roda pelo tools/rede/ipv6.sh
            cfg.relay = Some(iroh_relay::server::RelayConfig::new((Ipv4Addr::UNSPECIFIED, 3340)));
            let _s = iroh_relay::server::Server::spawn(cfg).await.unwrap();
            std::future::pending::<()>().await;
        }
        Ok("pc") => {
            let pc = pc(&dir.join("pc"), Rede::Laboratorio).await;
            pc.usar_relay(Some(relay)).await;
            while pc.relay_ligado() != Some(true) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            let _ = std::fs::create_dir_all(dir.join("cel"));
            let p = PcPareado {
                pc: pc.id(),
                nome: pc.convite().link(),
                enderecos: vec![],
                relay: Some(RELAY.into()),
                cursor: 0,
            };
            std::fs::write(dir.join("cel/pc.json"), serde_json::to_vec(&p).unwrap()).unwrap();
            loop {
                for a in pc.aparelhos() {
                    pc.permitir(&a.id);
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
        Ok("celular") => celular(&dir).await,
        p => panic!("PAPEL: {p:?}"),
    }
}

/// Fala com o PC sem parar e escreve, a cada meio segundo, por onde: `segundos caminho ip espera_ms`.
async fn celular(dir: &Path) {
    let casa = dir.join("cel");
    while !casa.join("pc.json").exists() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let guardado = Celular::pareado(&casa).unwrap();
    let t0 = Instant::now();
    let cel = Arc::new(Celular::abrir(&casa, Rede::Laboratorio).await.unwrap());
    if guardado.enderecos.is_empty() {
        let convite = sync::pareamento::Convite::ler(&guardado.nome).unwrap();
        cel.cliente().parear(&convite, "Pixel", "celular").await.unwrap();
    } else {
        println!("reabriu com {} endereços guardados", guardado.enderecos.len());
    }
    let proxy = Proxy::iniciar(cel.clone()).await.unwrap();
    // a qualidade que passa por todos os caminhos: pelo relay o proxy não leva mais que isto
    tokio::spawn(tocar(format!("{}/abc?q=opus96", proxy.base()), t0));
    // o Android avisa o app quando a rede muda (Pc.kt, `redeMudou`): aqui o roteiro escreve num arquivo
    let (avisado, aviso) = (cel.clone(), dir.join("rede"));
    tokio::spawn(async move {
        let mut antes = None;
        loop {
            let agora = std::fs::read(&aviso).ok();
            if agora != antes {
                antes = agora;
                avisado.rede_mudou().await;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    loop {
        let t = Instant::now();
        let r = cel.chamar(Operacao::Diagnostico).await;
        println!(
            "{:.1} {} {} {} {}",
            t0.elapsed().as_secs_f64(),
            cel.cliente().lugar(),
            if cel.cliente().versao_ip().is_empty() {
                "-"
            } else {
                cel.cliente().versao_ip()
            },
            t.elapsed().as_millis(),
            r.map(|_| "ok".to_owned())
                .unwrap_or_else(|e| format!("erro: {}", e.mensagem)),
        );
        if cel.cliente().lugar() == "relay" {
            cel.tentar_direto().await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// O player do app no pior caso: o Original de um CD (1 Mbit/s) e só 60 s de reserva (o mínimo dele; costuma ter até 5 min). Escreve
/// `SOM parou <ms>` a cada parada e `SOM reserva <s>` a cada segundo.
async fn tocar(url: String, t0: Instant) {
    let numero = |n: &str, padrao: f64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(padrao);
    let (por_s, reserva_s) = (numero("RITMO", 125_000.0), numero("RESERVA", 60.0));
    let resto = url.strip_prefix("http://").unwrap().to_owned();
    let (host, caminho) = resto.split_once('/').unwrap();
    let (mut veio, mut tocou, mut parado) = (0u64, 0.0f64, None::<Instant>);
    let (mut s, mut buf) = (None::<tokio::net::TcpStream>, vec![0u8; 16 * 1024]);
    let (mut antes, mut dito) = (Instant::now(), Instant::now());
    loop {
        let dt = antes.elapsed().as_secs_f64();
        antes = Instant::now();
        let reserva = veio as f64 / por_s - tocou;
        match parado {
            // como o app: recomeça com 4 s (1,5 s na primeira vez)
            Some(p) if reserva >= if tocou == 0.0 { 1.5 } else { 4.0 } => {
                let nome = if tocou == 0.0 { "começou" } else { "parou" };
                println!(
                    "SOM {nome} {} em {:.1}",
                    p.elapsed().as_millis(),
                    t0.elapsed().as_secs_f64()
                );
                parado = None;
            }
            Some(_) => {}
            None if reserva <= dt => parado = Some(Instant::now()),
            None => tocou += dt,
        }
        if dito.elapsed() > Duration::from_secs(1) {
            dito = Instant::now();
            println!("SOM reserva {reserva:.0}");
        }
        if reserva > reserva_s {
            tokio::time::sleep(Duration::from_millis(20)).await;
            continue;
        }
        let Some(c) = s.as_mut() else {
            // sem isto o sistema guardaria mais de 1 MB entre o proxy e o player, e a reserva pareceria nunca cair
            let c = tokio::net::TcpSocket::new_v4().unwrap();
            c.set_recv_buffer_size(16 * 1024).unwrap();
            let mut c = c.connect(host.parse().unwrap()).await.unwrap();
            let q = format!("GET /{caminho} HTTP/1.1\r\nHost: x\r\nRange: bytes={veio}-\r\n\r\n");
            c.write_all(q.as_bytes()).await.unwrap();
            s = Some(c);
            continue;
        };
        match tokio::time::timeout(Duration::from_millis(20), c.read(&mut buf)).await {
            // o cabeçalho entra na conta: são uns bytes em megas
            Ok(Ok(n)) if n > 0 => veio += n as u64,
            Err(_) => {}
            // o proxy desistiu: o player tenta de novo daqui a um segundo
            _ => {
                println!("SOM refez o pedido");
                s = None;
                tokio::time::sleep(Duration::from_millis(1000)).await;
            }
        }
    }
}
