//! Miniplayer (R2.4): uma janela pequena, sem moldura, sempre por cima das outras, que se arrasta
//! pela capa. Abrir minimiza a janela principal; o botão de expandir fecha o mini e a traz de volta.
//!
//! O mini não tem estado próprio: desenha a partir da `Casca` (que ele observa) e manda as ações para
//! ela, então a fila, o volume e a faixa são sempre os mesmos nas duas janelas.

use gpui_kit::{
    AppContext, Bounds, Context, Entity, IntoElement, Render, Subscription, Window, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, point, px, size,
};

use crate::app::Casca;

pub const LARGURA: f32 = 380.0;
pub const ALTURA: f32 = 112.0;
/// Lado da janela no formato capa.
pub const LADO_CAPA: f32 = 288.0;

/// Tamanho da janela do mini (lógico) para o formato.
pub fn tamanho(capa: bool) -> (f32, f32) {
    if capa {
        (LADO_CAPA, LADO_CAPA)
    } else {
        (LARGURA, ALTURA)
    }
}

pub struct Mini {
    casca: Entity<Casca>,
    _observa: Subscription,
}

impl Render for Mini {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.casca.update(cx, |me, cx| me.mini_vista(window, cx))
    }
}

/// Abre o mini (e minimiza a principal) ou fecha (e devolve a principal).
pub fn alternar(me: &mut Casca, window: &mut Window, cx: &mut Context<Casca>) {
    if let Some(h) = me.mini.take() {
        let principal = me.principal;
        // fora do evento atual: o clique pode ter vindo da própria janela do mini
        cx.defer(move |cx| {
            let _ = h.update(cx, |_, w, _| w.remove_window());
            if let Some(p) = principal {
                let _ = p.update(cx, |_, w, _| w.activate_window());
            }
        });
        cx.notify();
        return;
    }
    me.principal = Some(window.window_handle());
    me.mini_topo = None;
    me.mini_formato = None;
    let (larg, alt) = tamanho(me.motor.config().tocando.mini_estilo == "capa");
    let canto = cx
        .primary_display()
        .map(|d| {
            let b = d.visible_bounds();
            point(
                b.origin.x + b.size.width - px(24.0),
                b.origin.y + b.size.height - px(24.0),
            )
        })
        .unwrap_or(point(px(80.0 + larg), px(80.0 + alt)));
    abrir(me, canto, true, cx);
}

/// O formato mudou: a janela é refeita no tamanho novo, com o canto de baixo à direita no mesmo lugar
/// (mudar o tamanho da janela viva deixava o GPUI desenhando no tamanho antigo).
pub fn reabrir(me: &mut Casca, canto: gpui_kit::Point<gpui_kit::Pixels>, cx: &mut Context<Casca>) {
    let Some(h) = me.mini.take() else { return };
    me.mini_topo = None;
    cx.defer(move |cx| {
        let _ = h.update(cx, |_, w, _| w.remove_window());
    });
    abrir(me, canto, false, cx);
}

/// Abre a janela do mini com o canto de baixo à direita em `canto`; `minimizar` minimiza a principal.
fn abrir(me: &Casca, canto: gpui_kit::Point<gpui_kit::Pixels>, minimizar: bool, cx: &mut Context<Casca>) {
    // lido daqui (a casca está no meio de uma atualização: ler a entidade de novo entraria em pânico)
    let (larg, alt) = tamanho(me.motor.config().tocando.mini_estilo == "capa");
    let casca = cx.entity();
    let origem = point(canto.x - px(larg), canto.y - px(alt));
    let opcoes = WindowOptions {
        titlebar: None,
        kind: WindowKind::PopUp,
        is_resizable: false,
        is_movable: true,
        focus: true,
        show: true,
        // opaca: a transparência do Windows (SetWindowCompositionAttribute) cortava a sombra num retângulo e
        // deixava restos da tela de trás nos cantos; os cantos redondos vêm do próprio DWM (`sistema::moldura_mini`)
        window_background: WindowBackgroundAppearance::Opaque,
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: origem,
            size: size(px(larg), px(alt)),
        })),
        ..Default::default()
    };
    // fora da atualização da casca: abrir a janela já desenha o mini, que lê a casca
    let principal = me.principal;
    cx.defer(move |cx| {
        let alvo = casca.clone();
        let aberta = cx.open_window(opcoes, move |_, cx| {
            cx.new(|cx| Mini {
                _observa: cx.observe(&alvo, |_, _, cx| cx.notify()),
                casca: alvo,
            })
        });
        match aberta {
            Ok(h) => {
                casca.update(cx, |me, cx| {
                    me.mini = Some(h.into());
                    cx.notify();
                });
                if minimizar && let Some(p) = principal {
                    let _ = p.update(cx, |_, w, _| w.minimize_window());
                }
            }
            Err(e) => casca.update(cx, |me, cx| {
                me.avisar(trf!("Não consegui abrir o miniplayer: {e}", e = e), true);
                cx.notify();
            }),
        }
    });
}
