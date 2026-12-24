//! O sino: a lista do que aconteceu no app, da mais nova para a mais velha, por dia. Cada linha leva ao lugar dela.

use crate::render::*;
use crate::telas::esteira::Filtro;
use crate::telas::notificacoes::{self as nu, AcaoNotif, PAGINA, Tipo, Tom};
use gpui_kit::ElementId;

fn n(a: AcaoNotif) -> Acao {
    Acao::Notificacoes(a)
}

/// Largura da coluna: a linha lê bem e a hora fica perto do texto.
const LARGURA: f32 = 860.0;

fn cor_do_tom(t_: Tom) -> Cor {
    match t_ {
        Tom::Bom => t().tom_ok,
        Tom::Aviso => t().tom_aviso,
        Tom::Erro => t().tom_erro,
    }
}

impl Casca {
    pub(crate) fn tela_notificacoes(&mut self, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let vazia = self.notificacoes.no_filtro().next().is_none();
        let andando = self.esteira.contagem(Filtro::Andando);
        let mut botoes = div().flex().flex_wrap().gap(px(8.0));
        if andando > 0 {
            botoes = botoes.child(self.botao(
                "notif_esteira",
                Some(Tela::Esteira.icone()),
                trf!("Esteira · {n} andando", n = andando),
                false,
                v,
                cx,
                Acao::Ir(Tela::Esteira),
            ));
        }
        if !vazia {
            botoes = botoes.child(self.botao(
                "notif_limpar",
                Some("trash-2"),
                tr!("Limpar"),
                false,
                v,
                cx,
                n(AcaoNotif::Limpar),
            ));
        }
        botoes = botoes.child(self.botao(
            "notif_opcoes",
            Some("settings"),
            tr!("Opções"),
            false,
            v,
            cx,
            n(AcaoNotif::Opcoes(crate::telas::config::Secao::Sistema)),
        ));
        let topo = div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap(px(t().esp("x3")))
            .child(Self::cabecalho_flex(
                tr!("Notificações"),
                tr!("O que chegou, o que falhou e o que espera você. Ficam por 30 dias."),
                v,
            ))
            .child(botoes);
        let mut corpo = div()
            .w_full()
            .max_w(px(LARGURA))
            .flex()
            .flex_col()
            .gap(px(t().esp("x4")))
            .pb(px(t().esp("x12")))
            .child(Self::entrar(topo, 0, p));
        if let Some(f) = self.filtros_notificacoes(v, cx) {
            corpo = corpo.child(Self::entrar(f, 1, p));
        }
        if vazia {
            corpo = corpo.child(Self::entrar(
                Self::vazio_slsk(
                    "bell",
                    tr!("Nada novo por aqui"),
                    tr!(
                        "Quando uma música chegar, um download falhar, um aparelho pedir para entrar ou sair um disco de quem você acompanha, aparece aqui."
                    ),
                    false,
                    None,
                    v,
                ),
                2,
                p,
            ));
        }
        for (i, (dia, ids)) in self
            .notificacoes
            .por_dia(crate::telas::playlists::agora_s())
            .into_iter()
            .enumerate()
        {
            let mut grupo = div().w_full().flex().flex_col().gap(px(2.0)).child(
                tipo(div(), t().tipo.caption)
                    .px(px(12.0))
                    .pb(px(4.0))
                    .font_weight(peso(600.0))
                    .text_color(v.fraco())
                    .child(dia),
            );
            for id in ids {
                if let Some(l) = self.linha_notificacao(id, v, cx) {
                    grupo = grupo.child(l);
                }
            }
            corpo = corpo.child(Self::entrar(grupo, 2 + i, p));
        }
        if self.notificacoes.no_filtro().count() > self.notificacoes.mostrar.max(PAGINA) {
            corpo = corpo.child(div().flex().justify_center().child(self.botao(
                "notif_mais",
                Some("chevron-down"),
                tr!("Mostrar mais"),
                false,
                v,
                cx,
                n(AcaoNotif::Mais),
            )));
        }
        div().size_full().child(
            div()
                .id("notif_rola")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.notificacoes.rolagem)
                .child(corpo),
        )
    }

    /// Os tipos que há na lista; com um só, não há o que filtrar.
    fn filtros_notificacoes(&mut self, v: &V, cx: &mut Context<Self>) -> Option<Div> {
        let ha = self.notificacoes.tipos();
        if ha.len() < 2 {
            return None;
        }
        let atual = self.notificacoes.filtro;
        let mut linha = div().flex().flex_wrap().gap(px(8.0)).child(self.ficha_slsk(
            "notif_f_todas",
            "bell",
            tr!("Todas"),
            atual.is_none(),
            v,
            cx,
            n(AcaoNotif::Filtro(None)),
        ));
        for x in ha {
            linha = linha.child(self.ficha_slsk(
                id_do_filtro(x),
                x.icone(),
                x.nome(),
                atual == Some(x),
                v,
                cx,
                n(AcaoNotif::Filtro(Some(x))),
            ));
        }
        Some(linha)
    }

    fn linha_notificacao(&mut self, id: i64, v: &V, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let x = self.notificacoes.pega(id)?;
        let (titulo, texto) = (nu::titulo(x), nu::texto(x));
        let tom = cor_do_tom(Tom::de(&x.tom));
        let icone = Tipo::de(&x.tipo).map_or("bell", Tipo::icone);
        let rotulo = nu::alvo(x).map(|a| a.rotulo());
        let hora = engine::soulseek::cliente::conversa::hora_local(x.atualizada.max(0) as u64, "%H:%M");
        let nova = self.notificacoes.novas.contains(&id);
        let n_id = id as usize;
        let hk = format!("h_notif{id}");
        let h = self.v(&hk, 0.0);
        let fechar = self
            .mini_botao(
                ("notif_x", n_id),
                "x",
                tr!("Dispensar"),
                false,
                v,
                cx,
                n(AcaoNotif::Dispensar(id)),
            )
            .size(px(alvo(30.0)));
        // o leitor de tela diz tudo de uma vez: o que houve, a hora e se é nova
        let mut dito = vec![titulo.clone(), texto.clone(), hora.clone()];
        dito.retain(|s| !s.is_empty());
        if nova {
            dito.insert(0, tr!("Nova").into());
        }
        let abre = rotulo.is_some();
        Some(
            div()
                .id(ElementId::from(("notif", n_id)))
                .w_full()
                .min_h(px(alvo(60.0)))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(t().raio.medium))
                .bg(v.ac_a(0.05 * h + if nova { 0.05 } else { 0.0 }))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .relative()
                        .size(px(36.0))
                        .flex_none()
                        .rounded_full()
                        .bg(hsla(com_alfa(tom, 0.14)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ico(icone, 17.0, crate::acesso_ui::tom(tom)))
                        .when(nova, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(px(0.0))
                                    .right(px(0.0))
                                    .size(px(9.0))
                                    .rounded_full()
                                    .bg(v.ac()),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            tipo(div(), t().tipo.body)
                                .font_weight(peso(if nova { 600.0 } else { 500.0 }))
                                .line_clamp(2)
                                .text_ellipsis()
                                .child(titulo),
                        )
                        .when(!texto.is_empty(), |d| {
                            d.child(
                                tipo(div(), t().tipo.caption)
                                    .text_color(v.fraco())
                                    .line_clamp(2)
                                    .text_ellipsis()
                                    .child(texto),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(2.0))
                        .child(
                            tipo(div(), t().tipo.caption)
                                .font_features(tnum())
                                .text_color(v.tenue())
                                .child(hora),
                        )
                        .children(rotulo.map(|r| {
                            tipo(div(), t().tipo.caption)
                                .text_color(v.ac())
                                .opacity(0.8 + 0.2 * h)
                                .child(r)
                        })),
                )
                .child(fechar)
                .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                    me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .when(abre, |d| {
                    d.cursor_pointer()
                        .botao_a11y(dito.join(". "))
                        .on_click(cx.listener(move |me, _, w, cx| me.executar(&n(AcaoNotif::Abrir(id)), w, cx)))
                }),
        )
    }
}

fn id_do_filtro(x: Tipo) -> &'static str {
    match x {
        Tipo::Musicas => "notif_f_musicas",
        Tipo::Soulseek => "notif_f_soulseek",
        Tipo::Mensagens => "notif_f_mensagens",
        Tipo::Colecao => "notif_f_colecao",
        Tipo::Aparelhos => "notif_f_aparelhos",
        Tipo::Plugins => "notif_f_plugins",
        Tipo::Lancamentos => "notif_f_lancamentos",
        Tipo::App => "notif_f_app",
    }
}
