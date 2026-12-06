//! Barra de rolagem que se pode agarrar, para as listas longas (a tabela de faixas tem milhares de
//! linhas e a roda do mouse sozinha não basta para ir do começo ao fim).

use super::*;
use gpui_kit::{DragMoveEvent, ScrollHandle};

/// O que vai na mão enquanto se arrasta o polegar (só o nome da lista; não desenha nada).
#[derive(Clone)]
pub struct ArrastoRolagem(pub &'static str);

impl Render for ArrastoRolagem {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Largura do trilho (a área que aceita o clique é a do trilho inteiro).
pub(super) const TRILHO: f32 = 14.0;
const POLEGAR_MIN: f32 = 36.0;

/// Posição do polegar: (altura do polegar, topo do polegar) para a vista e o quanto dá para rolar.
fn polegar(vista: f32, max: f32, rolado: f32) -> (f32, f32) {
    if vista <= 0.0 || max <= 0.0 {
        return (vista.max(0.0), 0.0);
    }
    let alto = (vista * vista / (vista + max)).clamp(POLEGAR_MIN.min(vista), vista);
    let frac = (rolado / max).clamp(0.0, 1.0);
    (alto, frac * (vista - alto))
}

/// Quanto rolar para o polegar ficar centrado em `y` (dentro do trilho de altura `vista`).
fn rolagem_para(y: f32, vista: f32, max: f32) -> f32 {
    let (alto, _) = polegar(vista, max, 0.0);
    let curso = (vista - alto).max(1.0);
    ((y - alto / 2.0) / curso).clamp(0.0, 1.0) * max
}

impl Casca {
    /// Trilho com polegar sobre a borda direita de uma lista rolável (`nome`: a chave da rolagem). Vai
    /// como filho de um contêiner `relative()` do tamanho da lista. Agarrar o polegar arrasta; clicar no
    /// trilho pula para ali.
    pub(super) fn barra_rolagem(
        &mut self,
        nome: &'static str,
        h: &ScrollHandle,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let vista = f32::from(h.bounds().size.height);
        let max = f32::from(h.max_offset().y);
        if max <= 1.0 || vista <= 0.0 {
            return None;
        }
        let rolado = -f32::from(h.offset().y);
        let (alto, topo) = polegar(vista, max, rolado);
        let chave = format!("h_rol_{nome}");
        let hv = self.v(&chave, 0.0);
        let agarrado = self.rolagem_agarrada == Some(nome);
        let forte = if agarrado { 1.0 } else { hv };
        let largura = 5.0 + 4.0 * forte;
        let (h1, h2, h3) = (h.clone(), h.clone(), chave.clone());
        Some(
            div()
                .id(SharedString::from(format!("rolagem_{nome}")))
                .absolute()
                .top_0()
                .right(px(-TRILHO - 2.0))
                .w(px(TRILHO))
                .h_full()
                .cursor_pointer()
                .child(
                    div()
                        .absolute()
                        .top(px(topo))
                        .right(px((TRILHO - largura) / 2.0))
                        .w(px(largura))
                        .h(px(alto))
                        .rounded_full()
                        .bg(if agarrado {
                            v.ac()
                        } else {
                            hsla(com_alfa(v.p.text, 0.18 + 0.22 * hv))
                        }),
                )
                .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                    me.alvo(&h3, "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |me, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        // fora do polegar: pula para ali; no polegar, só agarra
                        let b = h1.bounds();
                        let y = f32::from(e.position.y - b.origin.y);
                        let vista = f32::from(b.size.height);
                        let max = f32::from(h1.max_offset().y);
                        let (alto, topo) = polegar(vista, max, -f32::from(h1.offset().y));
                        if y < topo || y > topo + alto {
                            let r = rolagem_para(y, vista, max);
                            h1.set_offset(point(h1.offset().x, px(-r)));
                        }
                        me.rolagem_agarrada = Some(nome);
                        cx.notify();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|me, _, _, cx| {
                        me.rolagem_agarrada = None;
                        cx.notify();
                    }),
                )
                .on_drag(ArrastoRolagem(nome), |d, _, _, cx| cx.new(|_| d.clone()))
                .on_drag_move::<ArrastoRolagem>(cx.listener(move |me, e: &DragMoveEvent<ArrastoRolagem>, _, cx| {
                    if e.drag(cx).0 != nome {
                        return;
                    }
                    let b = h2.bounds();
                    let y = f32::from(e.event.position.y - b.origin.y);
                    let r = rolagem_para(y, f32::from(b.size.height), f32::from(h2.max_offset().y));
                    h2.set_offset(point(h2.offset().x, px(-r)));
                    me.rolagem_agarrada = Some(nome);
                    cx.notify();
                }))
                .on_drop(cx.listener(|me, _: &ArrastoRolagem, _, cx| {
                    me.rolagem_agarrada = None;
                    cx.notify();
                }))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn polegar_acompanha_a_rolagem() {
        // vista 500, conteúdo 5000: polegar de 50 px, no topo, no meio e no fim
        assert_eq!(polegar(500.0, 4500.0, 0.0), (50.0, 0.0));
        assert_eq!(polegar(500.0, 4500.0, 2250.0), (50.0, 225.0));
        assert_eq!(polegar(500.0, 4500.0, 4500.0), (50.0, 450.0));
        // conteúdo enorme: o polegar não fica menor que o mínimo
        assert_eq!(polegar(500.0, 1_000_000.0, 0.0).0, POLEGAR_MIN);
        // clicar no fim do trilho leva ao fim; no começo, ao começo
        assert_eq!(rolagem_para(500.0, 500.0, 4500.0), 4500.0);
        assert_eq!(rolagem_para(0.0, 500.0, 4500.0), 0.0);
    }
}
