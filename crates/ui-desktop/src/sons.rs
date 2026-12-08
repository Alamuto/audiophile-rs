//! Sons da interface, sintetizados (sem arquivos), com o timbre do v1: sino suave com eco curto e
//! escuro (design system, seção 7).
//!
//! - tocam `level-db` abaixo do volume da música, e a música abaixa por baixo (`Player::abaixar`);
//! - **mudos no modo exclusivo**: nunca entram no fluxo bit-perfect (memorando, R2.2);
//! - o mesmo som não repete antes de `min-gap-ms`.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use core_audio::saida::{Pedido, TipoAmostra};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Som {
    /// pedido feito, entrou na fila
    Enviado,
    /// algo ficou pronto
    Chegou,
    /// precisa de você
    Atencao,
    /// algo falhou
    Erro,
    /// aparelho conectado
    Pareado,
}

impl Som {
    pub const TODOS: [Som; 5] = [Som::Enviado, Som::Chegou, Som::Atencao, Som::Erro, Som::Pareado];

    pub fn nome(self) -> &'static str {
        match self {
            Som::Enviado => "enviado",
            Som::Chegou => "chegou",
            Som::Atencao => tr!("atenção"),
            Som::Erro => "erro",
            Som::Pareado => "pareado",
        }
    }

    /// (início em s, frequência em Hz, intensidade, abafado)
    fn notas(self) -> Vec<(f32, f32, f32, bool)> {
        const RE5: f32 = 587.33;
        const FA5S: f32 = 739.99;
        const LA5: f32 = 880.0;
        const RE6: f32 = 1174.66;
        const LA4: f32 = 440.0;
        const FA4S: f32 = 369.99;
        match self {
            Som::Enviado => vec![(0.0, RE5, 0.8, false), (0.09, LA5, 0.7, false)],
            Som::Chegou => vec![
                (0.0, RE5, 0.7, false),
                (0.11, FA5S, 0.65, false),
                (0.22, LA5, 0.65, false),
                (0.36, RE6, 0.75, false),
            ],
            Som::Atencao => vec![(0.0, LA5, 0.6, false), (0.2, LA5, 0.5, false)],
            Som::Erro => vec![(0.0, LA4, 0.8, true), (0.13, FA4S, 0.8, true)],
            Som::Pareado => vec![
                (0.0, RE5, 0.7, false),
                (0.14, LA5, 0.8, false),
                (0.14, RE6, 0.25, false),
            ],
        }
    }
}

/// Sintetiza o som em `taxa`, estéreo intercalado, pico em 1,0.
pub fn sintetizar(som: Som, taxa: u32) -> Vec<f32> {
    let notas = som.notas();
    let fim = notas.iter().map(|n| n.0).fold(0.0, f32::max) + 1.0;
    let n = (fim * taxa as f32) as usize;
    let mut mono = vec![0.0f32; n];
    // parciais de sino (inarmônicos), cada um com o seu decaimento
    const PARCIAIS: [(f32, f32, f32); 5] = [
        (1.0, 1.0, 0.9),
        (2.0, 0.42, 0.55),
        (2.76, 0.22, 0.35),
        (5.4, 0.09, 0.18),
        (8.93, 0.04, 0.10),
    ];
    for (inicio, f, amp, abafado) in notas {
        let i0 = (inicio * taxa as f32) as usize;
        for (k, (mult, a, decai)) in PARCIAIS.iter().enumerate() {
            if abafado && k >= 2 {
                continue;
            }
            let decai = if abafado { decai * 0.6 } else { *decai };
            let w = std::f32::consts::TAU * f * mult / taxa as f32;
            for (j, s) in mono[i0..].iter_mut().enumerate() {
                let t = j as f32 / taxa as f32;
                // ataque de 4 ms, sem clique
                let ataque = (t / 0.004).min(1.0);
                let env = ataque * (-t / decai).exp();
                if env < 1e-4 && t > 0.01 {
                    break;
                }
                *s += amp * a * env * (w * j as f32).sin();
            }
        }
    }
    // eco curto e escuro: 95 ms, passa-baixa de um polo, -12 dB
    let atraso = (0.095 * taxa as f32) as usize;
    let mut eco = vec![0.0f32; n];
    let mut lp = 0.0f32;
    for i in atraso..n {
        lp += 0.18 * (mono[i - atraso] - lp);
        eco[i] = lp * 0.25;
    }
    let pico = mono
        .iter()
        .zip(&eco)
        // o canal esquerdo leva o eco a 110%: o pico é medido já com o espalhamento
        .map(|(a, b)| (a + b * 1.1).abs().max((a + b * 0.9).abs()))
        .fold(0.0, f32::max)
        .max(1e-6);
    let mut out = Vec::with_capacity(n * 2);
    // os últimos 200 ms descem em cosseno: o sino é cortado sem clique
    let cauda = (0.2 * taxa as f32) as usize;
    for i in 0..n {
        let resta = n - i;
        let saida = if resta < cauda {
            0.5 - 0.5 * (std::f32::consts::PI * resta as f32 / cauda as f32).cos()
        } else {
            1.0
        };
        // o eco abre um pouco para os lados
        let (a, e) = (mono[i] / pico * saida, eco[i] / pico * saida);
        out.push(a + e * 1.1);
        out.push(a + e * 0.9);
    }
    out
}

pub struct Pedir {
    pub som: Som,
    /// volume da música, 0 a 1
    pub volume: f32,
}

/// Toca os sons numa linha de execução própria, no modo compartilhado.
pub struct Sons {
    tx: Sender<Pedir>,
    ultimo: HashMap<Som, Instant>,
}

impl Sons {
    pub fn novo() -> Self {
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new()
            .name("sons-interface".into())
            .spawn(move || tocador(rx));
        Self {
            tx,
            ultimo: HashMap::new(),
        }
    }

    /// Toca se as regras deixam. Devolve a duração (para abaixar a música) ou `None` se ficou mudo.
    pub fn tocar(&mut self, som: Som, volume: f32, ligados: bool, exclusivo: bool) -> Option<f32> {
        if !ligados || exclusivo || volume <= 0.0 {
            return None;
        }
        let gap = Duration::from_millis(crate::tokens::t().som.intervalo_min_ms);
        let agora = Instant::now();
        if self.ultimo.get(&som).is_some_and(|t| agora - *t < gap) {
            return None;
        }
        self.ultimo.insert(som, agora);
        self.tx.send(Pedir { som, volume }).ok()?;
        let fim = som.notas().iter().map(|n| n.0).fold(0.0, f32::max);
        Some(fim + 0.45)
    }
}

fn tocador(rx: Receiver<Pedir>) {
    let abridor = engine::audio::abridor_padrao();
    let nivel = 10f32.powf(crate::tokens::t().som.nivel_db / 20.0);
    while let Ok(p) = rx.recv() {
        let pedido = Pedido {
            dispositivo: None,
            taxa: 48_000,
            canais: 2,
            bits: None,
            exclusivo: false,
        };
        let Ok(f) = abridor.negociar(&pedido) else { continue };
        let Ok(mut saida) = abridor.abrir(&pedido, f) else {
            continue;
        };
        let mut amostras = sintetizar(p.som, f.taxa);
        let ganho = nivel * p.volume.clamp(0.0, 1.0);
        amostras.iter_mut().for_each(|s| *s *= ganho);
        let amostras = ajustar_canais(&amostras, f.canais);
        let mut pos = 0;
        while pos < amostras.len() {
            let Ok(q) = saida.esperar_espaco() else { break };
            let k = (q * f.canais).min(amostras.len() - pos);
            if k == 0 {
                continue;
            }
            let int = matches!(f.amostra, TipoAmostra::Int { .. });
            if saida.escrever(&amostras[pos..pos + k], int).is_err() {
                break;
            }
            pos += k;
        }
        // deixa o fim sair antes de fechar
        std::thread::sleep(Duration::from_millis(120));
        let _ = saida.parar();
    }
}

fn ajustar_canais(estereo: &[f32], canais: usize) -> Vec<f32> {
    if canais == 2 {
        return estereo.to_vec();
    }
    let mut v = Vec::with_capacity(estereo.len() / 2 * canais);
    for &[e, d] in estereo.as_chunks::<2>().0 {
        v.extend((0..canais).map(|c| match c {
            0 => e,
            1 => d,
            _ => 0.0,
        }));
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sons_tem_pico_unitario_e_comecam_sem_clique() {
        for s in Som::TODOS {
            let v = sintetizar(s, 48_000);
            let pico = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!((0.95..=1.0001).contains(&pico), "{s:?}: {pico}");
            // primeiro 1 ms quase mudo (ataque de 4 ms)
            assert!(v[..96].iter().all(|x| x.abs() < 0.35), "{s:?}");
            // termina em silêncio
            assert!(v[v.len() - 200..].iter().all(|x| x.abs() < 0.01), "{s:?}");
        }
    }

    #[test]
    fn regras_mudo_no_exclusivo_e_intervalo() {
        let mut s = Sons::novo();
        assert!(s.tocar(Som::Erro, 1.0, true, true).is_none(), "exclusivo: mudo");
        assert!(s.tocar(Som::Erro, 1.0, false, false).is_none(), "desligados");
        assert!(s.tocar(Som::Erro, 0.0, true, false).is_none(), "volume zero");
    }
}
