//! A interface travou? A linha dela dá um sinal várias vezes por segundo ([`pulso`]); se ele falta, outra linha
//! registra há quanto tempo e o que estava em andamento, com a interface ainda presa.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::trilha;

static ULTIMO: AtomicU64 = AtomicU64::new(0);

fn agora() -> u64 {
    static T: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    u64::try_from(T.get_or_init(Instant::now).elapsed().as_millis())
        .unwrap_or(u64::MAX)
        .max(1)
}

/// A interface está viva.
pub fn pulso() {
    ULTIMO.store(agora(), Ordering::Relaxed);
}

/// Começa a vigiar (uma vez), a partir do primeiro sinal. Sem sinal por `limite`, é travamento.
pub fn ligar(limite: Duration) {
    static UMA: std::sync::Once = std::sync::Once::new();
    let limite = limite.as_millis() as u64;
    UMA.call_once(|| {
        let _ = std::thread::Builder::new().name("vigia".into()).spawn(move || {
            let mut presa: Option<u64> = None;
            let mut antes = agora();
            loop {
                std::thread::sleep(Duration::from_millis(200));
                let t = agora();
                // o computador dormiu (esta linha também parou): não é a interface
                if t - antes > 2_000 {
                    trilha::evento("sistema.dormiu", &[("s", ((t - antes) / 1000).into())]);
                    pulso();
                }
                antes = t;
                let u = ULTIMO.load(Ordering::Relaxed);
                // a janela ainda está abrindo
                if u == 0 {
                    continue;
                }
                match presa {
                    None if t.saturating_sub(u) > limite => {
                        presa = Some(u);
                        trilha::aviso(
                            "interface.presa",
                            &[
                                ("ha_ms", t.saturating_sub(u).into()),
                                ("fazendo", trilha::em_andamento()),
                            ],
                        );
                    }
                    Some(de) if u > de => {
                        presa = None;
                        trilha::aviso("interface.voltou", &[("ms", (u - de).into())]);
                    }
                    _ => {}
                }
            }
        });
    });
}
