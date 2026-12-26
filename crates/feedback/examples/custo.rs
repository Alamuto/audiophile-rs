//! Quanto custa registrar (docs/REGISTRO.md): `cargo run --release -p feedback --example custo -- PASTA`.
use std::time::Instant;

use feedback::trilha::{self, Dentro};
use tracing_subscriber::Layer as _;
use tracing_subscriber::prelude::*;

fn medir(nome: &str, n: u32, mut f: impl FnMut(u32)) {
    let t = Instant::now();
    for i in 0..n {
        f(i);
    }
    println!("{nome}: {:.2} µs", t.elapsed().as_secs_f64() * 1e6 / f64::from(n));
}

fn main() {
    let p = std::env::args().nth(1).expect("a pasta");
    trilha::ligar(std::path::Path::new(&p));
    let _ = tracing_subscriber::registry()
        .with(trilha::Camada.with_filter(trilha::filtro()))
        .try_init();
    let nome = String::from("Uma Música Qualquer");
    medir("ação com resultado", 20_000, |i| {
        let op = trilha::comecar_acao(
            "faixa.tocar",
            &[("alvo", trilha::cod("faixa", &nome).into()), ("n", i.into())],
        );
        let _d = Dentro::de(Some(op));
        trilha::terminar(op, "", &[]);
    });
    medir("evento", 20_000, |i| {
        trilha::passo("rede.chamada", &[("ms", i.into()), ("res", "ok".into())]);
    });
    medir(
        "tracing com um nome",
        20_000,
        |i| tracing::warn!(target: "engine", n = i, "falhou {nome}"),
    );
    medir("contínuo", 20_000, |i| {
        trilha::continuo("rolar", "albuns", &[("y", i.into())])
    });
    let t = Instant::now();
    trilha::gravar_ja();
    println!("gravar 80 mil linhas: {} ms", t.elapsed().as_millis());
    let t = Instant::now();
    let r = trilha::para_relato(400 * 1024, None);
    println!(
        "montar o registro: {} ms, {} KiB",
        t.elapsed().as_millis(),
        r.len() / 1024
    );
}
