//! Importação de perfis do AutoEQ (e do Equalizer APO) para o equalizador de 10 bandas.
//!
//! Lê os três formatos que o AutoEQ publica para cada fone:
//! - `ParametricEQ.txt` (e `FixedBandEQ.txt`): `Filter N: ON PK Fc 105 Hz Gain 6.3 dB Q 0.70`,
//!   com filtros PK, LSC e HSC;
//! - `GraphicEQ.txt`: `GraphicEQ: 20 -6.4; 21 -6.4; …` (frequência e ganho).
//!
//! O alvo é a resposta desses filtros. As 10 bandas daqui (picos de uma oitava, os mesmos
//! filtros do `dsp`) são ajustadas a esse alvo por mínimos quadrados numa grade logarítmica de
//! 20 Hz a 20 kHz. O pré-amplificador do arquivo é ignorado: o equalizador daqui já desce o
//! tanto do maior reforço.

use crate::dsp::{BANDAS, LIMITE_DB};
use std::f64::consts::PI;

const TAXA: f64 = 48_000.0;
const PONTOS: usize = 120;

/// De onde veio o perfil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    Parametrico,
    Grafico,
}

#[derive(Debug, Clone)]
pub struct Perfil {
    /// Ganhos das 10 bandas (dB, ±12, arredondados a 0,1).
    pub ganhos: [f32; 10],
    /// Quanto as 10 bandas se afastam do alvo (raiz do erro quadrático médio, dB).
    pub erro_db: f32,
    /// Filtros que não dá para reproduzir (passa-alta, passa-baixa…), deixados de fora.
    pub ignorados: usize,
    pub formato: Formato,
}

#[derive(Clone, Copy)]
enum Tipo {
    Pico,
    PrateleiraGraves,
    PrateleiraAgudos,
}

#[derive(Clone, Copy)]
struct Filtro {
    tipo: Tipo,
    fc: f64,
    ganho: f64,
    q: f64,
}

/// Coeficientes RBJ normalizados (b0, b1, b2, a1, a2).
fn coeficientes(f: Filtro) -> [f64; 5] {
    let fc = f.fc.clamp(10.0, TAXA * 0.45);
    let a = 10f64.powf(f.ganho / 40.0);
    let w = 2.0 * PI * fc / TAXA;
    let (s, c) = w.sin_cos();
    let alfa = s / (2.0 * f.q.max(0.05));
    let (b0, b1, b2, a0, a1, a2) = match f.tipo {
        Tipo::Pico => (
            1.0 + alfa * a,
            -2.0 * c,
            1.0 - alfa * a,
            1.0 + alfa / a,
            -2.0 * c,
            1.0 - alfa / a,
        ),
        Tipo::PrateleiraGraves => {
            let r = 2.0 * a.sqrt() * alfa;
            (
                a * ((a + 1.0) - (a - 1.0) * c + r),
                2.0 * a * ((a - 1.0) - (a + 1.0) * c),
                a * ((a + 1.0) - (a - 1.0) * c - r),
                (a + 1.0) + (a - 1.0) * c + r,
                -2.0 * ((a - 1.0) + (a + 1.0) * c),
                (a + 1.0) + (a - 1.0) * c - r,
            )
        }
        Tipo::PrateleiraAgudos => {
            let r = 2.0 * a.sqrt() * alfa;
            (
                a * ((a + 1.0) + (a - 1.0) * c + r),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
                a * ((a + 1.0) + (a - 1.0) * c - r),
                (a + 1.0) - (a - 1.0) * c + r,
                2.0 * ((a - 1.0) - (a + 1.0) * c),
                (a + 1.0) - (a - 1.0) * c - r,
            )
        }
    };
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

/// Resposta em dB de um filtro na frequência `f`.
fn resposta_db(k: [f64; 5], f: f64) -> f64 {
    let w = 2.0 * PI * f / TAXA;
    let (c1, s1) = (w.cos(), -w.sin());
    let (c2, s2) = ((2.0 * w).cos(), -(2.0 * w).sin());
    let (nr, ni) = (k[0] + k[1] * c1 + k[2] * c2, k[1] * s1 + k[2] * s2);
    let (dr, di) = (1.0 + k[3] * c1 + k[4] * c2, k[3] * s1 + k[4] * s2);
    10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di)).max(1e-30).log10()
}

fn grade() -> Vec<f64> {
    let (a, b) = (20f64.ln(), 20_000f64.ln());
    (0..PONTOS)
        .map(|i| (a + (b - a) * i as f64 / (PONTOS - 1) as f64).exp())
        .collect()
}

/// Número depois da palavra-chave (`Fc 105`, `Gain -2.4`, `Q 0.70`), sem diferenciar maiúsculas.
fn valor_apos(tokens: &[&str], chave: &str) -> Option<f64> {
    let i = tokens.iter().position(|t| t.eq_ignore_ascii_case(chave))?;
    tokens.get(i + 1)?.replace(',', ".").parse().ok()
}

fn ler_filtro(linha: &str) -> Result<Option<Filtro>, ()> {
    let tokens: Vec<&str> = linha.split_whitespace().collect();
    if tokens.iter().any(|t| t.eq_ignore_ascii_case("OFF")) {
        return Ok(None);
    }
    let Some(on) = tokens.iter().position(|t| t.eq_ignore_ascii_case("ON")) else {
        return Ok(None);
    };
    let tipo_txt = tokens.get(on + 1).copied().unwrap_or("").to_ascii_uppercase();
    let tipo = match tipo_txt.as_str() {
        "PK" | "PEQ" | "MODAL" => Tipo::Pico,
        "LSC" | "LS" | "LSQ" => Tipo::PrateleiraGraves,
        "HSC" | "HS" | "HSQ" => Tipo::PrateleiraAgudos,
        "NO" => return Ok(None), // filtro sem efeito
        _ => return Err(()),     // passa-alta, passa-baixa, notch…: não dá com picos
    };
    let fc = valor_apos(&tokens, "Fc").ok_or(())?;
    let ganho = valor_apos(&tokens, "Gain").unwrap_or(0.0);
    let q = valor_apos(&tokens, "Q").unwrap_or(std::f64::consts::FRAC_1_SQRT_2);
    Ok(Some(Filtro { tipo, fc, ganho, q }))
}

/// Interpola um GraphicEQ (log da frequência × dB), segurando as pontas.
fn interpolar(pares: &[(f64, f64)], f: f64) -> f64 {
    match pares.iter().position(|&(x, _)| x >= f) {
        Some(0) => pares[0].1,
        None => pares[pares.len() - 1].1,
        Some(i) => {
            let ((x0, y0), (x1, y1)) = (pares[i - 1], pares[i]);
            let t = (f.ln() - x0.ln()) / (x1.ln() - x0.ln()).max(1e-12);
            y0 + (y1 - y0) * t
        }
    }
}

/// Lê um perfil do AutoEQ (texto do arquivo ou colado) e devolve as 10 bandas.
pub fn ler(texto: &str) -> Result<Perfil, String> {
    let fs = grade();
    let mut alvo = vec![0.0; PONTOS];
    let mut ignorados = 0;
    let formato;
    if let Some(dados) = texto.lines().find_map(|l| {
        l.trim()
            .strip_prefix("GraphicEQ:")
            .or_else(|| l.trim().strip_prefix("graphiceq:"))
    }) {
        formato = Formato::Grafico;
        let mut pares: Vec<(f64, f64)> = dados
            .split(';')
            .filter_map(|p| {
                let mut it = p.split_whitespace();
                let f: f64 = it.next()?.parse().ok()?;
                let g: f64 = it.next()?.parse().ok()?;
                (f > 0.0 && g.is_finite()).then_some((f, g))
            })
            .collect();
        pares.sort_by(|a, b| a.0.total_cmp(&b.0));
        if pares.len() < 2 {
            return Err("o GraphicEQ não tem pontos suficientes".into());
        }
        for (a, &f) in alvo.iter_mut().zip(&fs) {
            *a = interpolar(&pares, f);
        }
        // o GraphicEQ vem com o pré-amplificador embutido (tudo deslocado para baixo), que aqui
        // é só volume: a mediana do alvo vira o zero
        let mut ord = alvo.clone();
        ord.sort_by(f64::total_cmp);
        let mediana = ord[PONTOS / 2];
        alvo.iter_mut().for_each(|a| *a -= mediana);
    } else {
        formato = Formato::Parametrico;
        let mut filtros = Vec::new();
        for l in texto.lines().map(str::trim) {
            if !l.to_ascii_lowercase().starts_with("filter") {
                continue;
            }
            match ler_filtro(l) {
                Ok(Some(f)) => filtros.push(f),
                Ok(None) => {}
                Err(()) => ignorados += 1,
            }
        }
        if filtros.is_empty() {
            return Err(if ignorados > 0 {
                "o perfil só tem filtros que um equalizador de bandas não reproduz".into()
            } else {
                "não achei filtros do AutoEQ nem um GraphicEQ no texto".into()
            });
        }
        for f in filtros {
            let k = coeficientes(f);
            for (a, &x) in alvo.iter_mut().zip(&fs) {
                *a += resposta_db(k, x);
            }
        }
    }
    let (ganhos, erro) = ajustar(&fs, &alvo);
    Ok(Perfil {
        ganhos,
        erro_db: erro as f32,
        ignorados,
        formato,
    })
}

fn resposta_bandas(fs: &[f64], g: &[f64; 10]) -> Vec<Vec<f64>> {
    g.iter()
        .zip(BANDAS)
        .map(|(&gi, c)| {
            let k = coeficientes(Filtro {
                tipo: Tipo::Pico,
                fc: c,
                ganho: gi,
                q: std::f64::consts::SQRT_2,
            });
            fs.iter().map(|&f| resposta_db(k, f)).collect()
        })
        .collect()
}

/// Gauss-Newton com um pouco de regularização (bandas vizinhas não brigam entre si).
fn ajustar(fs: &[f64], alvo: &[f64]) -> ([f32; 10], f64) {
    let n = 10;
    let mut g = [0.0f64; 10];
    for _ in 0..8 {
        let base = resposta_bandas(fs, &g);
        let r: Vec<f64> = (0..fs.len())
            .map(|k| alvo[k] - base.iter().map(|b| b[k]).sum::<f64>())
            .collect();
        // jacobiano por diferença finita, banda a banda
        let mut j = vec![vec![0.0; n]; fs.len()];
        for i in 0..10 {
            let mut gp = g;
            gp[i] += 0.1;
            let k = coeficientes(Filtro {
                tipo: Tipo::Pico,
                fc: BANDAS[i],
                ganho: gp[i],
                q: std::f64::consts::SQRT_2,
            });
            for (kk, &f) in fs.iter().enumerate() {
                j[kk][i] = (resposta_db(k, f) - base[i][kk]) / 0.1;
            }
        }
        let mut a = vec![vec![0.0; n]; n];
        let mut b = vec![0.0; n];
        for (l, &rk) in j.iter().zip(&r) {
            for p in 0..n {
                b[p] += l[p] * rk;
                for q in 0..n {
                    a[p][q] += l[p] * l[q];
                }
            }
        }
        for (p, linha) in a.iter_mut().enumerate() {
            linha[p] += 0.5; // regularização
        }
        let Some(passo) = resolver(a, b) else { break };
        for i in 0..10 {
            g[i] = (g[i] + passo[i]).clamp(-f64::from(LIMITE_DB), f64::from(LIMITE_DB));
        }
    }
    let ganhos = g.map(|x| ((x * 10.0).round() / 10.0) as f32);
    let fin = resposta_bandas(fs, &ganhos.map(f64::from));
    let soma: f64 = (0..fs.len())
        .map(|k| {
            let e = alvo[k] - fin.iter().map(|b| b[k]).sum::<f64>();
            e * e
        })
        .sum();
    (ganhos, (soma / fs.len() as f64).sqrt())
}

/// Eliminação de Gauss com pivô parcial.
fn resolver(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for c in 0..n {
        let p = (c..n).max_by(|&x, &y| a[x][c].abs().total_cmp(&a[y][c].abs()))?;
        if a[p][c].abs() < 1e-12 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for l in c + 1..n {
            let f = a[l][c] / a[c][c];
            for k in c..n {
                a[l][k] -= f * a[c][k];
            }
            b[l] -= f * b[c];
        }
    }
    let mut x = vec![0.0; n];
    for c in (0..n).rev() {
        let s: f64 = (c + 1..n).map(|k| a[c][k] * x[k]).sum();
        x[c] = (b[c] - s) / a[c][c];
    }
    Some(x)
}

/// Nome do fone a partir do arquivo do AutoEQ ("Sennheiser HD 600 ParametricEQ.txt" → "Sennheiser HD 600").
pub fn nome_do_arquivo(arquivo: &str) -> String {
    let base = std::path::Path::new(arquivo)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("perfil");
    let mut nome = base.to_owned();
    for fim in [
        "ParametricEQ",
        "FixedBandEQ",
        "GraphicEQ",
        "ParametricEq",
        "Parametric",
        "Graphic",
    ] {
        if let Some(s) = nome.strip_suffix(fim) {
            nome = s.trim_end_matches([' ', '_', '-', '.']).to_owned();
            break;
        }
    }
    if nome.trim().is_empty() { base.to_owned() } else { nome }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fixed_band_com_as_mesmas_bandas_volta_quase_igual() {
        let ganhos = [4.0, 3.0, 1.5, 0.0, -1.0, -2.0, 0.5, 2.0, 3.0, -1.5];
        let mut txt = String::from("Preamp: -4.2 dB\n");
        for (i, (g, f)) in ganhos.iter().zip(BANDAS).enumerate() {
            txt.push_str(&format!("Filter {}: ON PK Fc {f} Hz Gain {g:.1} dB Q 1.41\n", i + 1));
        }
        let p = ler(&txt).unwrap();
        assert_eq!(p.formato, Formato::Parametrico);
        for (a, b) in p.ganhos.iter().zip(ganhos) {
            assert!((a - b).abs() < 0.3, "{:?}", p.ganhos);
        }
        assert!(p.erro_db < 0.2, "{}", p.erro_db);
    }

    #[test]
    fn parametrico_com_prateleiras_segue_a_forma() {
        let txt = "Preamp: -6.4 dB\n\
            Filter 1: ON LSC Fc 105 Hz Gain 6.0 dB Q 0.70\n\
            Filter 2: ON PK Fc 2236 Hz Gain -3.0 dB Q 1.39\n\
            Filter 3: ON HSC Fc 10000 Hz Gain -2.4 dB Q 0.70\n\
            Filter 4: OFF PK Fc 500 Hz Gain 9 dB Q 1\n\
            Filter 5: ON HP Fc 20 Hz\n";
        let p = ler(txt).unwrap();
        assert_eq!(p.ignorados, 1);
        assert!(p.ganhos[0] > 4.0 && p.ganhos[1] > 3.0, "graves: {:?}", p.ganhos);
        assert!(p.ganhos[6] < -1.0, "2 kHz: {:?}", p.ganhos);
        assert!(p.ganhos[4].abs() < 1.5, "o filtro desligado não conta: {:?}", p.ganhos);
        assert!(p.erro_db < 1.0, "{}", p.erro_db);
    }

    #[test]
    fn graphic_eq_descarta_o_preamp_embutido() {
        // alvo plano 6 dB abaixo, com reforço de graves: o deslocamento é só volume
        let txt = "GraphicEQ: 20 0.0; 60 0.0; 120 -3.0; 250 -6.0; 1000 -6.0; 20000 -6.0";
        let p = ler(txt).unwrap();
        assert_eq!(p.formato, Formato::Grafico);
        assert!(p.ganhos[0] > 3.0, "{:?}", p.ganhos);
        assert!(p.ganhos[5].abs() < 1.0, "o meio fica perto de zero: {:?}", p.ganhos);
    }

    #[test]
    fn texto_sem_perfil_explica() {
        assert!(ler("olá").unwrap_err().contains("não achei"));
        assert!(ler("Filter 1: ON LP Fc 100 Hz").unwrap_err().contains("não reproduz"));
    }

    #[test]
    fn nome_vem_do_arquivo() {
        assert_eq!(
            nome_do_arquivo("C:/x/Sennheiser HD 600 ParametricEQ.txt"),
            "Sennheiser HD 600"
        );
        assert_eq!(nome_do_arquivo("meu.txt"), "meu");
    }
}
