//! O relay próprio (R11.8): um `iroh-relay` de verdade no processo, e PC e aparelho sem nenhum caminho por IP.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use serde_json::{Value, json};
use sync::aparelhos::Aparelho;
use sync::celular::{Celular, PcPareado};
use sync::ponto::{self, Rede};
use sync::protocolo::{ErroRemoto, Operacao};
use sync::servidor::{Aviso, ConfigServidor, Hub, Servidor};

struct HubNada;

impl Hub for HubNada {
    fn atender(&self, _: &Aparelho, op: Operacao) -> Result<Value, ErroRemoto> {
        Ok(json!({ "feito": op.nome() }))
    }

    fn aviso(&self, _: Aviso) {}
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

    // tirado no PC: o aparelho esquece o endereço no próximo `eu` (a conexão aberta continua até cair)
    pc.usar_relay(None).await;
    let eu = cel.chamar(Operacao::Eu).await.unwrap();
    assert!(eu["relay"].is_null());
    assert_eq!(Celular::pareado(&cel_dir).unwrap().relay, None);

    cel.fechar().await;
    pc.fechar().await;
    servidor.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
