//! A barra de cima (R7.2): o "voltar", as abas estilo navegador e as ações globais à direita.

use super::*;
use crate::abas::FIXAS;
use crate::app::AcaoAba;
use crate::listas::ItemSuspenso;

const ALTURA_ABA: f32 = 30.0;

impl Casca {
    pub(super) fn barra_topo(&mut self, v: &V, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let pode_voltar = !self.abas.atual().atras.is_empty() || self.detalhe.is_some();
        let voltar = {
            let h = self.v("h_topo_voltar", 0.0);
            div()
                .id("topo_voltar")
                .size(px(28.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .when(pode_voltar, |d| d.cursor_pointer().bg(v.ac_a(0.10 * h)))
                .child(ico(
                    "chevron-left",
                    18.0,
                    if pode_voltar {
                        v.texto()
                    } else {
                        hsla(com_alfa(v.p.text_faint, 0.5))
                    },
                ))
                .tooltip(|w, cx| Tooltip::new(tr!("Voltar (Alt ←)")).build(w, cx))
                .botao_a11y(tr!("Voltar (Alt ←)"))
                .on_hover(cx.listener(|me, e: &bool, _, cx| {
                    me.alvo("h_topo_voltar", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(cx.listener(|me, _, w, cx| {
                    me.voltar_completo(w, cx);
                    cx.notify();
                }))
        };

        // muitas abas: as abertas encolhem (rótulo com "…") até um mínimo, como num navegador; o que ainda
        // sobrar é cortado aqui dentro, e nunca empurra as ações nem os botões da janela para fora
        let mut abas = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .min_w_0()
            .flex_shrink(1.0)
            .overflow_hidden();
        for i in 0..self.abas.lista.len() {
            abas = abas.child(self.aba_vista(i, v, window, cx));
        }

        let direita = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .occlude()
            .child(self.acao_topo(
                "topo_atividade",
                "bell",
                tr!("Atividade: downloads e Esteira (Ctrl E)"),
                self.atividade_pendente(),
                v,
                cx,
                |me, w, cx| me.ir_pela_aba(Tela::Esteira, w, cx),
            ))
            .child(self.acao_topo(
                "topo_amigos",
                "users",
                tr!("Amigos e conversas do Soulseek (Ctrl 0)"),
                self.social.nao_lidas_privadas() + self.social.nao_lidas_salas(),
                v,
                cx,
                |me, w, cx| me.ir_pela_aba(Tela::Comunidade, w, cx),
            ))
            .child(self.acao_topo(
                "topo_feedback",
                "megaphone",
                tr!("Feedback: relatar um problema ou sugerir"),
                0,
                v,
                cx,
                |me, w, cx| me.ir_pela_aba(Tela::Feedback, w, cx),
            ))
            .child(self.acao_topo(
                "topo_config",
                "settings",
                tr!("Configurações (Ctrl ,)"),
                0,
                v,
                cx,
                |me, w, cx| me.ir_pela_aba(Tela::Config, w, cx),
            ))
            .child(self.acao_topo(
                "topo_estatisticas",
                Tela::Estatisticas.icone(),
                Tela::Estatisticas.nome(),
                0,
                v,
                cx,
                |me, w, cx| me.ir_pela_aba(Tela::Estatisticas, w, cx),
            ))
            .child(
                self.acao_topo("topo_voce", "circle-user-round", tr!("Você"), 0, v, cx, |me, w, _| {
                    me.menu_voce(w)
                }),
            );

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .pl(px(10.0))
            .pr(px(8.0))
            // retorno R9, item 25: o Monograma âmbar (fundo no acento, "a" escuro)
            .child(
                div()
                    .size(px(20.0))
                    .flex_none()
                    .rounded(px(5.5))
                    // a cor da marca é fixa (não segue o tema nem a capa)
                    .bg(hsla([
                        0xF2 as f32 / 255.0,
                        0xA3 as f32 / 255.0,
                        0x3A as f32 / 255.0,
                        1.0,
                    ]))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico("marca", 16.0, hsla([0.09, 0.09, 0.09, 1.0]))),
            )
            .child(voltar)
            .child(abas)
            // o vão entre as abas e as ações arrasta a janela
            .child(div().flex_1().min_w(px(24.0)).h_full())
            .child(direita)
    }

    fn aba_vista(&mut self, i: usize, v: &V, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let aba = self.abas.lista[i].clone();
        let ativa = i == self.abas.ativa;
        let (rotulo, icone) = self.rotulo_da_aba(&aba);
        let h = self.v(&format!("h_aba{i}"), 0.0);
        let cor_t = if ativa {
            v.texto()
        } else {
            hsla(cor::misturar(v.p.text_muted, v.p.text, h))
        };
        let base = tipo(div(), t().tipo.callout)
            .id(("aba", i))
            .h(px(ALTURA_ABA))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .px(px(12.0))
            .rounded_full()
            .occlude()
            .cursor_pointer()
            .text_color(cor_t)
            .font_weight(peso(if ativa { 600.0 } else { 500.0 }))
            .bg(if ativa {
                hsla(v.p.surface_raised)
            } else {
                v.ac_a(0.07 * h)
            })
            .when(ativa, |d| d.border_1().border_color(hsla(com_alfa(v.p.outline, 0.8))))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_aba{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }));
        // a aba Buscar ativa vira o campo de texto
        if aba.fixa == Some(Tela::Buscar) && ativa && self.tela == Tela::Buscar {
            return base
                .w(px(300.0))
                .child(ico("search", 15.0, v.ac()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&self.busca).appearance(false).cleanable(true)),
                )
                .on_click(cx.listener(|me, _, w, cx| {
                    me.busca.update(cx, |s, cx| s.focus(w, cx));
                }));
        }
        let fechavel = aba.fixa.is_none();
        let h_x = self.v(&format!("h_aba_x{i}"), 0.0);
        let _ = window;
        base.max_w(px(if fechavel { 200.0 } else { 140.0 }))
            // a aba aberta encolhe até mostrar o ícone, um pedaço do nome e o X; a ativa um pouco mais
            .when(fechavel, |d| {
                d.flex_shrink(1.0).min_w(px(if ativa { 96.0 } else { 64.0 }))
            })
            .child(ico(icone, 15.0, if ativa { v.ac() } else { cor_t }))
            .child(div().min_w_0().truncate().child(rotulo.clone()))
            .when(fechavel, |d| {
                d.child(
                    div()
                        .id(("aba_x", i))
                        .size(px(18.0))
                        .flex_none()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(v.ac_a(0.14 * h_x))
                        .opacity(if ativa { 1.0 } else { 0.35 + 0.65 * h })
                        .child(ico("x", 12.0, cor_t))
                        .tooltip(|w, cx| Tooltip::new(tr!("Fechar (Ctrl W)")).build(w, cx))
                        .botao_a11y(tr!("Fechar (Ctrl W)"))
                        .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                            me.alvo(&format!("h_aba_x{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |me, _, w, cx| {
                            cx.stop_propagation();
                            me.executar(&Acao::Aba(AcaoAba::Fechar(i)), w, cx);
                            cx.notify();
                        })),
                )
            })
            .tooltip(move |w, cx| {
                let atalho = match FIXAS.iter().position(|f| aba.fixa == Some(*f)) {
                    Some(n) => trf!("{rotulo} (Ctrl {a0})", rotulo = rotulo, a0 = n + 1),
                    None => rotulo.clone(),
                };
                Tooltip::new(atalho).build(w, cx)
            })
            .on_click(cx.listener(move |me, _, w, cx| {
                me.executar(&Acao::Aba(AcaoAba::Ativar(i)), w, cx);
                if me.tela == Tela::Buscar {
                    me.busca.update(cx, |s, cx| s.focus(w, cx));
                }
                cx.notify();
            }))
    }

    #[allow(clippy::too_many_arguments)]
    fn acao_topo(
        &mut self,
        id: &'static str,
        icone: &'static str,
        dica: &'static str,
        contador: usize,
        v: &V,
        cx: &mut Context<Self>,
        f: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let h = self.v(&format!("h_{id}"), 0.0);
        div()
            .id(id)
            .relative()
            .size(px(32.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(v.ac_a(0.10 * h))
            .child(ico(icone, 17.0, hsla(cor::misturar(v.p.text_muted, v.p.text, h))))
            .when(contador > 0, |d| {
                d.child(
                    tipo(div(), t().tipo.micro)
                        .absolute()
                        .top(px(0.0))
                        .right(px(-2.0))
                        .min_w(px(16.0))
                        .h(px(16.0))
                        .px(px(4.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(v.ac())
                        .text_color(V::h(v.sobre))
                        .font_features(tnum())
                        .child(if contador > 99 {
                            "99+".to_owned()
                        } else {
                            contador.to_string()
                        }),
                )
            })
            .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
            .botao_a11y(dica)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| {
                f(me, w, cx);
                cx.notify();
            }))
    }

    /// Pedidos andando na Esteira e downloads ativos (o número no sino).
    fn atividade_pendente(&self) -> usize {
        self.esteira.contagem(crate::esteira_ui::Filtro::Andando)
    }

    /// O menu "Você": o perfil e o que mora fora das abas fixas.
    fn menu_voce(&mut self, window: &Window) {
        let itens = vec![
            ItemSuspenso::novo(
                Tela::Estatisticas.icone(),
                Tela::Estatisticas.nome(),
                Acao::Ir(Tela::Estatisticas),
            ),
            ItemSuspenso::novo("radio", tr!("Soulseek"), Acao::Ir(Tela::Soulseek)),
            ItemSuspenso::novo("workflow", tr!("Esteira"), Acao::Ir(Tela::Esteira)),
            ItemSuspenso::novo("smartphone", tr!("Aparelhos"), Acao::Ir(Tela::Aparelhos)),
            ItemSuspenso::novo("messages-square", tr!("Comunidade"), Acao::Ir(Tela::Comunidade)),
            ItemSuspenso::novo("heart", tr!("Trazer do Spotify"), Acao::Ir(Tela::Spotify)),
            ItemSuspenso::novo("scan-search", tr!("Verificador"), Acao::Ir(Tela::Verificador)),
            ItemSuspenso::novo("plug", tr!("Plugins"), Acao::Ir(Tela::Plugins)),
            ItemSuspenso::novo("copy-check", tr!("Repetidas"), Acao::Ir(Tela::Repetidas)),
            ItemSuspenso::novo("settings", tr!("Configurações"), Acao::Ir(Tela::Config)),
            ItemSuspenso::novo(
                "graduation-cap",
                tr!("Tutorial"),
                Acao::Guia(crate::guia_ui::AcaoGuia::Abrir),
            )
            .com_secao(tr!("Ajuda")),
            ItemSuspenso::novo("megaphone", tr!("Feedback"), Acao::Ir(Tela::Feedback)),
        ];
        let largura = 220.0;
        let x = (f32::from(window.viewport_size().width) - largura - 120.0).max(8.0);
        self.abrir_suspenso(itens, x, 40.0, largura);
    }
}
