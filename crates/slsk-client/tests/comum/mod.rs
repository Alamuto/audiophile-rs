//! Ajudantes dos testes: cliente completo e par "cru" (só a rede) contra o servidor falso.

#![allow(dead_code)]

use std::time::Duration;

use slsk_client::config::ConfigSoulseek;
use slsk_client::{Cliente, Estado, Evento, Pedido};
use slsk_net::falso::ServidorFalso;
use slsk_net::{Comando, Opcoes, Rede};
use tokio::sync::mpsc;

pub const ESPERA: Duration = Duration::from_secs(15);

pub fn config(fs: &ServidorFalso, usuario: &str, pasta: &std::path::Path) -> ConfigSoulseek {
    let mut c = ConfigSoulseek {
        servidor: "127.0.0.1".into(),
        porta_servidor: fs.porta(),
        usuario: usuario.into(),
        interface: "127.0.0.1".into(),
        porta_de: 0,
        porta_ate: 0,
        mapear_porta: false,
        ..ConfigSoulseek::default()
    };
    c.transferencias.pasta_downloads = pasta.join("downloads");
    c.transferencias.pasta_incompletos = pasta.join("incompletos");
    c.transferencias.pasta_recebidos = pasta.join("recebidos");
    c
}

pub fn pasta_temp(nome: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("audiophile-slsk-{nome}-{}", fastrand::u64(..)));
    std::fs::create_dir_all(&p).unwrap();
    p
}

pub async fn cliente(fs: &ServidorFalso, usuario: &str) -> (Cliente, std::path::PathBuf) {
    let pasta = pasta_temp(usuario);
    let c = cliente_com(config(fs, usuario, &pasta), &pasta).await;
    (c, pasta)
}

pub async fn cliente_com(cfg: ConfigSoulseek, pasta: &std::path::Path) -> Cliente {
    let c = Cliente::iniciar(cfg, pasta.to_path_buf()).unwrap();
    c.pedir(Pedido::Conectar { senha: "senha".into() });
    esperar(&c, |e| matches!(e, Evento::Estado(Estado::Conectado { .. }))).await;
    c
}

/// Espera um evento que satisfaça `f`, descartando os outros.
pub async fn esperar(c: &Cliente, mut f: impl FnMut(&Evento) -> bool) -> Evento {
    let rx = c.eventos();
    tokio::time::timeout(ESPERA, async {
        loop {
            let e = rx.recv().await.expect("cliente parou");
            if f(&e) {
                return e;
            }
        }
    })
    .await
    .expect("evento não chegou a tempo")
}

/// Um par só com a rede, para fazer o papel do outro lado.
pub struct Cru {
    pub rede: Rede,
    pub ev: mpsc::UnboundedReceiver<slsk_net::Evento>,
}

impl Cru {
    pub async fn entrar(fs: &ServidorFalso, usuario: &str) -> Self {
        let (rede, ev) = Rede::iniciar();
        let mut c = Self { rede, ev };
        c.rede.enviar(Comando::Conectar(Opcoes {
            servidor: "127.0.0.1".into(),
            porta_servidor: fs.porta(),
            portas: (0, 0),
            mapear_porta: false,
            ip_local: Some(std::net::Ipv4Addr::LOCALHOST),
            escuta: std::net::Ipv4Addr::LOCALHOST,
            espera: (1, 1),
            ..Opcoes::novo(usuario, "senha")
        }));
        c.esperar(|e| matches!(e, slsk_net::Evento::Estado(Estado::Conectado { .. })))
            .await;
        // o servidor só manda buscas a quem já avisou que está sem pai, e o aviso sai logo depois do
        // "conectado": sem esperar por ele, uma busca feita nesse meio-tempo não chega a este par
        tokio::time::timeout(ESPERA, async {
            while !fs.recebidas(usuario).iter().any(|m| m == "HaveNoParent") {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("o par não avisou que está sem pai");
        c
    }

    pub async fn esperar(&mut self, mut f: impl FnMut(&slsk_net::Evento) -> bool) -> slsk_net::Evento {
        tokio::time::timeout(ESPERA, async {
            loop {
                let e = self.ev.recv().await.expect("rede parou");
                if f(&e) {
                    return e;
                }
            }
        })
        .await
        .expect("evento não chegou a tempo")
    }
}
