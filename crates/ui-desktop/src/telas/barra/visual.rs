//! Efeitos da barra de reprodução (R2.7c): a onda da linha do tempo e o visualizador do som
//! (Dopamine: `showWaveProgress`, `showAudioVisualizer`, `audioVisualizerStyle`).

use std::f32::consts::TAU;
use std::time::Duration;

use gpui_kit::{Bounds, PathBuilder, Pixels, Point, fill, linear_color_stop, linear_gradient};

use crate::render::*;

/// Estilos do visualizador, na ordem em que o clique alterna.
pub const ESTILOS_VIS: [(&str, &str); 3] = [
    ("chamas", tr_chave!("Chamas")),
    ("linhas", tr_chave!("Linhas")),
    ("barras", tr_chave!("Barras")),
];

/// Comprimento de uma ondulação da linha do tempo, em px.
const ONDA_PASSO: f32 = 22.0;
/// Quantas ondulações passam por segundo (a onda anda para a direita, como a música).
const ONDA_HZ: f32 = 0.9;

pub fn rotulo_estilo(estilo: &str) -> &'static str {
    ESTILOS_VIS
        .iter()
        .find(|(k, _)| *k == estilo)
        .map_or(tr!("Chamas"), |(_, r)| i18n::tr(r))
}

impl Casca {
    /// R8.9: diz à ilha do visualizador onde e como aparecer; se algo mudou, acorda a ilha (ela pede os
    /// próprios quadros enquanto houver som, sem redesenhar a casca).
    fn publicar_vis(&mut self, novo: crate::ilhas::EstadoVis, cx: &mut Context<Self>) {
        let mudou = {
            let mut e = self.barra.vis_estado.borrow_mut();
            // a caixa vem do desenho; quem a grava é o canvas abaixo
            let caixa = e.caixa;
            // as ilhas pintam por cima da janela inteira: com a capa cheia ou um diálogo na frente, somem
            let coberta = self.ilhas_cobertas();
            let novo = crate::ilhas::EstadoVis {
                caixa: if novo.aberto < 0.01 || coberta { None } else { caixa },
                ..novo
            };
            let m = *e != novo;
            *e = novo;
            m
        };
        if mudou && let Some(vis) = self.barra.vis.clone() {
            cx.defer(move |cx| {
                let _ = vis.update(cx, |_, cx| cx.notify());
            });
        }
    }

    /// O visualizador pequeno ao lado do título: um clique troca o estilo. A caixa é da casca; as barras
    /// são pintadas por cima pela ilha (`ilhas::Visualizador`).
    pub(crate) fn visualizador(&mut self, ds: &mut Desenho) -> Option<AnyElement> {
        let v = ds.v;
        let cfg = self.motor.config();
        let tocando = self.inst.estado == core_audio::player::Estado::Tocando;
        // na pausa ele se recolhe (e devolve o espaço ao título); ao tocar, abre de novo
        let ligado = cfg.interface.visualizador && self.atual.is_some();
        let mostrar = ligado && tocando;
        self.alvo("vis_w", "gentle", if mostrar { 1.0 } else { 0.0 });
        let aberto = self.v("vis_w", 0.0).clamp(0.0, 1.0);
        let estilo = cfg.interface.visualizador_estilo.clone();
        self.publicar_vis(
            crate::ilhas::EstadoVis {
                caixa: None,
                aberto,
                ligado,
                tocando,
                estilo: estilo.clone(),
                acento: v.acento,
                fundo: v.p.surface,
                fps: cfg.interface.visualizador_fps,
            },
            ds.cx,
        );
        if aberto < 0.01 {
            return None;
        }
        let hv = self.v("h_vis", 0.0);
        let dica: SharedString = trf!("Visualizador · {a0} (clique troca)", a0 = rotulo_estilo(&estilo)).into();
        let compartilhado = self.barra.vis_estado.clone();
        let vis = self.barra.vis.clone();
        let coberta = self.ilhas_cobertas();
        Some(
            div()
                .id("visualizador")
                .w(px(84.0))
                .h(px(34.0))
                .flex_none()
                .opacity(suave(0.0, 0.5, aberto))
                .overflow_hidden()
                .rounded(px(t().raio.small))
                .bg(hsla(com_alfa(v.p.text, 0.04 * hv)))
                .cursor_pointer()
                .child(
                    // onde a caixa ficou: a ilha pinta ali
                    canvas(
                        move |b, _, cx| {
                            let mut e = compartilhado.borrow_mut();
                            // coberta (capa cheia, diálogo): a ilha não pinta por cima
                            let nova = (!coberta).then_some(b);
                            if e.caixa != nova {
                                e.caixa = nova;
                                if let Some(vis) = vis.clone() {
                                    cx.defer(move |cx| {
                                        let _ = vis.update(cx, |_, cx| cx.notify());
                                    });
                                }
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .botao_a11y(dica.clone())
                .tooltip(move |w, cx| Tooltip::new(dica.clone()).build(w, cx))
                .on_hover(ds.cx.listener(|me, e: &bool, _, cx| {
                    me.alvo("h_vis", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(ds.cx.listener(|me, _, _, cx| {
                    let atual = me.motor.config().interface.visualizador_estilo.clone();
                    let i = ESTILOS_VIS.iter().position(|(k, _)| *k == atual).unwrap_or(0);
                    let novo = ESTILOS_VIS[(i + 1) % ESTILOS_VIS.len()].0.to_string();
                    let _ = me.motor.mudar_config(|c| c.interface.visualizador_estilo = novo);
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    /// Pede o próximo quadro da barra quando a onda está mexendo (o visualizador anda sozinho, R8.9).
    pub(crate) fn tique_da_barra(&mut self, tocando: bool, cx: &mut Context<Self>) {
        let cfg = self.motor.config();
        if cfg.interface.barra_onda && tocando && !self.aparencia.reduzido {
            self.agendar_tique(Duration::from_millis(33), cx);
        }
    }
}

fn x0(b: &Bounds<Pixels>) -> f32 {
    f32::from(b.origin.x)
}
fn y0(b: &Bounds<Pixels>) -> f32 {
    f32::from(b.origin.y)
}
fn pt(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

/// A parte tocada da linha do tempo como uma senoide; `amp` 0 a deixa reta (pausa, arrasto).
#[allow(clippy::too_many_arguments)]
pub fn pintar_onda(b: Bounds<Pixels>, frac: f32, grossura: f32, amp: f32, fase: f32, cor: Hsla, w: &mut Window) {
    let largura = f32::from(b.size.width) * frac;
    if largura < 0.5 {
        return;
    }
    let meio = y0(&b) + f32::from(b.size.height) / 2.0;
    let raio = grossura / 2.0;
    // pontas redondas: um círculo em cada extremo
    for x in [x0(&b), x0(&b) + largura] {
        let y = meio + amp * ((x - x0(&b)) / ONDA_PASSO * TAU - fase).sin();
        w.paint_quad(
            fill(
                Bounds::new(pt(x - raio, y - raio), gpui_kit::size(px(grossura), px(grossura))),
                cor,
            )
            .corner_radii(px(raio)),
        );
    }
    let mut p = PathBuilder::stroke(px(grossura));
    let passo = 2.0;
    let n = (largura / passo).ceil() as usize;
    for i in 0..=n {
        let dx = (i as f32 * passo).min(largura);
        // a onda nasce aos poucos nos primeiros px para não começar num degrau
        let entrada = (dx / 10.0).min(1.0);
        let y = meio + amp * entrada * (dx / ONDA_PASSO * TAU - fase).sin();
        if i == 0 {
            p.move_to(pt(x0(&b) + dx, y));
        } else {
            p.line_to(pt(x0(&b) + dx, y));
        }
    }
    if let Ok(path) = p.build() {
        w.paint_path(path, cor);
    }
}

/// A forma de onda de verdade (R7.3): barras finas e redondas, espelhadas no meio; a parte tocada no
/// acento, o resto apagado. `cresce` (0 a 1) faz as barras nascerem do meio quando a análise chega, e
/// `hover` (fração ou negativo) clareia até onde o clique levaria.
#[allow(clippy::too_many_arguments)]
pub fn pintar_picos(
    b: Bounds<Pixels>,
    picos: &[f32],
    frac: f32,
    cresce: f32,
    hover: f32,
    feito: Hsla,
    resto: Hsla,
    w: &mut Window,
) {
    let (lx, larg, alt) = (x0(&b), f32::from(b.size.width), f32::from(b.size.height));
    if picos.is_empty() || larg < 4.0 {
        return;
    }
    let meio = y0(&b) + alt / 2.0;
    let n = picos.len() as f32;
    let passo = larg / n;
    let bw = (passo * 0.5).clamp(1.5, 2.0);
    let corte = lx + larg * frac;
    let ate_hover = if hover >= 0.0 { lx + larg * hover } else { f32::MIN };
    for (i, &p) in picos.iter().enumerate() {
        let x = lx + i as f32 * passo + (passo - bw) / 2.0;
        let h = (p * alt * 0.9 * cresce).max(bw);
        let cor = if x + bw / 2.0 <= corte {
            feito
        } else if x <= ate_hover {
            Hsla {
                a: (resto.a * 2.2).min(1.0),
                ..resto
            }
        } else {
            resto
        };
        w.paint_quad(
            fill(Bounds::new(pt(x, meio - h / 2.0), gpui_kit::size(px(bw), px(h))), cor).corner_radii(px(bw / 2.0)),
        );
    }
}

/// Fase atual da onda (segundos desde o início × velocidade).
pub fn fase_onda() -> f32 {
    (segundos_desde_inicio() * ONDA_HZ * TAU) % TAU
}

/// `opac`: a caixa aparecendo ou sumindo (0 a 1).
pub(crate) fn pintar_visualizador(
    b: Bounds<Pixels>,
    bandas: &[f32],
    estilo: &str,
    acento: Cor,
    fundo: Cor,
    opac: f32,
    w: &mut Window,
) {
    let (lx, ly) = (x0(&b), y0(&b));
    let (larg, alt) = (f32::from(b.size.width), f32::from(b.size.height));
    let pe = 3.0; // respiro em cima e embaixo
    let util = alt - pe * 2.0;
    let base = ly + alt - pe;
    match estilo {
        "barras" => {
            let n = bandas.len().min(14);
            let vao = 2.0;
            let bw = (larg - vao * (n as f32 - 1.0)) / n as f32;
            for i in 0..n {
                // junta as bandas de duas em duas (14 barras largas leem melhor que 28 finas)
                let a = bandas.get(i * 2).copied().unwrap_or(0.0);
                let c = bandas.get(i * 2 + 1).copied().unwrap_or(0.0);
                let h = (a.max(c) * util).max(2.0);
                let x = lx + i as f32 * (bw + vao);
                let cor = hsla(com_alfa(acento, (0.45 + 0.55 * a.max(c)) * opac));
                w.paint_quad(
                    fill(Bounds::new(pt(x, base - h), gpui_kit::size(px(bw), px(h))), cor).corner_radii(px(1.5)),
                );
            }
        }
        "linhas" => {
            // contorno suave pelos topos, espelhado do centro (graves no meio)
            let n = bandas.len();
            let centro = lx + larg / 2.0;
            let dx = larg / 2.0 / (n as f32 - 1.0).max(1.0);
            let topo = |i: usize| base - bandas[i] * util;
            for lado in [-1.0f32, 1.0] {
                let mut p = PathBuilder::stroke(px(1.6));
                p.move_to(pt(centro, topo(0)));
                for i in 1..n {
                    let (xa, ya) = (centro + lado * dx * (i - 1) as f32, topo(i - 1));
                    let (xb, yb) = (centro + lado * dx * i as f32, topo(i));
                    p.curve_to(pt((xa + xb) / 2.0, (ya + yb) / 2.0), pt(xa, ya));
                    if i == n - 1 {
                        p.line_to(pt(xb, yb));
                    }
                }
                if let Ok(path) = p.build() {
                    w.paint_path(path, hsla(com_alfa(acento, 0.95 * opac)));
                }
            }
            // linha de base fininha, para o desenho não flutuar no silêncio
            w.paint_quad(fill(
                Bounds::new(pt(lx, base - 0.5), gpui_kit::size(px(larg), px(1.0))),
                hsla(com_alfa(acento, 0.25 * opac)),
            ));
        }
        _ => {
            // chamas: barras espelhadas do centro com degradê do fundo para o acento, sobrepostas
            let n = bandas.len();
            let bw = larg / (n as f32 * 2.0);
            let centro = lx + larg / 2.0;
            let topo_cor = hsla(com_alfa(cor::misturar(fundo, acento, 0.15), 0.15 * opac));
            for (i, &b) in bandas.iter().enumerate() {
                let h = b * util;
                if h < 0.5 {
                    continue;
                }
                let grad = linear_gradient(
                    180.0,
                    linear_color_stop(topo_cor, 0.0),
                    linear_color_stop(hsla(com_alfa(acento, 0.85 * opac)), 0.8),
                );
                for x in [centro - bw / 2.0 - i as f32 * bw, centro - bw / 2.0 + i as f32 * bw] {
                    if i == 0 && x < centro - bw {
                        continue;
                    }
                    let alarga = bw * 0.6;
                    w.paint_quad(fill(
                        Bounds::new(pt(x - alarga, base - h), gpui_kit::size(px(bw + alarga * 2.0), px(h))),
                        grad,
                    ));
                }
            }
        }
    }
}
