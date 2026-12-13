//! Repro do item 1 do retorno da R9: pausa, espera, retoma; imprime a posição.
#[cfg(not(windows))]
fn main() {
    eprintln!("só no Windows (WASAPI)");
}

#[cfg(windows)]
fn main() {
    use core_audio::{fila::Item, player::Player, wasapi::AbridorWasapi};
    use std::time::Duration;
    let arq = std::env::args().nth(1).expect("arquivo");
    let espera: u64 = std::env::args().nth(2).map(|s| s.parse().unwrap()).unwrap_or(5);
    let p = Player::novo(Box::new(AbridorWasapi), |_| {});
    p.definir_volume(0.02);
    p.tocar_fila(vec![Item::arquivo(std::path::Path::new(&arq))], 0);
    let t0 = std::time::Instant::now();
    let pos = |p: &Player| p.instantaneo().posicao;
    std::thread::sleep(Duration::from_secs(3));
    println!("{:5.2}s tocando  pos {:.2}", t0.elapsed().as_secs_f64(), pos(&p));
    p.pausar();
    for _ in 0..espera * 2 {
        std::thread::sleep(Duration::from_millis(500));
        println!("{:5.2}s pausado  pos {:.2}", t0.elapsed().as_secs_f64(), pos(&p));
    }
    p.tocar();
    for _ in 0..12 {
        std::thread::sleep(Duration::from_millis(50));
        println!("{:5.2}s retomado pos {:.2}", t0.elapsed().as_secs_f64(), pos(&p));
    }
    p.parar();
}
