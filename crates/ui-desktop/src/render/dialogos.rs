//! A moldura dos diálogos, o menu suspenso e as peças que todo diálogo usa (campo, botões, rodapé, erro).

use crate::dialogos::Dialogo;
use crate::dialogos::Recado;
use crate::render::*;
use crate::telas::playlists::AcaoLista;
use crate::telas::playlists::desenho::l;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Estilo {
    Primario,
    Secundario,
    Perigo,
}

const ITEM_SUSPENSO: f32 = 32.0;

impl Casca {
    pub(crate) fn suspenso_vista(&mut self, ds: &mut Desenho, largura: f32, altura: f32) -> Option<AnyElement> {
        let v = ds.v;
        let k = self.v("suspenso", 0.0).clamp(0.0, 1.0);
        if self.dialogos.suspenso_fechando && k <= 0.01 {
            self.dialogos.suspenso = None;
            self.dialogos.suspenso_fechando = false;
        }
        let s = self.dialogos.suspenso.as_ref()?;
        let itens = s.itens.clone();
        let w = s.largura;
        let seps = itens.iter().filter(|i| i.separador_antes).count() as f32;
        let secoes = itens.iter().filter(|i| i.secao.is_some()).count() as f32;
        let alto_total = itens.len() as f32 * alvo(ITEM_SUSPENSO) + seps * 9.0 + secoes * 24.0 + 12.0;
        let alto = alto_total.min(altura - 24.0);
        let x =
            s.x.min(largura - w - t().medida("menu-margin"))
                .max(t().medida("menu-margin"));
        // abre para baixo do ponto; sem espaço, para cima; e nunca sai da janela (com a altura limitada à
        // janela, o que sobrar rola dentro do menu)
        let margem = t().medida("menu-margin");
        let y = if s.y + alto > altura - margem { s.y - alto } else { s.y };
        let y = y.min(altura - alto - margem).max(margem);
        let mut caixa = div()
            .id("suspenso")
            .track_focus(&self.acesso.foco_menu)
            .role(Role::Menu)
            .absolute()
            .left(px(x))
            .top(px(y - 4.0 * (1.0 - k)))
            .w(px(w))
            .max_h(px(alto))
            .overflow_y_scroll()
            .p(px(6.0))
            .rounded(px(t().raio.medium + 2.0))
            .bg(hsla(v.p.surface_overlay))
            .border_1()
            .border_color(v.borda())
            .shadow(sombra(4, self.escuro()))
            .opacity(k)
            .flex()
            .flex_col()
            .occlude();
        for (i, it) in itens.into_iter().enumerate() {
            if it.separador_antes && i > 0 {
                caixa = caixa.child(
                    div()
                        .h(px(1.0))
                        .my(px(4.0))
                        .flex_none()
                        .bg(hsla(com_alfa(v.p.outline, 0.6))),
                );
            }
            if let Some(titulo) = it.secao {
                caixa = caixa.child(
                    tipo(div(), t().tipo.micro)
                        .h(px(24.0))
                        .flex_none()
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .text_color(v.tenue())
                        .child(div().min_w_0().truncate().child(titulo)),
                );
            }
            let chave = format!("hs{i}");
            let h = self.v(&chave, 0.0);
            let cor = if it.perigo {
                crate::acesso_ui::tom(t().tom_erro)
            } else if h > 0.5 {
                v.ac()
            } else {
                v.fraco()
            };
            let fundo = if it.perigo {
                hsla(com_alfa(t().tom_erro, 0.12 * h))
            } else {
                v.ac_a(0.12 * h)
            };
            let acao = it.acao.clone();
            caixa = caixa.child(
                tipo(div(), t().tipo.callout)
                    .id(("suspenso_item", i))
                    .com_papel(
                        if it.marcado {
                            Role::MenuItemCheckBox
                        } else {
                            Role::MenuItem
                        },
                        it.rotulo.clone(),
                    )
                    .when(it.marcado, |d| d.aria_toggled(Toggled::True))
                    .h(px(alvo(ITEM_SUSPENSO)))
                    .flex_none()
                    .px(px(10.0))
                    .rounded(px(t().raio.small))
                    .bg(fundo)
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .text_color(if it.perigo {
                        crate::acesso_ui::tom(t().tom_erro)
                    } else {
                        v.texto()
                    })
                    .child(ico(it.icone, 15.0, cor))
                    .child(div().flex_1().min_w_0().truncate().child(it.rotulo.clone()))
                    .when(it.marcado, |d| d.child(ico("check", 14.0, v.ac())))
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        me.fechar_suspenso();
                        me.executar(&acao, w, cx);
                    })),
            );
        }
        Some(
            div()
                .id("suspenso_fundo")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    ds.cx.ouvir(|me, e: &MouseDownEvent, _, cx| {
                        me.fechar_suspenso();
                        // num diálogo, o clique que fecha o menu não aciona também o que está embaixo
                        if me.dialogos.dialogo.is_some() && e.position.y >= me.altura_barra_titulo() {
                            cx.stop_propagation();
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    ds.cx.ouvir(|me, _, _, cx| {
                        me.fechar_suspenso();
                        cx.notify();
                    }),
                )
                .child(caixa)
                .into_any_element(),
        )
    }

    pub(crate) fn botao_dialogo(
        &mut self,
        id: &'static str,
        rotulo: &str,
        estilo: Estilo,
        ds: &mut Desenho,
        acao: Acao,
    ) -> Stateful<Div> {
        let v = ds.v;
        let h = self.v(&format!("h_{id}"), 0.0);
        let pr = self.v(&format!("p_{id}"), 1.0);
        let base = match estilo {
            Estilo::Primario => v.acento,
            Estilo::Perigo => t().tom_erro,
            Estilo::Secundario => v.p.surface_raised,
        };
        let (fundo, frente) = match estilo {
            Estilo::Secundario => (
                hsla(cor::misturar(base, v.acento, 0.08 * h + (1.0 - pr) * 1.5)),
                v.texto(),
            ),
            _ => {
                let sobre = cor::sobre(base);
                (
                    hsla(cor::misturar(base, sobre, 0.10 * h + (1.0 - pr) * 1.2)),
                    V::h(sobre),
                )
            }
        };
        let mut d = tipo(div(), t().tipo.callout)
            .id(id)
            .h(px(alvo(36.0)))
            .min_w(px(96.0))
            .max_w_full()
            .flex_none()
            .px(px(16.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .justify_center()
            .bg(fundo)
            .text_color(frente)
            .font_weight(peso(600.0))
            .cursor_pointer()
            .child(div().min_w_0().truncate().child(rotulo.to_owned()));
        d = match estilo {
            Estilo::Secundario => d.border_1().border_color(v.borda()),
            _ => d.shadow(vec![
                BoxShadow::new(px(0.0), px(4.0 + 3.0 * h), hsla(com_alfa(base, 0.30 + 0.12 * h)))
                    .blur_radius(px(14.0 + 6.0 * h)),
            ]),
        };
        d.on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
            me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
            cx.notify();
        }))
        .on_mouse_down(
            MouseButton::Left,
            ds.cx.ouvir(move |me, _, _, cx| {
                me.alvo(&format!("p_{id}"), "snappy", 0.96);
                cx.notify();
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            ds.cx.ouvir(move |me, _, _, cx| {
                me.alvo(&format!("p_{id}"), "snappy", 1.0);
                cx.notify();
            }),
        )
        .on_click(ds.cx.ouvir(move |me, _, w, cx| me.executar(&acao, w, cx)))
    }

    pub(crate) fn campo(
        &self,
        ent: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
        largura: Option<f32>,
        v: &V,
    ) -> Div {
        self.campo_com(ent, largura, false, v)
    }

    /// `secreto`: o campo ganha o olho para mostrar ou esconder o que foi digitado.
    pub(crate) fn campo_com(
        &self,
        ent: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
        largura: Option<f32>,
        secreto: bool,
        v: &V,
    ) -> Div {
        let entrada = Entrada::nova(ent, v).secreto(secreto);
        let d = div()
            .h(px(36.0))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .items_center()
            .child(div().flex_1().min_w_0().child(entrada));
        match largura {
            Some(w) => d.w(px(w)).flex_none(),
            None => d.flex_1().min_w_0(),
        }
    }

    /// A faixa de cima que é do sistema (arrastar, minimizar, fechar); zero com a barra do Windows.
    fn altura_barra_titulo(&self) -> Pixels {
        if self.barra_sistema {
            px(0.0)
        } else {
            gpui_kit::component::TITLE_BAR_HEIGHT
        }
    }

    /// O clique que já estava a caminho quando o diálogo apareceu (ou que chega com ele saindo) para aqui.
    fn aperto_no_dialogo(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let agora = cx.background_executor().now();
        if !self.dialogos.guarda.apertou(e.click_count, agora) || self.dialogos.dialogo_fechando {
            cx.stop_propagation();
        }
    }

    pub(crate) fn dialogo_vista(&mut self, ds: &mut Desenho, largura: f32, altura: f32) -> Option<AnyElement> {
        let v = ds.v;
        let k = self.v("dialogo", 0.0).clamp(0.0, 1.0);
        if self.dialogos.dialogo_fechando && k <= 0.01 {
            self.dialogos.dialogo = None;
            self.dialogos.dialogo_fechando = false;
        }
        let (variante, _) = self.dialogos.dialogo.as_ref()?.regra();
        self.dialogos.guarda.quadro(variante, ds.cx.background_executor().now());
        let corpo: (f32, Div) = match self.dialogos.dialogo.as_ref()? {
            Dialogo::Nome { titulo, botao, .. } => {
                let (titulo, botao) = (titulo.clone(), botao.clone());
                (440.0, self.dialogo_nome(&titulo, &botao, ds))
            }
            Dialogo::Confirmar {
                titulo, texto, botao, ..
            } => {
                let (a, b, c) = (titulo.clone(), texto.clone(), botao.clone());
                (440.0, self.dialogo_confirmar(&a, &b, &c, ds))
            }
            Dialogo::PlanoDownloads => (560.0, self.dialogo_plano_downloads(ds)),
            Dialogo::Nomes => (640.0, self.dialogo_nomes(ds)),
            Dialogo::Editar => (720.0, self.dialogo_editar(ds, altura)),
            Dialogo::Imagens => (660.0, div().child(self.dialogo_imagens(ds, altura))),
            Dialogo::Fazer {
                icone,
                titulo,
                texto,
                botao,
                ..
            } => {
                let (i, a, b, c) = (*icone, titulo.clone(), texto.clone(), botao.clone());
                (460.0, self.dialogo_pergunta(i, i == "trash-2", &a, &b, &c, ds))
            }
            Dialogo::Faltando {
                nome,
                achadas,
                faltando,
            } => {
                let (n, a, f) = (nome.clone(), *achadas, faltando.clone());
                (480.0, self.dialogo_faltando(&n, a, &f, ds))
            }
            Dialogo::Faltam { .. } => (520.0, self.dialogo_faltam(ds)),
            Dialogo::Regras(_) => (760.0, self.dialogo_regras(ds, altura)),
            Dialogo::Servicos => (640.0, self.dialogo_servicos(ds, altura)),
            Dialogo::ItemDeLista(l) => (480.0, self.dialogo_item_lista(*l, ds)),
            Dialogo::Atalho(i) => (480.0, self.dialogo_atalho(*i, ds)),
            Dialogo::Lastfm => (520.0, self.dialogo_lastfm(ds)),
            Dialogo::LastfmEspera => (460.0, self.dialogo_lastfm_espera(ds)),
            Dialogo::ListenBrainz => (520.0, self.dialogo_listenbrainz(ds)),
            Dialogo::Discord => (520.0, self.dialogo_discord(ds)),
            Dialogo::Soulseek => (500.0, self.dialogo_soulseek(ds)),
            Dialogo::RedeSoulseek => (560.0, self.dialogo_rede_slsk(ds)),
            Dialogo::Substitutas(_) => (640.0, self.dialogo_substitutas(ds, altura)),
            Dialogo::Escolha(_) => (560.0, self.dialogo_escolha(ds, altura)),
            Dialogo::Relato => (680.0, self.dialogo_relato(ds, altura)),
            Dialogo::Queda => (520.0, self.dialogo_queda(ds)),
            Dialogo::Ajuda(q) => (540.0, self.dialogo_ajuda(*q, ds, altura)),
            Dialogo::Atalhos => (720.0, self.dialogo_atalhos(ds, altura)),
            Dialogo::FichaNavegador => (560.0, self.dialogo_ficha_navegador(ds)),
            Dialogo::Saida => (680.0, self.dialogo_saida(ds, altura)),
            Dialogo::PlaylistGrande { link, nome, n, youtube } => {
                let (l, nome, n, y) = (link.clone(), nome.clone(), *n, *youtube);
                (500.0, self.dialogo_playlist_grande(&l, &nome, n, y, ds))
            }
        };
        let (w, conteudo) = corpo;
        let geracao = self.dialogos.guarda.geracao;
        let passou = self.dialogos.inteiro.clone();
        let inteiro = passou.get() == Some(geracao);
        let caixa = Rc::new(std::cell::Cell::new(0.0));
        let pe = caixa.clone();
        let w = w.min(largura - 48.0);
        let escuro = self.escuro();
        let topo = self.altura_barra_titulo();
        let cartao = div()
            .id("dialogo")
            .track_focus(&self.acesso.foco_dialogo)
            .role(Role::Dialog)
            .w(px(w))
            .max_h(px(altura - 64.0))
            // coluna: o conteúdo encolhe até caber; num diálogo com corpo rolável (`flex_shrink` +
            // `min_h_0`), só o corpo encolhe, e o título e os botões ficam dentro do cartão
            .flex()
            .flex_col()
            .mt(px(10.0 * (1.0 - k)))
            .opacity(k)
            .p(px(24.0))
            .rounded(px(t().raio.large))
            .bg(hsla(v.p.surface_overlay))
            .border_1()
            .border_color(v.borda())
            .shadow(sombra(4, escuro))
            .occlude()
            // antes de qualquer peça do diálogo
            .capture_any_mouse_down(ds.cx.ouvir(Self::aperto_no_dialogo))
            // registro-direto: só não deixa o clique passar para o que está embaixo
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // sem corpo rolável próprio, o diálogo inteiro rola dentro do cartão (nada passa da borda)
            .child(
                div()
                    .id("dialogo_rolagem")
                    // o recorte da rolagem entra no recuo do cartão: listas com margem negativa (para o
                    // realce do hover) não perdem a borda
                    .mx(px(-t().esp("x3")))
                    .px(px(t().esp("x3")))
                    .min_h_0()
                    .flex_shrink(1.0)
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .child(
                        conteudo
                            .relative()
                            .map(|d| {
                                if inteiro {
                                    d.flex_none()
                                } else {
                                    d.min_h_0().flex_shrink(1.0)
                                }
                            })
                            .child(
                                canvas(move |b, _, _| caixa.set(f32::from(b.bottom())), |_, _, _, _| {})
                                    .absolute()
                                    .inset_0(),
                            )
                            .child(
                                canvas(
                                    move |b, w, _| {
                                        if !inteiro && f32::from(b.top()) > pe.get() + 1.0 {
                                            passou.set(Some(geracao));
                                            w.request_animation_frame();
                                        }
                                    },
                                    |_, _, _, _| {},
                                )
                                .flex_none()
                                .w_full()
                                .h(px(0.0)),
                            ),
                    ),
            );
        Some(
            div()
                .id(gpui_kit::ElementId::Integer(self.dialogos.guarda.geracao))
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(gpui_kit::black().opacity((if escuro { 0.62 } else { 0.28 }) * k))
                .flex()
                .items_center()
                .justify_center()
                // a barra de título: nada nela se aciona, mas a janela continua se arrastando (o bloqueio que
                // deixa passar a rolagem também deixa o sistema achar a área de arrastar embaixo)
                .child(
                    div()
                        .id("dialogo_barra")
                        .absolute()
                        .top_0()
                        .left_0()
                        // os botões da janela ficam livres
                        .right(gpui_kit::component::TITLE_BAR_HEIGHT * 3.0)
                        .h(topo)
                        .block_mouse_except_scroll(),
                )
                .child(
                    div()
                        .id("dialogo_fundo")
                        .absolute()
                        .top(topo)
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .occlude()
                        .capture_any_mouse_down(ds.cx.ouvir(Self::aperto_no_dialogo))
                        .on_mouse_down(
                            MouseButton::Left,
                            ds.cx
                                .ouvir(|me, e: &MouseDownEvent, _, _| me.dialogos.guarda.apertou_fora(e.position)),
                        )
                        .on_mouse_move(
                            ds.cx
                                .ouvir(|me, e: &MouseMoveEvent, _, _| me.dialogos.guarda.moveu_fora(e.position)),
                        )
                        .on_mouse_up(
                            MouseButton::Left,
                            ds.cx.ouvir(|me, e: &MouseUpEvent, w, cx| {
                                let clicou = me.dialogos.guarda.soltou_fora(e.position);
                                if clicou && me.dialogos.dialogo.as_ref().is_some_and(|d| d.regra().1) {
                                    me.fechar_dialogo(w, cx);
                                    cx.notify();
                                }
                            }),
                        ),
                )
                .child(cartao)
                .into_any_element(),
        )
    }

    pub(crate) fn rodape(&mut self, botao: &str, estilo: Estilo, dicas: bool, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            ds,
            l(AcaoLista::Fechar),
        );
        let ok = self.botao_dialogo("dlg_ok", botao, estilo, ds, l(AcaoLista::Confirmar));
        // as dicas de teclado só cabem nos diálogos largos
        let dicas_el = if dicas {
            div()
                .flex()
                .gap(px(6.0))
                .items_center()
                .text_color(v.tenue())
                .child(Self::kbd(tr!("Enter"), v))
                .child(tipo(div(), t().tipo.caption).child("confirma"))
                .child(div().w(px(6.0)))
                .child(Self::kbd(tr!("Esc"), v))
                .child(tipo(div(), t().tipo.caption).child("cancela"))
        } else {
            div()
        };
        div()
            .mt(px(22.0))
            .flex()
            .items_center()
            .justify_between()
            .child(dicas_el)
            .child(div().flex().flex_wrap().gap(px(10.0)).child(cancelar).child(ok))
    }

    pub(crate) fn linha_erro(&self) -> Option<Div> {
        self.dialogos
            .recado
            .clone()
            .map(|(Recado::Andamento(e) | Recado::Erro(e))| {
                tipo(div(), t().tipo.callout)
                    .mt(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(crate::acesso_ui::tom(t().tom_erro))
                    .child(ico("circle-alert", 14.0, crate::acesso_ui::tom(t().tom_erro)))
                    // numa linha estreita (ou num idioma comprido) a mensagem quebra em vez de ser cortada
                    .child(div().flex_1().min_w_0().child(e))
            })
    }

    fn dialogo_confirmar(&mut self, titulo: &str, texto: &str, botao: &str, ds: &mut Desenho) -> Div {
        self.dialogo_pergunta("trash-2", true, titulo, texto, botao, ds)
    }

    fn dialogo_pergunta(
        &mut self,
        icone: &'static str,
        perigo: bool,
        titulo: &str,
        texto: &str,
        botao: &str,
        ds: &mut Desenho,
    ) -> Div {
        let v = ds.v;
        let (estilo, tom) = if perigo {
            (Estilo::Perigo, t().tom_erro)
        } else {
            (Estilo::Primario, v.acento)
        };
        let rodape = self.rodape(botao, estilo, false, ds);
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .gap(px(16.0))
                    .child(
                        div()
                            .size(px(44.0))
                            .flex_none()
                            .rounded_full()
                            .bg(hsla(com_alfa(tom, 0.14)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ico(icone, 20.0, hsla(tom))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(tipo(div(), t().tipo.headline).child(titulo.to_owned()))
                            .child(tipo(div(), t().tipo.body).text_color(v.fraco()).child(texto.to_owned())),
                    ),
            )
            .child(rodape)
    }
}
