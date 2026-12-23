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

        // muitas abas: as abertas encolhem (rótulo com "…") até `layout.tab-min` (ícone e umas 6 letras),
        // como num navegador; as que ainda não cabem vão para o menu "»". A medida é a do quadro anterior:
        // a largura da faixa (que ocupa todo o vão) e a de cada aba fixa.
        let visiveis = self.abas_visiveis();
        let escondidas: Vec<usize> = (0..self.abas.lista.len()).filter(|i| !visiveis.contains(i)).collect();
        let mut abas = div()
            .id("abas_faixa")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(4.0))
            .overflow_x_scroll()
            .track_scroll(&self.abas_rolagem);
        for i in visiveis {
            abas = abas.child(self.aba_vista(i, v, window, cx));
        }
        if !escondidas.is_empty() {
            abas = abas.child(self.acao_topo(
                "topo_mais_abas",
                "chevrons-down",
                tr!("Mais abas"),
                escondidas.len(),
                v,
                cx,
                move |me, w, _| me.menu_mais_abas(&escondidas, w),
            ));
        }
        // o vão entre as abas e as ações arrasta a janela
        abas = abas.child(div().flex_1().min_w(px(24.0)).h_full());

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
                tr!("Estatísticas: o que você mais ouviu"),
                0,
                v,
                cx,
                |me, w, cx| me.ir_pela_aba(Tela::Estatisticas, w, cx),
            ))
            .child(self.acao_topo(
                "topo_voce",
                "circle-user-round",
                tr!("Você: ferramentas, Tutorial e Feedback"),
                0,
                v,
                cx,
                |me, w, _| me.menu_voce(w),
            ));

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
        base.max_w(px(if fechavel { t().medida("tab-max") } else { 140.0 }))
            // a aba aberta encolhe até mostrar o ícone, um pedaço do nome e o X; a ativa um pouco mais
            .when(fechavel, |d| d.flex_shrink(1.0).min_w(px(t().medida("tab-min"))))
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

    /// As abas que cabem na faixa (índices em ordem): as fixas sempre; das abertas, as que cabem com
    /// `tab-min`, a ativa sempre entre elas (com as vizinhas mais perto dela).
    fn abas_visiveis(&self) -> Vec<usize> {
        let n = self.abas.lista.len();
        let todas: Vec<usize> = (0..n).collect();
        let faixa = f32::from(self.abas_rolagem.bounds().size.width);
        if faixa <= 0.0 {
            return todas;
        }
        let gap = 4.0;
        let fixas: f32 = (0..FIXAS.len().min(n))
            .filter_map(|i| self.abas_rolagem.bounds_for_item(i))
            .map(|b| f32::from(b.size.width) + gap)
            .sum();
        let por_aba = t().medida("tab-min") + gap;
        // o vão de arrastar (24) fica sempre
        let livre = faixa - fixas - 24.0;
        let abertas = n - FIXAS.len().min(n);
        if (abertas as f32) * por_aba <= livre {
            return todas;
        }
        // com o botão "»" (32 + o vão)
        let cabem = ((livre - 32.0 - gap) / por_aba).floor().max(0.0) as usize;
        let ativa = self.abas.ativa;
        let mut abertas_vis: Vec<usize> = Vec::new();
        if ativa >= FIXAS.len() && cabem > 0 {
            abertas_vis.push(ativa);
        }
        // as vizinhas da ativa, alternando direita e esquerda
        let mut d = 1;
        while abertas_vis.len() < cabem && d < n {
            for j in [ativa as isize + d as isize, ativa as isize - d as isize] {
                if abertas_vis.len() < cabem && j >= FIXAS.len() as isize && (j as usize) < n {
                    abertas_vis.push(j as usize);
                }
            }
            d += 1;
        }
        let mut v: Vec<usize> = (0..FIXAS.len().min(n)).chain(abertas_vis).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// O menu "»": as abas que não couberam na faixa.
    fn menu_mais_abas(&mut self, escondidas: &[usize], window: &Window) {
        let itens: Vec<ItemSuspenso> = escondidas
            .iter()
            .filter_map(|&i| self.abas.lista.get(i).map(|a| (i, a.clone())))
            .map(|(i, a)| {
                let (rotulo, icone) = self.rotulo_da_aba(&a);
                ItemSuspenso::novo(icone, rotulo, Acao::Aba(AcaoAba::Ativar(i)))
            })
            .collect();
        let largura = 240.0;
        let b = self.abas_rolagem.bounds();
        let x = (f32::from(b.origin.x + b.size.width) - largura)
            .min(f32::from(window.viewport_size().width) - largura - t().medida("menu-margin"));
        self.abrir_suspenso(itens, x, 40.0, largura);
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
            ItemSuspenso::novo(
                "inbox",
                tr!("Trazer do Spotify"),
                Acao::Spotify(crate::spotify_ui::AcaoSpotify::Abrir),
            ),
            ItemSuspenso::novo(
                "link",
                tr!("Trazer do YouTube"),
                Acao::Spotify(crate::spotify_ui::AcaoSpotify::AbrirYouTube(None)),
            ),
            ItemSuspenso::novo("scan-search", tr!("Verificador"), Acao::Ir(Tela::Verificador)),
            ItemSuspenso::novo("plug", tr!("Plugins"), Acao::Ir(Tela::Plugins)),
            ItemSuspenso::novo("copy-check", tr!("Repetidas"), Acao::Ir(Tela::Repetidas)),
            ItemSuspenso::novo("shield-check", tr!("Verificações"), Acao::Ir(Tela::Verificacoes)),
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
