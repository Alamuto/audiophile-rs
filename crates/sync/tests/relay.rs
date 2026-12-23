//! O relay próprio (R11.8): um `iroh-relay` de verdade no processo, e PC e aparelho sem nenhum caminho por IP.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use serde_json::{Value, json};
use sync::aparelhos::Aparelho;
use sync::celular::{Celular, PcPareado};
use sync::ponto::{self, Rede};
use sync::protocolo::{ErroRemoto, Operacao, Qualidade};
use sync::proxy::Proxy;
use sync::servidor::{Aviso, ConfigServidor, Fonte, Hub, Servidor};

/// O tamanho de cada faixa que o PC de mentira tem.
const FAIXA: usize = 300_000;

struct HubNada;

impl Hub for HubNada {
    fn ouvir(&self, _: &Aparelho, _: &str, q: Qualidade) -> Result<Fonte, ErroRemoto> {
        use std::io::Write;
        let mut f = tempfile_de(q);
        f.write_all(&vec![7; FAIXA]).unwrap();
        Ok(Fonte {
            tamanho: Some(FAIXA as u64),
            arquivo: Arc::new(f),
            crescendo: None,
            tipo: "audio/ogg".into(),
            qualidade: q,
            rev: "1".into(),
            duracao_ms: 1000,
        })
    }

    fn atender(&self, _: &Aparelho, op: Operacao) -> Result<Value, ErroRemoto> {
        Ok(json!({ "feito": op.nome() }))
    }

    fn aviso(&self, _: Aviso) {}
}

fn onde(q: Qualidade) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("relay-som-{}-{}", std::process::id(), q.nome()))
}

fn tempfile_de(q: Qualidade) -> std::fs::File {
    let p = onde(q);
    std::fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(p)
        .unwrap()
}

/// Quantos bytes da faixa o proxy entregou.
async fn baixar(p: &Proxy, q: Qualidade) -> usize {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let url = format!("{}/abc?q={}", p.base(), q.nome());
    let (host, caminho) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
    let mut s = tokio::net::TcpStream::connect(host).await.unwrap();
    let r = format!("GET /{caminho} HTTP/1.1\r\nHost: {host}\r\n\r\n");
    s.write_all(r.as_bytes()).await.unwrap();
    let mut b = Vec::new();
    let _ = s.read_to_end(&mut b).await;
    let i = b.windows(4).position(|w| w == b"\r\n\r\n").expect("cabeçalho");
    b.len() - i - 4
}

async fn relay() -> (Server, iroh::RelayUrl) {
    let mut cfg = ServerConfig::default();
    cfg.relay = Some(RelayConfig::new((Ipv4Addr::LOCALHOST, 0)));
    let s = Server::spawn(cfg).await.expect("relay");
    let u = format!("http://{}", s.http_addr().unwrap());
    (s, ponto::ler_relay(&u).unwrap())
}

async fn ate(mut f: impl FnMut() -> bool, seg: u64) -> bool {
    for _ in 0..seg * 10 {
        if f() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn aparelho_chega_ao_pc_so_pelo_relay_proprio() {
    let dir = std::env::temp_dir().join(format!("relay-proprio-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cel_dir = dir.join("celular");
    std::fs::create_dir_all(&cel_dir).unwrap();
    let (servidor, url) = relay().await;

    let pc = Servidor::iniciar(
        ConfigServidor {
            chave: dir.join("pc.chave"),
            pareamento: dir.join("pareamento.json"),
            banco: dir.join("biblioteca.db"),
            nome: "PC".into(),
            rede: Rede::SoRelayProprio,
        },
        Arc::new(HubNada),
    )
    .await
    .unwrap();
    assert_eq!(pc.relay_ligado(), None);
    // com o PC cheio, o iroh demora a escolher o relay; o app só desiste depois de 30 s
    pc.usar_relay(Some(url.clone())).await;
    assert!(ate(|| pc.relay_ligado() == Some(true), 35).await, "o PC liga no relay");

    // o aparelho pareou antes e guardou o relay que veio no `eu`
    let guardado = PcPareado {
        pc: pc.id(),
        nome: "PC".into(),
        enderecos: vec![],
        relay: Some(url.to_string()),
        cursor: 0,
    };
    std::fs::write(cel_dir.join("pc.json"), serde_json::to_vec(&guardado).unwrap()).unwrap();
    let cel = Celular::abrir(&cel_dir, Rede::SoRelayProprio).await.unwrap();
    cel.cliente().parear(&pc.convite(), "Celular", "android").await.unwrap();
    assert!(pc.permitir(&Celular::id(&cel_dir).unwrap()));
    let eu = cel.chamar(Operacao::Eu).await.unwrap();
    assert_eq!(eu["relay"], json!(url.to_string()));
    assert_eq!(cel.cliente().lugar(), "relay");
    assert!(cel.cliente().idade().is_some());

    // uma faixa mais pesada que o teto (o direto caiu no meio dela) não vai pelo relay: o pedido é largado
    let cel = Arc::new(cel);
    let proxy = Proxy::iniciar(cel.clone()).await.unwrap();
    let (pesada, leve) = tokio::join!(baixar(&proxy, Qualidade::Opus160), baixar(&proxy, Qualidade::Opus96));
    assert_eq!((pesada, leve), (0, FAIXA));
    assert_eq!(proxy.numeros().bytes_relay, FAIXA as u64);
    drop(proxy);

    // tirado no PC: o aparelho esquece o endereço no próximo `eu` (a conexão aberta continua até cair)
    pc.usar_relay(None).await;
    let eu = cel.chamar(Operacao::Eu).await.unwrap();
    assert!(eu["relay"].is_null());
    assert_eq!(Celular::pareado(&cel_dir).unwrap().relay, None);

    cel.encerrar().await;
    pc.fechar().await;
    servidor.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    for q in [Qualidade::Opus160, Qualidade::Opus96] {
        let _ = std::fs::remove_file(onde(q));
    }
}
