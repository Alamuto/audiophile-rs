//! O desenho do miniplayer. A janela principal fica minimizada (sem quadros), então aqui não há molas:
//! o hover usa os estilos do próprio GPUI, que não dependem do relógio da casca.

use super::*;

impl Casca {
    pub(crate) fn mini_vista(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let v = self.v_quadro();
        let tocando = self.inst.estado == Estado::Tocando;
        let dur = self.duracao();
        let pos = self.posicao_agora();
        let frac = dur.map_or(0.0, |d| (pos / d).clamp(0.0, 1.0)) as f32;
        let (titulo, art) = self
            .atual
            .as_ref()
            .map(|a| (a.titulo.clone(), artistas(&a.artistas)))
            .unwrap_or_else(|| ("Nada tocando".into(), "Audiophile".into()));
        let capa = self.capa(
            self.atual.as_ref().and_then(|a| a.capa.as_deref()),
            88.0,
            t().raio.medium,
            &v,
        );
        let hover = hsla(com_alfa(v.p.text, 0.10));
        let botao = |id: &'static str, icone: &'static str, tam: f32, dica: &'static str| {
            div()
                .id(id)
                .size(px(32.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(ico(icone, tam, v.texto()))
                .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
        };
        let play = div()
            .id("mini_play")
            .size(px(36.0))
            .rounded_full()
            .bg(v.ac())
            .hover(|s| s.opacity(0.9))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(ico(if tocando { "pause" } else { "play" }, 16.0, V::h(v.sobre_ui)))
            .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::TocarPausar, w, cx)));
        // por cima ou não: aplicado na janela do mini quando a escolha muda
        let (no_topo, travado) = {
            let c = &self.motor.config().tocando;
            (c.mini_no_topo, c.mini_travado)
        };
        if self.mini_topo != Some(no_topo) {
            crate::sistema::por_cima(crate::integracao::hwnd_de(window), no_topo);
            self.mini_topo = Some(no_topo);
        }
        let ativo = v.ac();
        let alternar = |id: &'static str, icone: &'static str, ligado: bool, dica: &'static str| {
            div()
                .id(id)
                .size(px(26.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(ligado, |d| d.bg(hsla(com_alfa(v.acento, 0.16))))
                .hover(move |s| s.bg(hover))
                // só aparecem com o mouse em cima do mini (ligados, ficam à vista)
                .opacity(if ligado { 1.0 } else { 0.0 })
                .group_hover("mini", |s| s.opacity(1.0))
                .child(ico(icone, 13.0, if ligado { ativo } else { v.fraco() }))
                .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
        };
        let b_topo = alternar(
            "mini_topo",
            if no_topo { "pin" } else { "pin-off" },
            no_topo,
            if no_topo {
                "Sempre por cima (ligado)"
            } else {
                "Sempre por cima (desligado)"
            },
        )
        .on_click(cx.listener(|me, _, _, cx| {
            let _ = me
                .motor
                .mudar_config(|c| c.tocando.mini_no_topo = !c.tocando.mini_no_topo);
            cx.notify();
        }));
        let b_trava = alternar(
            "mini_trava",
            if travado { "lock" } else { "lock-open" },
            travado,
            if travado {
                "Posição travada"
            } else {
                "Travar a posição"
            },
        )
        .on_click(cx.listener(|me, _, _, cx| {
            let _ = me
                .motor
                .mudar_config(|c| c.tocando.mini_travado = !c.tocando.mini_travado);
            cx.notify();
        }));
        let mover = move |me: &mut Casca, w: &mut Window| {
            if !me.motor.config().tocando.mini_travado {
                w.start_window_move();
            }
        };
        div()
            .id("mini_raiz")
            .group("mini")
            .size_full()
            .p(px(4.0))
            .font_family(t().tipo.familia.clone())
            .text_color(v.texto())
            .child(
                div()
                    .size_full()
                    .p(px(10.0))
                    .rounded(px(t().raio.large))
                    .bg(v.sup())
                    .border_1()
                    .border_color(hsla(com_alfa(v.p.outline, 0.8)))
                    .shadow(sombra(3, self.escuro()))
                    .overflow_hidden()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        // a capa arrasta a janela
                        div()
                            .id("mini_capa")
                            .flex_none()
                            .when(!travado, |d| d.cursor_grab())
                            .child(capa)
                            .on_mouse_down(MouseButton::Left, cx.listener(move |me, _, w, _| mover(me, w))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(
                                div()
                                    .id("mini_textos")
                                    .flex()
                                    .items_start()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                tipo(div(), t().tipo.callout)
                                                    .font_weight(peso(600.0))
                                                    .truncate()
                                                    .child(titulo),
                                            )
                                            .child(
                                                tipo(div(), t().tipo.caption)
                                                    .text_color(v.fraco())
                                                    .truncate()
                                                    .child(art),
                                            )
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |me, _, w, _| mover(me, w)),
                                            ),
                                    )
                                    .child(b_topo)
                                    .child(b_trava)
                                    .child(
                                        botao("mini_expandir", "maximize-2", 14.0, "Voltar à janela completa")
                                            .on_click(
                                                cx.listener(|me, _, w, cx| me.executar(&Acao::AlternarMini, w, cx)),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        botao("mini_ant", "skip-back", 15.0, "Anterior")
                                            .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::Anterior, w, cx))),
                                    )
                                    .child(play)
                                    .child(
                                        botao("mini_prox", "skip-forward", 15.0, "Próxima")
                                            .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::Proxima, w, cx))),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .ml(px(6.0))
                                            .h(px(3.0))
                                            .rounded_full()
                                            .bg(hsla(com_alfa(v.p.text, 0.14)))
                                            .child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac())),
                                    )
                                    .child(
                                        tipo(div(), t().tipo.caption)
                                            .font_features(tnum())
                                            .text_color(v.tenue())
                                            .child(tempo(pos)),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }
}
