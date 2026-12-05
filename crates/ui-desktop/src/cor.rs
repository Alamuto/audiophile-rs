//! Cor: sRGB, OKLab/OKLCH, contraste WCAG e o acento que nasce da capa (design system, seção 2).

use gpui_kit::{Hsla, Rgba};

/// sRGB de 0 a 1, com alfa.
pub type Cor = [f32; 4];

pub fn hex(s: &str) -> Option<Cor> {
    let s = s.strip_prefix('#')?;
    let v = u32::from_str_radix(s, 16).ok()?;
    let (rgb, a) = match s.len() {
        6 => (v, 255),
        8 => (v >> 8, v & 0xff),
        _ => return None,
    };
    Some([
        ((rgb >> 16) & 0xff) as f32 / 255.0,
        ((rgb >> 8) & 0xff) as f32 / 255.0,
        (rgb & 0xff) as f32 / 255.0,
        a as f32 / 255.0,
    ])
}

pub fn hsla(c: Cor) -> Hsla {
    Rgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
    .into()
}

pub fn com_alfa(c: Cor, a: f32) -> Cor {
    [c[0], c[1], c[2], c[3] * a]
}

fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn gama(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// sRGB → OKLab (L, a, b).
pub fn oklab(c: Cor) -> [f32; 3] {
    let (r, g, b) = (linear(c[0]), linear(c[1]), linear(c[2]));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// OKLab → sRGB (cortado ao gamut).
pub fn de_oklab(lab: [f32; 3], alfa: f32) -> Cor {
    let l = lab[0] + 0.396_337_78 * lab[1] + 0.215_803_76 * lab[2];
    let m = lab[0] - 0.105_561_346 * lab[1] - 0.063_854_17 * lab[2];
    let s = lab[0] - 0.089_484_18 * lab[1] - 1.291_485_5 * lab[2];
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
    let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;
    [
        gama(r.clamp(0.0, 1.0)),
        gama(g.clamp(0.0, 1.0)),
        gama(b.clamp(0.0, 1.0)),
        alfa,
    ]
}

/// Mistura perceptual (em OKLab), com o alfa linear.
pub fn misturar(a: Cor, b: Cor, t: f32) -> Cor {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let (la, lb) = (oklab(a), oklab(b));
    de_oklab(
        [
            la[0] + (lb[0] - la[0]) * t,
            la[1] + (lb[1] - la[1]) * t,
            la[2] + (lb[2] - la[2]) * t,
        ],
        a[3] + (b[3] - a[3]) * t,
    )
}

/// Luminância relativa (WCAG 2.2).
pub fn luminancia(c: Cor) -> f32 {
    0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2])
}

pub fn contraste(a: Cor, b: Cor) -> f32 {
    let (x, y) = (luminancia(a), luminancia(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Ajusta só a luminosidade (OKLCH) até a cor ter `minimo` de contraste com `fundo`. Clareia sobre
/// fundo escuro e escurece sobre fundo claro; matiz e croma ficam.
pub fn legivel(c: Cor, fundo: Cor, minimo: f32) -> Cor {
    if contraste(c, fundo) >= minimo {
        return c;
    }
    let mut lab = oklab(c);
    let subir = luminancia(fundo) < 0.18;
    for _ in 0..100 {
        lab[0] = (lab[0] + if subir { 0.01 } else { -0.01 }).clamp(0.0, 1.0);
        let x = de_oklab(lab, c[3]);
        if contraste(x, fundo) >= minimo || lab[0] <= 0.0 || lab[0] >= 1.0 {
            return x;
        }
    }
    de_oklab(lab, c[3])
}

/// Texto sobre o acento: branco ou quase preto, o que tiver mais contraste.
pub fn sobre(acento: Cor) -> Cor {
    let branco = [1.0, 1.0, 1.0, 1.0];
    let preto = [0.06, 0.06, 0.08, 1.0];
    if contraste(branco, acento) >= contraste(preto, acento) {
        branco
    } else {
        preto
    }
}

/// Ícone ou peça gráfica sobre o acento (não texto): o WCAG pede 3:1 (1.4.11), então o branco, mais
/// leve, vale sempre que alcança isso.
pub fn sobre_ui(acento: Cor) -> Cor {
    let branco = [1.0, 1.0, 1.0, 1.0];
    if contraste(branco, acento) >= 3.0 {
        branco
    } else {
        sobre(acento)
    }
}

/// O acento de uma capa: pixels RGB de uma imagem pequena (64×64) agrupados em 5 cores (k-means em
/// OKLab); vence o grupo com maior população × croma. `None` se a capa é cinzenta.
pub fn acento_da_capa(rgb: &[u8], croma_min: f32) -> Option<Cor> {
    let pontos: Vec<[f32; 3]> = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            oklab([
                f32::from(p[0]) / 255.0,
                f32::from(p[1]) / 255.0,
                f32::from(p[2]) / 255.0,
                1.0,
            ])
        })
        .collect();
    if pontos.is_empty() {
        return None;
    }
    const K: usize = 5;
    // sementes espalhadas pela imagem (determinístico)
    let mut centros: Vec<[f32; 3]> = (0..K).map(|i| pontos[i * pontos.len() / K]).collect();
    let mut grupo = vec![0usize; pontos.len()];
    for _ in 0..12 {
        for (g, p) in grupo.iter_mut().zip(&pontos) {
            *g = (0..K)
                .min_by(|&a, &b| dist(p, &centros[a]).total_cmp(&dist(p, &centros[b])))
                .unwrap_or(0);
        }
        let mut soma = [[0.0f32; 3]; K];
        let mut n = [0usize; K];
        for (g, p) in grupo.iter().zip(&pontos) {
            for i in 0..3 {
                soma[*g][i] += p[i];
            }
            n[*g] += 1;
        }
        for k in 0..K {
            if n[k] > 0 {
                centros[k] = [
                    soma[k][0] / n[k] as f32,
                    soma[k][1] / n[k] as f32,
                    soma[k][2] / n[k] as f32,
                ];
            }
        }
    }
    let mut n = [0usize; K];
    grupo.iter().for_each(|g| n[*g] += 1);
    let (melhor, nota) = (0..K)
        .map(|k| {
            let c = centros[k];
            let cr = (c[1] * c[1] + c[2] * c[2]).sqrt();
            (k, if cr >= croma_min { n[k] as f32 * cr } else { 0.0 })
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    (nota > 0.0).then(|| de_oklab(centros[melhor], 1.0))
}

fn dist(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn hex_e_ida_e_volta_pelo_oklab() {
        let c = hex("#7C6CF2").unwrap();
        let v = de_oklab(oklab(c), 1.0);
        for i in 0..3 {
            assert!((c[i] - v[i]).abs() < 0.002, "{c:?} {v:?}");
        }
        assert_eq!(hex("#000000B3").unwrap()[3], 0xB3 as f32 / 255.0);
        assert!(hex("xyz").is_none());
    }

    #[test]
    fn contraste_wcag_conhecido() {
        let preto = [0.0, 0.0, 0.0, 1.0];
        let branco = [1.0, 1.0, 1.0, 1.0];
        assert!((contraste(preto, branco) - 21.0).abs() < 0.01);
        let fundo = hex("#16181D").unwrap();
        let escuro = hex("#2A2060").unwrap();
        let ok = legivel(escuro, fundo, 4.5);
        assert!(contraste(ok, fundo) >= 4.5);
        let claro = hex("#FFFFFF").unwrap();
        let amarelo = hex("#FFE066").unwrap();
        assert!(contraste(legivel(amarelo, claro, 4.5), claro) >= 4.5);
    }

    #[test]
    fn acento_da_capa_acha_a_cor_e_ignora_cinza() {
        // 70% cinza escuro, 30% laranja: o laranja vence pela croma
        let mut px = Vec::new();
        for i in 0..64 * 64 {
            if i % 10 < 3 {
                px.extend([230, 120, 30]);
            } else {
                px.extend([40, 40, 42]);
            }
        }
        let a = acento_da_capa(&px, 0.06).unwrap();
        assert!(a[0] > 0.8 && a[2] < 0.3, "{a:?}");
        let cinza: Vec<u8> = (0..64 * 64).flat_map(|i| [(i % 200) as u8; 3]).collect();
        assert!(acento_da_capa(&cinza, 0.06).is_none());
    }
}
