//! As conferências de acesso de cada quadro: toda área que rola tem barra (e a barra não tapa texto), todo controle tem
//! nome e se alcança pelo teclado, no modo toque nenhum alvo é menor que o mínimo, e o texto tem contraste AA com o
//! fundo pintado embaixo dele. O que passa de propósito se declara na tela, com o motivo (`sem_barra`, `alvo_livre`).

use gpui_kit::bancada::{No, Quadro, Texto};
use gpui_kit::{Bounds, Hsla, Pixels, Rgba};

use super::{Problema, area, nome_estavel, vazia};
use crate::cor::{Cor, contraste};

fn problema(tipo: &str, onde: String, texto: String, onde_na_tela: &Bounds<Pixels>) -> Problema {
    Problema {
        tipo: tipo.into(),
        onde,
        texto,
        area: area(onde_na_tela),
    }
}

/// Aparece inteiro (nem cortado por uma rolagem, nem escondido, nem no meio de uma animação).
fn inteiro(n: &No) -> bool {
    let (a, v) = (n.limites.size, n.visivel.size);
    !vazia(&n.visivel)
        && f32::from(a.width - v.width).abs() < 0.6
        && f32::from(a.height - v.height).abs() < 0.6
        && n.opacidade > 0.95
}

/// Rolagem com conteúdo sobrando e sem barra; barra por cima de texto.
pub fn barras(q: &Quadro) -> Vec<Problema> {
    let mut v = Vec::new();
    for n in q.nos.iter().filter(|n| n.rolagem && n.sem_barra.is_none()) {
        // uma fresta à vista não tem onde pôr a barra
        let cabe = f32::from(n.visivel.size.height) > 40.0 && f32::from(n.visivel.size.width) > 40.0;
        if !cabe || n.opacidade < 0.95 {
            continue;
        }
        let nome = nome_estavel(&n.id);
        if n.sobra.1 && n.barra_v.is_none() || n.sobra.0 && n.barra_h.is_none() {
            v.push(problema("sem_barra", nome.clone(), String::new(), &n.visivel));
        }
        for b in [n.barra_v, n.barra_h].into_iter().flatten() {
            let tapado = q.textos.iter().find(|t| {
                let x = t.visivel.intersect(&b);
                // o texto da própria área (o de um diálogo por cima dela não conta)
                f32::from(x.size.width) > 1.0
                    && f32::from(x.size.height) > 1.0
                    && t.opacidade > 0.95
                    && dono(q, t).is_some_and(|d| d.id.starts_with(&n.id))
            });
            if let Some(t) = tapado {
                v.push(problema("barra_cobre", nome.clone(), t.texto.clone(), &t.visivel));
            }
        }
    }
    v
}

/// O elemento com id mais de cima que contém o texto (o de um diálogo, não o da tela atrás dele).
fn dono<'a>(q: &'a Quadro, t: &Texto) -> Option<&'a No> {
    let c = t.visivel.center();
    q.nos
        .iter()
        .filter(|n| n.ordem < t.ordem && !n.id.is_empty() && !vazia(&n.visivel) && n.visivel.contains(&c))
        .max_by_key(|n| n.ordem)
}

/// Controles que o leitor de tela diria só "botão", e os que o Tab não alcança.
pub fn nomes(q: &Quadro) -> Vec<Problema> {
    let mut v = Vec::new();
    for n in q.nos.iter().filter(|n| n.controle && inteiro(n)) {
        let texto = || {
            q.textos
                .iter()
                .find(|t| t.ordem > n.ordem && !vazia(&t.visivel) && n.visivel.contains(&t.visivel.center()))
        };
        let nome = nome_estavel(&n.id);
        if n.rotulo.as_ref().is_none_or(|r| r.trim().is_empty()) && texto().is_none() {
            v.push(problema("sem_nome", nome.clone(), String::new(), &n.limites));
        }
        if n.clique && !n.focavel {
            v.push(problema("sem_teclado", nome, String::new(), &n.limites));
        }
    }
    v
}

/// No modo toque, os controles menores que `minimo`.
pub fn alvos(q: &Quadro, minimo: f32) -> Vec<Problema> {
    q.nos
        .iter()
        .filter(|n| (n.controle || n.arrasta_com_o_dedo) && n.alvo_livre.is_none() && inteiro(n))
        .filter(|n| {
            let (l, a) = (f32::from(n.limites.size.width), f32::from(n.limites.size.height));
            // quem se arrasta num eixo só precisa da medida do outro; a alça da lateral é uma faixa em pé
            if n.arrasta_com_o_dedo && !n.controle {
                l.max(a) < minimo - 0.6
            } else {
                l.min(a) < minimo - 0.6
            }
        })
        .map(|n| problema("alvo_pequeno", nome_estavel(&n.id), String::new(), &n.limites))
        .collect()
}

fn cor(h: Hsla) -> Cor {
    let c = Rgba::from(h);
    [c.r, c.g, c.b, c.a]
}

/// `cima` pintada sobre `baixo` (opaca).
fn compor(cima: Cor, baixo: Cor) -> Cor {
    let a = cima[3];
    let m = |i: usize| cima[i] * a + baixo[i] * (1.0 - a);
    [m(0), m(1), m(2), 1.0]
}

/// A cor do fundo embaixo do centro do texto; `None` se há uma imagem ou degradê ali.
fn fundo(q: &Quadro, t: &Texto) -> Option<Cor> {
    let c = t.visivel.center();
    let mut camadas = Vec::new();
    for f in q
        .fundos
        .iter()
        .rev()
        .filter(|f| f.ordem <= t.ordem && f.visivel.contains(&c))
    {
        let x = cor(f.cor?);
        camadas.push(x);
        if x[3] > 0.995 {
            let mut r = x;
            for y in camadas.iter().rev().skip(1) {
                r = compor(*y, r);
            }
            return Some(r);
        }
    }
    None
}

/// Texto com menos contraste que o AA (4,5; 3 nas letras grandes). O que está apagado de propósito (desligado) ou no
/// meio de uma animação fica de fora, como na regra.
pub fn contrastes(q: &Quadro) -> Vec<Problema> {
    let mut v = Vec::new();
    for t in q.textos.iter().filter(|t| !vazia(&t.visivel) && t.opacidade > 0.95) {
        let Some(f) = fundo(q, t) else { continue };
        let minimo = if t.fonte >= 24.0 { 3.0 } else { 4.5 };
        let pior = t
            .cores
            .iter()
            .map(|c| contraste(compor(cor(*c), f), f))
            .fold(f32::INFINITY, f32::min);
        if pior < minimo - 0.05 {
            let onde = dono(q, t).map(|d| nome_estavel(&d.id)).unwrap_or_default();
            v.push(problema(
                "pouco_contraste",
                onde,
                format!("{pior:.1} {}", t.texto),
                &t.visivel,
            ));
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use gpui_kit::bancada::Fundo;
    use gpui_kit::{hsla, point, px, size};

    fn b(x: f32, y: f32, l: f32, a: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(l), px(a)))
    }

    fn no(limites: Bounds<Pixels>) -> No {
        No {
            id: "casca.x".into(),
            limites,
            visivel: limites,
            opacidade: 1.0,
            ..Default::default()
        }
    }

    fn tipos(v: Vec<Problema>) -> Vec<String> {
        v.into_iter().map(|p| p.tipo).collect()
    }

    #[test]
    fn rolagem_com_sobra_precisa_de_barra() {
        let mut n = no(b(0., 0., 300., 300.));
        n.rolagem = true;
        let quadro = |n: &No| Quadro {
            nos: vec![n.clone()],
            ..Default::default()
        };
        assert!(barras(&quadro(&n)).is_empty(), "nada sobrando");
        n.sobra = (false, true);
        assert_eq!(tipos(barras(&quadro(&n))), ["sem_barra"]);
        n.barra_v = Some(b(286., 0., 14., 300.));
        assert!(barras(&quadro(&n)).is_empty());
        let mut q = quadro(&n);
        q.textos.push(Texto {
            texto: "embaixo".into(),
            limites: b(200., 10., 95., 16.),
            visivel: b(200., 10., 95., 16.),
            opacidade: 1.0,
            ordem: 1,
            ..Default::default()
        });
        assert_eq!(tipos(barras(&q)), ["barra_cobre"]);
        n.barra_v = None;
        n.sem_barra = Some("motivo");
        assert!(barras(&quadro(&n)).is_empty(), "declarada");
    }

    #[test]
    fn botao_sem_nome_e_alvo_pequeno() {
        let mut n = no(b(0., 0., 30., 30.));
        (n.controle, n.clique, n.focavel) = (true, true, true);
        let quadro = |n: &No| Quadro {
            nos: vec![n.clone()],
            ..Default::default()
        };
        assert_eq!(tipos(nomes(&quadro(&n))), ["sem_nome"]);
        assert_eq!(tipos(alvos(&quadro(&n), 44.0)), ["alvo_pequeno"]);
        n.rotulo = Some("Fechar".into());
        n.limites = b(0., 0., 44., 44.);
        n.visivel = n.limites;
        assert!(nomes(&quadro(&n)).is_empty() && alvos(&quadro(&n), 44.0).is_empty());
        n.focavel = false;
        assert_eq!(tipos(nomes(&quadro(&n))), ["sem_teclado"]);
    }

    #[test]
    fn contraste_conta_as_camadas_do_fundo() {
        let preto = hsla(0., 0., 0., 1.);
        let q = |texto: Hsla, camada: Option<Hsla>| Quadro {
            fundos: vec![
                Fundo {
                    visivel: b(0., 0., 100., 100.),
                    cor: Some(preto),
                    ordem: 0,
                },
                Fundo {
                    visivel: b(0., 0., 100., 100.),
                    cor: camada,
                    ordem: 0,
                },
            ],
            textos: vec![Texto {
                texto: "a".into(),
                limites: b(10., 10., 20., 16.),
                visivel: b(10., 10., 20., 16.),
                fonte: 13.0,
                cores: vec![texto],
                opacidade: 1.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        let branco = hsla(0., 0., 1., 1.);
        assert!(contrastes(&q(branco, Some(hsla(0., 0., 1., 0.1)))).is_empty());
        assert_eq!(
            tipos(contrastes(&q(branco, Some(hsla(0., 0., 1., 0.9))))),
            ["pouco_contraste"]
        );
        assert_eq!(
            tipos(contrastes(&q(hsla(0., 0., 0.3, 1.), Some(preto)))),
            ["pouco_contraste"]
        );
        assert!(
            contrastes(&q(hsla(0., 0., 0.3, 1.), None)).is_empty(),
            "sobre imagem não dá para saber"
        );
    }
}
