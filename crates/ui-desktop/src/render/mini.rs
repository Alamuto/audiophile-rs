//! O desenho do miniplayer. A janela principal fica minimizada (sem quadros), então aqui não há molas:
//! o hover usa os estilos do próprio GPUI, que não dependem do relógio da casca.

use super::*;
use gpui_kit::{linear_color_stop, linear_gradient};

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
            .unwrap_or_else(|| (tr!("Nada tocando").into(), tr!("Audiophile").into()));
        let hash_capa = self.atual.as_ref().and_then(|a| a.capa.clone());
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
                .botao_a11y(dica)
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
            let hwnd = crate::integracao::hwnd_de(window);
            // cantos redondos do Windows 11 e uma borda fina do tema (a janela é opaca, do tamanho do mini)
            crate::sistema::moldura_mini(hwnd, v.p.outline);
            crate::sistema::por_cima(hwnd, no_topo);
            self.mini_topo = Some(no_topo);
        }
        // trocar o formato muda o tamanho da janela, ancorada no canto de baixo à direita
        let (formato_capa, sempre_musica) = {
            let c = &self.motor.config().tocando;
            (c.mini_estilo == "capa", c.mini_sempre_musica)
        };
        if self.mini_formato != Some(formato_capa) {
            if self.mini_formato.is_some() {
                let b = window.bounds();
                let canto = point(b.origin.x + b.size.width, b.origin.y + b.size.height);
                self.mini_formato = None;
                crate::mini::reabrir(self, canto, cx);
            } else {
                self.mini_formato = Some(formato_capa);
            }
        }
        let ativo = v.ac();
        let pisca = self.mini_pisca_trava;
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
                .when(id == "mini_trava" && pisca, |d| d.bg(hsla(com_alfa(v.acento, 0.55))))
                .hover(move |s| s.bg(hover))
                // só aparecem com o mouse em cima do mini (ligados, ficam à vista)
                .opacity(if ligado { 1.0 } else { 0.0 })
                .group_hover("mini", |s| s.opacity(1.0))
                .child(ico(icone, 13.0, if ligado { ativo } else { v.fraco() }))
                .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
                .botao_a11y(dica)
        };
        let b_topo = alternar(
            "mini_topo",
            if no_topo { "pin" } else { "pin-off" },
            no_topo,
            if no_topo {
                tr!("Sempre por cima (ligado)")
            } else {
                tr!("Sempre por cima (desligado)")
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
                tr!("Posição travada")
            } else {
                tr!("Travar a posição")
            },
        )
        .on_click(cx.listener(|me, _, _, cx| {
            let _ = me
                .motor
                .mudar_config(|c| c.tocando.mini_travado = !c.tocando.mini_travado);
            cx.notify();
        }));
        let mover = move |me: &mut Casca, w: &mut Window, cx: &mut Context<Casca>| me.mover_mini(w, cx);
        let b_formato = alternar(
            "mini_formato",
            if formato_capa { "picture-in-picture-2" } else { "square" },
            false,
            if formato_capa {
                tr!("Formato barra")
            } else {
                tr!("Formato capa")
            },
        )
        .on_click(cx.listener(move |me, _, _, cx| {
            let novo = if formato_capa { "barra" } else { "capa" };
            let _ = me.motor.mudar_config(|c| c.tocando.mini_estilo = novo.into());
            cx.notify();
        }));
        if formato_capa {
            return self.mini_capa(
                MiniCapa {
                    hash: hash_capa,
                    titulo,
                    art,
                    frac,
                    pos,
                    tocando,
                    travado,
                    sempre_musica,
                },
                [b_topo, b_trava, b_formato],
                &v,
                cx,
            );
        }
        div()
            .id("mini_raiz")
            .group("mini")
            .size_full()
            .opacity(self.motor.config().tocando.mini_opacidade.clamp(0.3, 1.0))
            .hover(|s| s.opacity(1.0))
            .bg(v.sup())
            .font_family(t().tipo.familia.clone())
            .text_color(v.texto())
            .child(
                div()
                    .size_full()
                    .p(px(12.0))
                    .bg(v.sup())
                    .overflow_hidden()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        // a capa arrasta a janela
                        div()
                            .id("mini_capa")
                            .flex_none()
                            .when(!travado, |d| d.cursor_grab())
                            .child(self.capa(hash_capa.as_deref(), 88.0, t().raio.medium, &v))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |me, _, w, cx| mover(me, w, cx))),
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
                                                cx.listener(move |me, _, w, cx| mover(me, w, cx)),
                                            ),
                                    )
                                    .child(b_formato)
                                    .child(b_topo)
                                    .child(b_trava)
                                    .child(
                                        botao("mini_expandir", "maximize-2", 14.0, tr!("Voltar à janela completa"))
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
                                        botao("mini_ant", "skip-back", 15.0, tr!("Anterior"))
                                            .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::Anterior, w, cx))),
                                    )
                                    .child(play)
                                    .child(
                                        botao("mini_prox", "skip-forward", 15.0, tr!("Próxima"))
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

    /// O mini no formato capa (o "coverplayer" do Dopamine): a capa ocupa a janela; com o mouse em
    /// cima, um degradê escuro sobe de baixo com o nome, os controles e o progresso.
    fn mini_capa(&mut self, m: MiniCapa, botoes: [Stateful<Div>; 3], v: &V, cx: &mut Context<Self>) -> AnyElement {
        // a janela inteira é a capa: quadrada, sem margem
        let lado = crate::mini::LADO_CAPA;
        let branco = gpui_kit::white();
        let fraco = gpui_kit::hsla(0.0, 0.0, 1.0, 0.72);
        let travado = m.travado;
        let mover = move |me: &mut Casca, w: &mut Window, cx: &mut Context<Casca>| me.mover_mini(w, cx);
        let botao = |id: &'static str, icone: &'static str, tam: f32, d: f32, dica: &'static str| {
            div()
                .id(id)
                .size(px(d))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(gpui_kit::hsla(0.0, 0.0, 1.0, 0.16)))
                .child(ico(icone, tam, branco))
                .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
                .botao_a11y(dica)
        };
        let play = div()
            .id("mini_play")
            .size(px(44.0))
            .rounded_full()
            .bg(branco)
            .hover(|s| s.opacity(0.9))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(ico(
                if m.tocando { "pause" } else { "play" },
                18.0,
                gpui_kit::hsla(0.0, 0.0, 0.08, 1.0),
            ))
            .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::TocarPausar, w, cx)));
        let [b_topo, b_trava, b_formato] = botoes;
        // os alternadores ficam numa pílula de vidro escuro para lerem sobre qualquer capa
        let topo = div()
            .absolute()
            .top(px(8.0))
            .right(px(8.0))
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(2.0))
            .rounded_full()
            .bg(gpui_kit::hsla(0.0, 0.0, 0.0, 0.0))
            .group_hover("mini", |s| s.bg(gpui_kit::hsla(0.0, 0.0, 0.0, 0.42)))
            .child(b_formato)
            .child(b_topo)
            .child(b_trava)
            .child(
                botao(
                    "mini_expandir",
                    "maximize-2",
                    13.0,
                    26.0,
                    tr!("Voltar à janela completa"),
                )
                .opacity(0.0)
                .group_hover("mini", |s| s.opacity(1.0))
                .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::AlternarMini, w, cx))),
            );
        let textos = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(
                tipo(div(), t().tipo.callout)
                    .font_weight(peso(650.0))
                    .text_color(branco)
                    .truncate()
                    .child(m.titulo),
            )
            .child(tipo(div(), t().tipo.caption).text_color(fraco).truncate().child(m.art));
        // os controles no meio da capa, sobre um véu escuro, só com o mouse em cima
        let controles = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(18.0))
            .bg(gpui_kit::hsla(0.0, 0.0, 0.0, 0.0))
            .group_hover("mini", |s| s.bg(gpui_kit::hsla(0.0, 0.0, 0.0, 0.34)))
            .child(
                botao("mini_ant", "skip-back", 18.0, 40.0, tr!("Anterior"))
                    .opacity(0.0)
                    .group_hover("mini", |s| s.opacity(1.0))
                    .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::Anterior, w, cx))),
            )
            .child(play.opacity(0.0).group_hover("mini", |s| s.opacity(1.0)))
            .child(
                botao("mini_prox", "skip-forward", 18.0, 40.0, tr!("Próxima"))
                    .opacity(0.0)
                    .group_hover("mini", |s| s.opacity(1.0))
                    .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::Proxima, w, cx))),
            );
        let progresso = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .h(px(3.0))
                    .rounded_full()
                    .bg(gpui_kit::hsla(0.0, 0.0, 1.0, 0.22))
                    .child(div().h_full().w(relative(m.frac)).rounded_full().bg(branco)),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .font_features(tnum())
                    .text_color(fraco)
                    .child(tempo(m.pos)),
            );
        // embaixo: nome e progresso sobre um degradê (sempre, ou só com o mouse em cima)
        let painel = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .pt(px(56.0))
            .px(px(14.0))
            .pb(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(gpui_kit::hsla(0.0, 0.0, 0.0, 0.0), 0.0),
                linear_color_stop(gpui_kit::hsla(0.0, 0.0, 0.0, 0.72), 0.7),
            ))
            .opacity(if m.sempre_musica { 1.0 } else { 0.0 })
            .group_hover("mini", |s| s.opacity(1.0))
            .child(textos)
            .child(progresso);
        div()
            .id("mini_raiz")
            .group("mini")
            .size_full()
            .opacity(self.motor.config().tocando.mini_opacidade.clamp(0.3, 1.0))
            .hover(|s| s.opacity(1.0))
            .bg(v.sup())
            .font_family(t().tipo.familia.clone())
            .child(
                div()
                    .id("mini_capa")
                    .relative()
                    .size(px(lado))
                    .overflow_hidden()
                    .bg(v.sup())
                    .when(!travado, |d| d.cursor_grab())
                    .on_mouse_down(MouseButton::Left, cx.listener(move |me, _, w, cx| mover(me, w, cx)))
                    .child(self.capa(m.hash.as_deref(), lado, 0.0, v))
                    .child(controles)
                    .child(painel)
                    .child(topo),
            )
            .into_any_element()
    }
}

/// O que o mini capa desenha, já lido da casca.
pub(crate) struct MiniCapa {
    hash: Option<String>,
    titulo: String,
    art: String,
    frac: f32,
    pos: f64,
    tocando: bool,
    travado: bool,
    sempre_musica: bool,
}

impl Casca {
    /// Arrasta o mini pela tela. Travado (o cadeado), ele fica onde está e o cadeado acende um instante,
    /// para ficar claro por que não andou.
    fn mover_mini(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.motor.config().tocando.mini_travado {
            w.start_window_move();
            return;
        }
        self.mini_pisca_trava = true;
        cx.notify();
        cx.spawn(async move |me, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(900))
                .await;
            let _ = me.update(cx, |me, cx| {
                me.mini_pisca_trava = false;
                cx.notify();
            });
        })
        .detach();
    }
}
