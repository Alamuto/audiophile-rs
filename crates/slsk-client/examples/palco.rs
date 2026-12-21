//! Palco para testar o app à mão sem a rede de verdade: um servidor Soulseek falso em 127.0.0.1 e um par ("bia")
//! que compartilha uma pasta.
//!
//! `cargo run -p slsk-client --example palco -- RASCUNHO PASTA_COM_MUSICA`
//!
//! A porta sai em `RASCUNHO/porta.txt`. Os comandos são lidos de `RASCUNHO/comandos.txt`, um por linha, conforme
//! chegam: `conta NOME SENHA`, `mudo sim|nao`, `sem_registro sim|nao`, `derrubar NOME`, `calar` (tira a bia),
//! `fim`. No app: `--portatil PERFIL`, com `servidor = "127.0.0.1"` e a `porta_servidor` no `config.toml` dele.

use std::path::PathBuf;
use std::time::Duration;

use slsk_client::config::{ConfigSoulseek, Pasta};
use slsk_client::{Cliente, Pedido};
use slsk_net::falso::ServidorFalso;

fn main() {
    let mut a = std::env::args().skip(1).map(PathBuf::from);
    let (Some(dir), Some(musica)) = (a.next(), a.next()) else {
        eprintln!("uso: palco RASCUNHO PASTA_COM_MUSICA");
        std::process::exit(2);
    };
    std::fs::create_dir_all(&dir).expect("a pasta de rascunho");
    let comandos = dir.join("comandos.txt");
    let _ = std::fs::remove_file(&comandos);
    let rt = tokio::runtime::Runtime::new().expect("o tokio");
    let servidor = rt.block_on(ServidorFalso::iniciar()).expect("o servidor falso");
    let bia = dir.join("bia");
    let mut c = ConfigSoulseek {
        ligado: true,
        servidor: "127.0.0.1".into(),
        porta_servidor: servidor.porta(),
        usuario: "bia".into(),
        interface: "127.0.0.1".into(),
        porta_de: 42_300,
        porta_ate: 42_399,
        mapear_porta: false,
        ..Default::default()
    };
    c.transferencias.pasta_downloads = bia.join("downloads");
    c.transferencias.pasta_incompletos = bia.join("incompletos");
    c.transferencias.pasta_recebidos = bia.join("recebidos");
    c.transferencias.compartilhadas = vec![Pasta {
        nome: "Musica".into(),
        caminho: musica,
    }];
    let mut par = Some(Cliente::iniciar(c, bia).expect("a bia"));
    if let Some(p) = &par {
        p.pedir(Pedido::Conectar { senha: "senha".into() });
    }
    std::fs::write(dir.join("porta.txt"), servidor.porta().to_string()).expect("a porta");
    println!("porta {}", servidor.porta());
    let mut lidos = 0;
    loop {
        std::thread::sleep(Duration::from_millis(200));
        let texto = std::fs::read_to_string(&comandos).unwrap_or_default();
        for l in texto.lines().skip(lidos) {
            lidos += 1;
            let p: Vec<&str> = l.split_whitespace().collect();
            match p.as_slice() {
                ["conta", nome, senha] => servidor.conta(nome, senha),
                ["mudo", v] => servidor.mudo(*v == "sim"),
                ["sem_registro", v] => servidor.sem_registro(*v == "sim"),
                ["derrubar", nome] => servidor.derrubar(nome),
                ["calar"] => drop(par.take()),
                ["fim"] => return,
                _ => eprintln!("não entendi: {l}"),
            }
        }
        println!("{:?}", servidor.conectados());
        std::thread::sleep(Duration::from_millis(800));
    }
}
