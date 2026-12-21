//! O caminho direto por IPv6.
//!
//! Os testes comuns rodam em qualquer computador, pelo `::1`. O `laboratorio` é um papel (relay, PC ou celular) do
//! roteiro `tools/rede/ipv6.sh`: no Docker, com dois roteadores e um firewall com estado em cada um.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sync::aparelhos::Aparelho;
use sync::celular::{Celular, PcPareado};
use sync::ponto::Rede;
use sync::protocolo::{ErroRemoto, Operacao, Qualidade};
use sync::proxy::{Preferencia, escolher_qualidade};
use sync::servidor::{ConfigServidor, Fonte, Hub, Servidor};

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
    std::fs::write(&som, vec![7u8; 3_000_000]).unwrap();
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
    let pc = pc(&dir.join("pc"), Rede::Local).await;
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
        Rede::Local,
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
    let dir = PathBuf::from(std::env::var("LAB").expect("LAB: a pasta comum"));
    let relay = sync::ponto::ler_relay(RELAY).unwrap();
    match std::env::var("PAPEL").as_deref() {
        Ok("relay") => {
            let mut cfg = iroh_relay::server::ServerConfig::default();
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
    let cel = Celular::abrir(&casa, Rede::Laboratorio).await.unwrap();
    if guardado.enderecos.is_empty() {
        let convite = sync::pareamento::Convite::ler(&guardado.nome).unwrap();
        cel.cliente().parear(&convite, "Pixel", "celular").await.unwrap();
    } else {
        println!("reabriu com {} endereços guardados", guardado.enderecos.len());
    }
    loop {
        // o que o som sente: 200 kB que têm de chegar
        let t = Instant::now();
        let r = cel.cliente().medir(200_000).await;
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
