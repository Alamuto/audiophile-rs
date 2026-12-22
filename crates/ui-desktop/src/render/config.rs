//! Tela de configurações (R2.7): seções à esquerda, cartões à direita, busca que atravessa tudo.

use super::playlists::Estilo;
use super::*;
use crate::config_ui::{AMOSTRAS, ATALHOS, AcaoConfig, Ajuste, Chave, Lista, Secao, TAMANHOS, atalho};
use crate::listas::AcaoLista;

fn c(a: AcaoConfig) -> Acao {
    Acao::Config(a)
}

/// Uma opção da tela: título e explicação (a busca procura nos dois) e o elemento desenhado.
pub(super) struct Linha {
    pub(super) titulo: String,
    pub(super) sub: String,
    pub(super) el: AnyElement,
}

/// Um cartão de opções.
pub(super) struct Bloco {
    pub(super) titulo: &'static str,
    pub(super) linhas: Vec<Linha>,
}

const ALTURA_NAV: f32 = 40.0;
const PASSO_NAV: f32 = 44.0;

impl Casca {
    pub(super) fn tela_config(&mut self, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        if self.rolar_config_fim > 0 {
            self.rolar_config_fim -= 1;
            let max = self.config_rolagem.max_offset().y;
            self.config_rolagem.set_offset(point(px(0.0), -max));
            cx.notify();
        }
        // o tutorial trouxe a pessoa até aqui: rola até o botão dele, depois de o conteúdo novo assentar
        if self.guia.rolar {
            let (caixa, area) = (self.guia.caixa.get(), self.config_rolagem.bounds());
            if let Some(b) = caixa
                && self.v("secao_cfg", 1.0) > 0.98
            {
                let fora = f32::from(b.origin.y) - (f32::from(area.origin.y) + f32::from(area.size.height) * 0.4);
                let y = f32::from(self.config_rolagem.offset().y) - fora;
                let max = f32::from(self.config_rolagem.max_offset().y);
                self.config_rolagem.set_offset(point(px(0.0), px(y.clamp(-max, 0.0))));
                self.guia.rolar = false;
            }
            cx.notify();
        }
        let consulta = crate::listas::dobrar_busca(&self.busca_config.read(cx).value());
        let k = self.v("secao_cfg", 1.0).clamp(0.0, 1.0);

        // conteúdo: a seção escolhida, ou o que casa com a busca em todas
        let mut corpo = div().flex().flex_col().gap(px(18.0)).pb(px(48.0));
        if consulta.is_empty() {
            let s = self.secao_config;
            corpo = corpo.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .pb(px(4.0))
                    .child(tipo(div(), t().tipo.title2).child(s.nome()))
                    .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(s.resumo())),
            );
            for (i, b) in self.blocos(s, v, cx).into_iter().enumerate() {
                let e = suave(i.min(6) as f32 * 0.08, 0.6 + i.min(6) as f32 * 0.08, k);
                corpo = corpo.child(self.cartao_cfg(b, v).opacity(e).mt(px(12.0 * (1.0 - e))));
            }
        } else {
            let palavras: Vec<&str> = consulta.split_whitespace().collect();
            let mut achou = 0;
            for s in Secao::TODAS {
                for mut b in self.blocos(s, v, cx) {
                    let tb = crate::listas::dobrar_busca(&format!("{} {}", s.nome(), b.titulo));
                    b.linhas.retain(|l| {
                        let t = format!(
                            "{tb} {}",
                            crate::listas::dobrar_busca(&format!("{} {}", l.titulo, l.sub))
                        );
                        palavras.iter().all(|p| t.contains(p))
                    });
                    if !b.linhas.is_empty() {
                        achou += b.linhas.len();
                        corpo = corpo.child(tipo(div(), t().tipo.micro).text_color(v.tenue()).child(format!(
                            "{} · {}",
                            s.nome().to_uppercase(),
                            b.titulo.to_uppercase()
                        )));
                        corpo = corpo.child(self.cartao_cfg(Bloco { titulo: "", ..b }, v));
                    }
                }
            }
            if achou == 0 {
                corpo = corpo.child(
                    div()
                        .pt(px(80.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .size(px(56.0))
                                .rounded_full()
                                .bg(v.ac_a(0.10))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(ico("search-x", 22.0, v.ac())),
                        )
                        .child(tipo(div(), t().tipo.headline).child(tr!("Nenhuma configuração com isso")))
                        .child(
                            tipo(div(), t().tipo.callout)
                                .text_color(v.fraco())
                                .child(tr!("Tente outra palavra: tema, pasta, equalizador, atalho…")),
                        ),
                );
            }
        }

        let busca = div()
            .w(px(260.0))
            .flex_shrink(1.0)
            .min_w(px(t().medida("label-min")))
            .h(px(36.0))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(ico("search", 15.0, v.tenue()))
            .child(
                div().flex_1().min_w_0().child(
                    gpui_kit::component::input::Input::new(&self.busca_config)
                        .appearance(false)
                        .bordered(false)
                        .cleanable(true),
                ),
            );
        let cabeca = div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap(px(16.0))
            .child(div().flex_1().min_w(px(t().medida("label-min"))).child(Self::cabecalho(
                tr!("Configurações"),
                tr!("Tudo aqui vale na hora e fica salvo."),
                v,
            )))
            .child(busca);

        let conteudo = div()
            .id("cfg_conteudo")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.config_rolagem)
            .pr(px(8.0))
            .child(div().max_w(px(760.0)).child(corpo));

        div()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(Self::entrar(cabeca, 0, p))
            .child(Self::entrar(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(28.0))
                    .child(
                        // a lista rola sozinha numa janela baixa: os itens nunca encolhem, então o destaque
                        // (PASSO_NAV por item) fica sempre em cima do item certo
                        div()
                            .id("nav_cfg_rolagem")
                            .flex_none()
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.nav_cfg_rolagem)
                            .child(self.nav_config(!consulta.is_empty(), v, cx)),
                    )
                    .child(conteudo),
                1,
                p,
            ))
    }

    /// Lista das seções, com a pílula do escolhido deslizando em mola.
    fn nav_config(&mut self, buscando: bool, v: &V, cx: &mut Context<Self>) -> Div {
        let i_sel = Secao::TODAS.iter().position(|s| *s == self.secao_config).unwrap_or(0) as f32;
        // seção nova fora da parte visível da lista: rola até ela (só quando muda; rolar à mão continua livre)
        if self.nav_cfg_vista != Some(i_sel as usize) {
            let area = f32::from(self.nav_cfg_rolagem.bounds().size.height);
            if area > 0.0 {
                self.nav_cfg_vista = Some(i_sel as usize);
                let y = -f32::from(self.nav_cfg_rolagem.offset().y);
                let (topo, fim) = (PASSO_NAV * i_sel, PASSO_NAV * i_sel + ALTURA_NAV);
                let novo = if topo < y {
                    topo
                } else if fim > y + area {
                    fim - area
                } else {
                    y
                };
                self.nav_cfg_rolagem.set_offset(point(px(0.0), px(-novo)));
            }
        }
        self.alvo("nav_cfg", "smooth", i_sel);
        let y = self.v("nav_cfg", i_sel);
        let mut nav = div()
            .relative()
            .w(px(208.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(PASSO_NAV - ALTURA_NAV))
            .opacity(if buscando { 0.45 } else { 1.0 })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(PASSO_NAV * y))
                    .h(px(ALTURA_NAV))
                    .rounded(px(t().raio.medium))
                    .bg(v.ac_a(0.14))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(10.0))
                            .w(px(3.0))
                            .h(px(ALTURA_NAV - 20.0))
                            .rounded_full()
                            .bg(v.ac()),
                    ),
            );
        for (i, s) in Secao::TODAS.into_iter().enumerate() {
            let sel = s == self.secao_config && !buscando;
            let hk = format!("h_nav_cfg{i}");
            let h = self.v(&hk, 0.0);
            nav = nav.child(
                tipo(div(), t().tipo.callout)
                    .id(("nav_cfg", i))
                    .relative()
                    .flex_none()
                    .h(px(ALTURA_NAV))
                    .px(px(14.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(com_alfa(v.p.text, if sel { 0.0 } else { 0.05 * h })))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .text_color(if sel { v.texto() } else { v.fraco() })
                    .font_weight(peso(if sel { 620.0 } else { 520.0 }))
                    .child(ico(s.icone(), 16.0, if sel { v.ac() } else { v.tenue() }))
                    .child(div().min_w_0().truncate().child(s.nome()))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&format!("h_nav_cfg{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        // escolher uma seção limpa a busca
                        me.busca_config.update(cx, |b, cx| b.set_value("", w, cx));
                        me.executar(&c(AcaoConfig::Secao(s)), w, cx);
                    })),
            );
        }
        nav
    }

    fn cartao_cfg(&mut self, b: Bloco, v: &V) -> Div {
        let n = b.linhas.len();
        let mut d = div()
            .w_full()
            .p(px(6.0))
            .rounded(px(t().raio.large))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
            .flex()
            .flex_col();
        if !b.titulo.is_empty() {
            d = d.child(
                tipo(div(), t().tipo.micro)
                    .px(px(14.0))
                    .pt(px(10.0))
                    .pb(px(4.0))
                    .text_color(v.tenue())
                    .child(b.titulo.to_uppercase()),
            );
        }
        for (i, l) in b.linhas.into_iter().enumerate() {
            d = d.child(l.el);
            if i + 1 < n {
                d = d.child(div().mx(px(14.0)).h(px(1.0)).bg(hsla(com_alfa(v.p.outline, 0.35))));
            }
        }
        d
    }

    // ------------------------------------------------------------------ linhas

    /// Linha genérica: ícone, título, explicação e um controle à direita. Com `acao`, a linha toda clica.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn linha_cfg(
        &mut self,
        id: &'static str,
        icone: &'static str,
        titulo: &str,
        sub: &str,
        controle: Option<AnyElement>,
        acao: Option<Acao>,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Linha {
        let h = self.v(&format!("h_{id}"), 0.0);
        let clicavel = acao.is_some();
        // retorno R9, item 23: linhas mais calmas: ícone sem caixa colorida e a explicação numa linha só,
        // inteira quando o mouse passa por cima
        let el = div()
            .id(id)
            .min_h(px(50.0))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, if clicavel { 0.045 * h } else { 0.0 })))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.0))
            .when(clicavel, |d| d.cursor_pointer())
            .child(
                div()
                    .size(px(28.0))
                    .flex_none()
                    .rounded(px(8.0))
                    .bg(v.ac_a(0.08 * h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(icone, 16.0, if h > 0.5 { v.ac() } else { v.fraco() })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(t().medida("label-min")))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        tipo(div(), t().tipo.body)
                            .font_weight(peso(560.0))
                            .child(titulo.to_owned()),
                    )
                    .when(!sub.is_empty(), |d| {
                        // até duas linhas; inteira quando o mouse passa por cima
                        d.child(
                            tipo(div(), t().tipo.caption)
                                .text_color(v.tenue())
                                .when(h < 0.5, |d| d.line_clamp(2))
                                .child(sub.to_owned()),
                        )
                    }),
            )
            // o controle nunca passa da linha: desce para baixo do rótulo e, se ainda não couber, encolhe
            .when_some(controle, |d, e| d.child(div().flex_none().max_w_full().child(e)))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .when_some(acao, |d, a| {
                d.on_click(cx.listener(move |me, _, w, cx| me.executar(&a, w, cx)))
            })
            .into_any_element();
        Linha {
            titulo: titulo.to_owned(),
            sub: sub.to_owned(),
            el,
        }
    }

    /// Opção liga/desliga.
    #[allow(clippy::too_many_arguments)]
    fn op_cfg(
        &mut self,
        id: &'static str,
        icone: &'static str,
        titulo: &str,
        sub: &str,
        k: Chave,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Linha {
        let ligado = k.ler(&self.motor.config());
        let sw = self.chave_liga(id, ligado, true, v).into_any_element();
        self.linha_cfg(
            id,
            icone,
            titulo,
            sub,
            Some(sw),
            Some(c(AcaoConfig::Alternar(k))),
            v,
            cx,
        )
    }

    /// Linha que embrulha uma opção já desenhada (serviços, Windows).
    fn embrulhar(el: Stateful<Div>, titulo: &str, sub: &str) -> Linha {
        Linha {
            titulo: titulo.to_owned(),
            sub: sub.to_owned(),
            el: el.into_any_element(),
        }
    }

    // ------------------------------------------------------------------ controles

    /// Deslizador horizontal com o valor escrito à direita. A roda do mouse anda um passo.
    fn deslizador(
        &mut self,
        id: &'static str,
        aj: Ajuste,
        largura: f32,
        habilitado: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let valor = self.valor_ajuste(aj);
        let alvo = aj.fracao(valor);
        let chave = format!("aj_{aj:?}");
        if self.arrastando_ajuste != Some(aj) {
            self.alvo(&chave, "snappy", alvo);
        }
        let f = if self.arrastando_ajuste == Some(aj) {
            alvo
        } else {
            self.v(&chave, alvo).clamp(0.0, 1.0)
        };
        let hk = format!("h_{id}");
        let h = self
            .v(&hk, 0.0)
            .max(if self.arrastando_ajuste == Some(aj) { 1.0 } else { 0.0 });
        let b = self.ajuste_bounds.entry(aj).or_default().clone();
        let cor_trilho = if habilitado { v.acento } else { v.p.text_muted };
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(16.0))
            .opacity(if habilitado { 1.0 } else { 0.5 })
            .child(
                div()
                    .id(id)
                    .relative()
                    .flex_1()
                    .min_w(px(largura))
                    .h(px(22.0))
                    .cursor_pointer()
                    .child(
                        canvas(move |bb, _, _| b.set(bb), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(11.0 - (2.0 + h)))
                            .h(px(4.0 + 2.0 * h))
                            .rounded_full()
                            .bg(hsla(com_alfa(v.p.text, 0.12)))
                            .child(div().h_full().w(relative(f)).rounded_full().bg(hsla(cor_trilho))),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(f))
                            .top(px(11.0 - 8.0 - 1.5 * h))
                            .ml(px(-8.0 - 1.5 * h))
                            .size(px(16.0 + 3.0 * h))
                            .rounded_full()
                            .bg(hsla(v.p.text))
                            .shadow(sombra(2, self.escuro())),
                    )
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .when(habilitado, |d| {
                        d.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |me, ev: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                me.arrastando_ajuste = Some(aj);
                                if let Some(b) = me.ajuste_bounds.get(&aj).map(|b| b.get()) {
                                    let f = crate::render::fracao_ajuste(aj, &b, ev.position);
                                    me.ajustar(aj, f);
                                }
                                cx.notify();
                            }),
                        )
                        .on_scroll(cx.listener(
                            move |me, ev: &gpui_kit::ScrollEvent, w, cx| {
                                let d = f32::from(ev.delta.pixel_delta(px(20.0)).y);
                                if d != 0.0 {
                                    cx.stop_propagation();
                                    me.executar(&c(AcaoConfig::Passo(aj, if d > 0.0 { 1 } else { -1 })), w, cx);
                                }
                            },
                        ))
                    }),
            )
            .child(
                tipo(div(), t().tipo.callout)
                    .w(px(64.0))
                    .text_right()
                    .font_features(tnum())
                    .text_color(v.fraco())
                    .child(aj.texto(valor)),
            )
    }

    /// O equalizador paramétrico: o gráfico (20 Hz a 20 kHz, escala log) com a curva somada e um ponto
    /// por filtro, e embaixo os números do filtro escolhido.
    fn editor_eq(&mut self, ligado: bool, v: &V, cx: &mut Context<Self>) -> Div {
        use crate::config_ui::{AcaoEq, CampoEq, eq_curva, eq_faixa, eq_x, eq_y, texto_hz};
        const ALTURA: f32 = 210.0;
        let l = self.filtros_na_tela();
        let n = l.len();
        let sel = self.eq_sel.min(n.saturating_sub(1));
        let curva = eq_curva(&l, 240);
        let r = match self.eq_arrasto {
            Some((_, r)) => r,
            None => eq_faixa(
                curva
                    .iter()
                    .chain(l.iter().map(|f| &f.ganho))
                    .fold(0.0, |m, g| m.max(g.abs())),
            ),
        };
        let cor = if ligado { v.acento } else { v.p.text_muted };
        let linha = hsla(com_alfa(v.p.text, 0.07));
        let linha_zero = hsla(com_alfa(v.p.text, 0.22));
        let mut grafico = div()
            .id("eq_grafico")
            .relative()
            .h(px(ALTURA))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, 0.03)))
            .border_1()
            .border_color(v.borda())
            .cursor_crosshair();
        // grade: oitavas e dB
        for (i, rot) in crate::config_ui::BANDAS.iter().enumerate() {
            let x = eq_x(core_audio::dsp::BANDAS[i]);
            grafico = grafico
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(relative(x))
                        .w(px(1.0))
                        .bg(linha),
                )
                .child(
                    tipo(div(), t().tipo.micro)
                        .absolute()
                        .bottom(px(4.0))
                        .left(relative(x))
                        .ml(px(4.0))
                        .text_color(v.tenue())
                        .child(*rot),
                );
        }
        let passo_db = if r > 12.0 { 6.0 } else { 3.0 };
        let mut d = -r + passo_db;
        while d < r - 0.1 {
            let y = eq_y(d, r);
            grafico = grafico.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(relative(y))
                    .h(px(1.0))
                    .bg(if d.abs() < 0.01 { linha_zero } else { linha }),
            );
            if d.abs() > 0.01 && (d / 6.0).fract().abs() < 0.01 {
                grafico = grafico.child(
                    tipo(div(), t().tipo.micro)
                        .absolute()
                        .top(relative(y))
                        .mt(px(-14.0))
                        .left(px(6.0))
                        .text_color(v.tenue())
                        .child(format!("{d:+.0}")),
                );
            }
            d += passo_db;
        }
        // a curva somada, com o preenchimento até o zero
        let caixa = self.eq_caixa.clone();
        let pontos: Vec<(f32, f32)> = curva
            .iter()
            .enumerate()
            .map(|(i, &g)| (i as f32 / (curva.len() - 1) as f32, eq_y(g, r)))
            .collect();
        let zero = eq_y(0.0, r);
        grafico = grafico.child(
            canvas(
                move |b, _, _| caixa.set(b),
                move |b, _, w, _| {
                    let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
                    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
                    if bw < 2.0 || pontos.len() < 2 {
                        return;
                    }
                    let pt = |x: f32, y: f32| gpui_kit::point(px(x0 + x * bw), px(y0 + y * bh));
                    let mut fill = gpui_kit::PathBuilder::fill();
                    fill.move_to(pt(0.0, zero));
                    for &(x, y) in &pontos {
                        fill.line_to(pt(x, y));
                    }
                    fill.line_to(pt(1.0, zero));
                    fill.close();
                    if let Ok(p) = fill.build() {
                        w.paint_path(p, hsla(com_alfa(cor, 0.16)));
                    }
                    let mut traco = gpui_kit::PathBuilder::stroke(px(2.0));
                    traco.move_to(pt(pontos[0].0, pontos[0].1));
                    for &(x, y) in &pontos[1..] {
                        traco.line_to(pt(x, y));
                    }
                    if let Ok(p) = traco.build() {
                        w.paint_path(p, hsla(com_alfa(cor, 0.9)));
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        // um ponto por filtro (o escolhido maior, com anel)
        for (i, f) in l.iter().enumerate() {
            let escolhido = i == sel;
            let lado = if escolhido { 20.0 } else { 16.0 };
            let fundo = if escolhido {
                cor
            } else {
                cor::misturar(v.p.surface_raised, cor, 0.35)
            };
            grafico = grafico.child(
                div()
                    .absolute()
                    .left(relative(eq_x(f.fc)))
                    .top(relative(eq_y(f.ganho, r)))
                    .ml(px(-lado / 2.0))
                    .mt(px(-lado / 2.0))
                    .size(px(lado))
                    .rounded_full()
                    .bg(hsla(fundo))
                    .border_2()
                    .border_color(if escolhido {
                        hsla(v.p.text)
                    } else {
                        hsla(com_alfa(cor, 0.9))
                    })
                    .shadow(sombra(1, self.escuro()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        tipo(div(), t().tipo.micro)
                            .font_weight(peso(700.0))
                            .text_color(if escolhido { V::h(v.sobre_ui) } else { v.texto() })
                            .child((i + 1).to_string()),
                    ),
            );
        }
        let grafico = grafico
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|me, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    me.clique_eq(e.position, false, e.click_count);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|me, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    me.clique_eq(e.position, true, 1);
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|me, e: &gpui_kit::ScrollEvent, _, cx| {
                let d = f32::from(e.delta.pixel_delta(px(20.0)).y);
                if d != 0.0 && me.roda_eq(e.position, d > 0.0) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }));

        // os números do filtro escolhido
        let c = |a: AcaoEq| Acao::Config(AcaoConfig::Eq(a));
        let mut editor = div().flex().flex_wrap().items_center().gap(px(10.0));
        if let Some(f) = l.get(sel) {
            let tipos: [(&'static str, &'static str); 3] =
                [("PK", tr!("Pico")), ("LSC", tr!("Graves")), ("HSC", tr!("Agudos"))];
            let atual = tipos
                .iter()
                .position(|(k, _)| f.tipo.eq_ignore_ascii_case(k))
                .unwrap_or(0);
            let op: Vec<(&'static str, &'static str)> = tipos.iter().map(|(_, n)| ("audio-lines", *n)).collect();
            let acoes = tipos.iter().map(|(k, _)| c(AcaoEq::Tipo(sel, k))).collect();
            let seg = self.segmentos("eq_tipo", &op, atual, 84.0, acoes, v, cx);
            let campo = |me: &mut Self,
                         id: &'static str,
                         rotulo: &'static str,
                         valor: String,
                         cp: CampoEq,
                         cx: &mut Context<Self>| {
                let passo = |id2: (&'static str, usize), icone: &'static str, s: i32, cx: &mut Context<Self>| {
                    div()
                        .id(id2)
                        .size(px(26.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|st| st.bg(hsla(com_alfa(v.p.text, 0.10))))
                        .child(ico(icone, 13.0, v.fraco()))
                        .on_click(cx.listener(move |me, _, w, cx| {
                            me.executar(&Acao::Config(AcaoConfig::Eq(AcaoEq::Passo(sel, cp, s))), w, cx);
                        }))
                };
                let _ = me;
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .px(px(6.0))
                    .h(px(34.0))
                    .rounded(px(t().raio.medium))
                    .border_1()
                    .border_color(v.borda())
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .mr(px(4.0))
                            .child(rotulo),
                    )
                    .child(passo((id, 0), "minus", -1, cx))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .min_w(px(68.0))
                            .text_center()
                            .font_features(tnum())
                            .child(valor),
                    )
                    .child(passo((id, 1), "plus", 1, cx))
                    // a roda do mouse em cima do campo também muda
                    .on_scroll(cx.listener(move |me, e: &gpui_kit::ScrollEvent, w, cx| {
                        let d = f32::from(e.delta.pixel_delta(px(20.0)).y);
                        if d != 0.0 {
                            cx.stop_propagation();
                            let s = if d > 0.0 { 1 } else { -1 };
                            me.executar(&Acao::Config(AcaoConfig::Eq(AcaoEq::Passo(sel, cp, s))), w, cx);
                        }
                    }))
            };
            let ganho = format!("{:+.1} dB", f.ganho)
                .replace('.', i18n::virgula())
                .replace("+0,0", "0")
                .replace("-0,0", "0");
            let q = format!("{:.2}", f.q).replace('.', i18n::virgula());
            let freq = campo(self, "eq_freq", tr!("Frequência"), texto_hz(f.fc), CampoEq::Freq, cx);
            let gan = campo(self, "eq_ganho", tr!("Ganho"), ganho, CampoEq::Ganho, cx);
            let qq = campo(self, "eq_q", tr!("Q"), q, CampoEq::Q, cx);
            let remover = self.botao(
                "eq_remover",
                Some("trash-2"),
                tr!("Tirar"),
                false,
                v,
                cx,
                c(AcaoEq::Remover(sel)),
            );
            editor = editor
                .child(
                    tipo(div(), t().tipo.callout)
                        .font_weight(peso(600.0))
                        .child(trf!("Filtro {n}", n = sel + 1)),
                )
                .child(seg)
                .child(freq)
                .child(gan)
                .child(qq)
                .child(remover);
        }
        let novo = self.botao(
            "eq_novo",
            Some("plus"),
            tr!("Filtro"),
            false,
            v,
            cx,
            c(AcaoEq::Adicionar),
        );
        editor = editor.child(div().flex_1()).child(novo);
        div().flex().flex_col().gap(px(12.0)).child(grafico).child(editor)
    }

    /// Segmentos de qualidade do formato (`V2 V0 256k 320k`...); sem opções (FLAC), um texto "sem perdas".
    fn seg_qualidade(
        &mut self,
        id: &'static str,
        formato: &str,
        atual: &str,
        acao: impl Fn(&'static str) -> Acao,
        v: &V,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use core_pipeline::conversao::formatos;
        let ops = formatos::qualidades(formato);
        if ops.is_empty() {
            return tipo(div(), t().tipo.callout)
                .text_color(v.fraco())
                .child(tr!("Sem perdas"))
                .into_any_element();
        }
        let atual = if atual.trim().is_empty() {
            formatos::qualidade_padrao(formato)
        } else {
            atual
        };
        let i = ops
            .iter()
            .position(|q| q.eq_ignore_ascii_case(atual))
            .unwrap_or_else(|| {
                ops.iter()
                    .position(|q| *q == formatos::qualidade_padrao(formato))
                    .unwrap_or(0)
            });
        let rotulos: Vec<(&'static str, &'static str)> = ops.iter().map(|q| ("", *q)).collect();
        self.segmentos(id, &rotulos, i, 52.0, ops.iter().map(|q| acao(q)).collect(), v, cx)
            .into_any_element()
    }

    /// Escolha entre poucas opções, com o indicador deslizando em mola.
    #[allow(
        clippy::too_many_arguments,
        reason = "uma peça do design system; os parâmetros são o desenho"
    )]
    pub(super) fn segmentos(
        &mut self,
        id: &'static str,
        opcoes: &[(&'static str, &'static str)],
        atual: usize,
        largura: f32,
        acoes: Vec<Acao>,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let opcoes: Vec<(&'static str, String)> = opcoes.iter().map(|(i, n)| (*i, i18n::tr(n).to_owned())).collect();
        self.segmentos_prontos(id, &opcoes, atual, largura, acoes, v, cx)
    }

    /// Os mesmos segmentos com textos montados na hora (números e tamanhos).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn segmentos_prontos(
        &mut self,
        id: &'static str,
        opcoes: &[(&'static str, String)],
        atual: usize,
        largura: f32,
        acoes: Vec<Acao>,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        // a largura pedida é o mínimo: um nome mais longo (outro idioma) alarga todas as opções por igual,
        // em vez de ser cortado; a estimativa é a do degrau `callout` (~0,56 em por letra)
        let letra = t().tipo.callout.tamanho * 0.56;
        let largura = opcoes
            .iter()
            .map(|(i, n)| {
                n.chars().count() as f32 * letra + t().esp("x6") + if i.is_empty() { 0.0 } else { t().esp("x5") }
            })
            .fold(largura, f32::max)
            .ceil();
        let chave = format!("seg_{id}");
        self.alvo(&chave, "smooth", atual as f32);
        let x = self.v(&chave, atual as f32);
        let mut seg = div()
            .relative()
            .flex()
            .p(px(3.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(px(3.0 + largura * x))
                    .w(px(largura))
                    .h(px(30.0))
                    .rounded(px(t().raio.small + 1.0))
                    .bg(v.sup())
                    .shadow(sombra(2, self.escuro())),
            );
        for (i, ((icone, nome), acao)) in opcoes.iter().zip(acoes).enumerate() {
            let sel = i == atual;
            seg = seg.child(
                tipo(div(), t().tipo.callout)
                    .id((id, i))
                    .relative()
                    .w(px(largura))
                    .h(px(30.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .text_color(if sel { v.texto() } else { v.fraco() })
                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                    .when(!icone.is_empty(), |d| {
                        d.child(ico(icone, 14.0, if sel { v.ac() } else { v.tenue() }))
                    })
                    .child(nome.clone())
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao, w, cx))),
            );
        }
        // nunca passa do contêiner: sem espaço, rola na horizontal (o indicador rola junto)
        div().max_w_full().min_w_0().child(
            div()
                .id(SharedString::from(format!("{id}_rolar")))
                .max_w_full()
                .overflow_x_scroll()
                .child(seg),
        )
    }

    /// Botão que abre um menu suspenso logo abaixo dele.
    pub(super) fn seletor(
        &mut self,
        id: &'static str,
        texto: String,
        acao: Acao,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let h = self.v(&format!("h_{id}"), 0.0);
        tipo(div(), t().tipo.callout)
            .id(id)
            .h(px(34.0))
            .max_w(px(320.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, 0.05 + 0.04 * h)))
            .border_1()
            .border_color(v.borda())
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(texto),
            )
            .child(ico("chevron-down", 14.0, v.tenue()))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |me, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    me.ponto_menu = (f32::from(e.position.x), f32::from(e.position.y));
                    me.executar(&acao, w, cx);
                }),
            )
    }

    /// Fichas de uma lista de palavras, com "×" em cada uma e "+" no fim.
    fn fichas(&mut self, l: Lista, v: &V, cx: &mut Context<Self>) -> Div {
        const IDS: [&str; 7] = ["fx_sep", "fx_nao", "fx_pre", "fx_ign", "fx_nome", "fx_atu", "fx_rel"];
        let base = match l {
            Lista::Separadores => 0,
            Lista::NaoSeparar => 1,
            Lista::Prefixos => 2,
            Lista::IgnorarRede => 3,
            Lista::NomePc => 4,
            Lista::EnderecoAtualizacoes => 5,
            Lista::RelayProprio => 6,
        };
        let itens = l.ler(&self.motor.config());
        let mut d = div().flex().flex_wrap().gap(px(6.0)).px(px(54.0)).pb(px(12.0));
        for (i, item) in itens.iter().enumerate() {
            let mostrado = if item.trim() != item.as_str() {
                format!("“{item}”")
            } else {
                item.clone()
            };
            d = d.child(
                tipo(div(), t().tipo.callout)
                    .id((IDS[base], i))
                    .h(px(28.0))
                    .pl(px(10.0))
                    .pr(px(4.0))
                    .rounded_full()
                    .bg(hsla(com_alfa(v.p.text, 0.07)))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(mostrado)
                    .child(
                        div()
                            .id((IDS[base], 1000 + i))
                            .size(px(20.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(hsla(com_alfa(t().tom_erro, 0.18))))
                            .child(ico("x", 12.0, v.tenue()))
                            .on_click(
                                cx.listener(move |me, _, w, cx| me.executar(&c(AcaoConfig::TirarItem(l, i)), w, cx)),
                            ),
                    ),
            );
        }
        d.child(
            tipo(div(), t().tipo.callout)
                .id((IDS[base], 9999usize))
                .h(px(28.0))
                .px(px(10.0))
                .rounded_full()
                .border_1()
                .border_dashed()
                .border_color(v.ac_a(0.5))
                .text_color(v.ac())
                .flex()
                .items_center()
                .gap(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(v.ac_a(0.10)))
                .child(ico("pen-line", 12.0, v.ac()))
                .child(tr!("Adicionar"))
                .on_click(cx.listener(move |me, _, w, cx| me.executar(&c(AcaoConfig::NovoItem(l)), w, cx))),
        )
    }

    /// Teclas de um atalho, cada uma numa tampinha ("Ctrl" "Alt" "Espaço").
    pub(super) fn tampinhas(texto: &str, grande: bool, v: &V) -> Div {
        let mut d = div().flex().items_center().gap(px(if grande { 8.0 } else { 4.0 }));
        for (i, parte) in texto.split('+').filter(|p| !p.is_empty()).enumerate() {
            if i > 0 {
                d = d.child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child("+"));
            }
            let nome = match parte {
                "Direita" => "→",
                "Esquerda" => "←",
                "Cima" => "↑",
                "Baixo" => "↓",
                p => p,
            };
            d = d.child(
                tipo(div(), if grande { t().tipo.headline } else { t().tipo.caption })
                    .h(px(if grande { 44.0 } else { 24.0 }))
                    .min_w(px(if grande { 44.0 } else { 24.0 }))
                    .px(px(if grande { 14.0 } else { 7.0 }))
                    .rounded(px(if grande { 10.0 } else { 6.0 }))
                    .bg(hsla(v.p.surface_raised))
                    .border_1()
                    .border_b_2()
                    .border_color(v.borda())
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_weight(peso(600.0))
                    .child(nome.to_owned()),
            );
        }
        d
    }

    // ------------------------------------------------------------------ seções

    fn blocos(&mut self, s: Secao, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        match s {
            Secao::Aparencia => self.blocos_aparencia(v, cx),
            Secao::Colecao => self.blocos_colecao(v, cx),
            Secao::Reproducao => self.blocos_reproducao(v, cx),
            Secao::Tocando => self.blocos_tocando(v, cx),
            Secao::Servicos => self.blocos_servicos(v, cx),
            Secao::Soulseek => self.blocos_soulseek(v, cx),
            Secao::Esteira => self.blocos_esteira(v, cx),
            Secao::Aparelhos => self.blocos_aparelhos(v, cx),
            Secao::Sistema => self.blocos_sistema(v, cx),
            Secao::Plugins => self.blocos_plugins(v, cx),
            Secao::Avancado => self.blocos_avancado(v, cx),
            Secao::Migracao => self.blocos_migracao(v, cx),
        }
    }

    fn blocos_aparencia(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        let i_tema = ModoTema::TODOS.iter().position(|m| *m == self.modo_tema).unwrap_or(0);
        let opcoes: Vec<(&'static str, &'static str)> = ModoTema::TODOS
            .iter()
            .map(|m| {
                (
                    match m {
                        ModoTema::Claro => "sun",
                        ModoTema::Sistema => "monitor",
                        ModoTema::Preto => "contrast",
                        _ => "moon",
                    },
                    m.nome(),
                )
            })
            .collect();
        let acoes = ModoTema::TODOS.iter().map(|m| Acao::Tema(*m)).collect();
        let seg = self
            .segmentos("tema", &opcoes, i_tema, 96.0, acoes, v, cx)
            .into_any_element();
        let tema = self.linha_cfg(
            "cfg_tema",
            "palette",
            tr!("Tema"),
            tr!("Claro, escuro, preto ou o do Windows"),
            Some(seg),
            None,
            v,
            cx,
        );
        let sw = self
            .chave_liga("cor_capa", self.cor_da_capa, true, v)
            .into_any_element();
        let cor = self.linha_cfg(
            "cfg_cor_capa",
            "paintbrush",
            tr!("Cor da capa"),
            tr!("O destaque nasce da capa que está tocando; capas sem cor usam o destaque abaixo"),
            Some(sw),
            Some(Acao::AlternarCorDaCapa),
            v,
            cx,
        );
        let sw = self.chave_liga("movimento", self.reduzido, true, v).into_any_element();
        let mov = self.linha_cfg(
            "cfg_movimento",
            "wind",
            tr!("Reduzir movimento"),
            tr!("Troca deslocamentos por transições curtas. Segue o Windows até você mudar aqui"),
            Some(sw),
            Some(Acao::AlternarMovimento),
            v,
            cx,
        );
        let excl = self.inst.exclusivo;
        let sw = self.chave_liga("sons", self.sons_ligados, true, v).into_any_element();
        let sons = self.linha_cfg(
            "cfg_sons",
            "bell",
            tr!("Sons da interface"),
            if excl {
                tr!("Mudos agora: no modo exclusivo nada se mistura à música")
            } else {
                tr!("Sinos discretos no Soulseek e na Comunidade, só com a música parada")
            },
            Some(sw),
            Some(Acao::AlternarSons),
            v,
            cx,
        );
        let mut ouvir = div().px(px(54.0)).pb(px(12.0)).flex().flex_wrap().gap(px(8.0));
        for (i, s) in crate::sons::Som::TODOS.into_iter().enumerate() {
            const IDS: [&str; 5] = ["som0", "som1", "som2", "som3", "som4"];
            ouvir = ouvir.child(self.botao(IDS[i], Some("volume-2"), s.nome(), false, v, cx, Acao::TestarSom(s)));
        }
        let destaque = self.linha_destaque(v, cx);
        let tam_atual = self.motor.config().interface.tamanho_texto;
        let i_tam = TAMANHOS
            .iter()
            .position(|(_, k)| (k - tam_atual).abs() < 0.01)
            .unwrap_or(1);
        let op_tam: Vec<(&'static str, &'static str)> = TAMANHOS.iter().map(|(n, _)| ("type", *n)).collect();
        let ac_tam = TAMANHOS.iter().map(|(_, k)| c(AcaoConfig::TamanhoTexto(*k))).collect();
        let seg_tam = self
            .segmentos("tam_texto", &op_tam, i_tam, 92.0, ac_tam, v, cx)
            .into_any_element();
        let tamanho = self.linha_cfg(
            "cfg_tam_texto",
            "a-large-small",
            tr!("Tamanho do texto"),
            tr!("Em todo o app; a letra das músicas tem o tamanho dela em Tocando agora"),
            Some(seg_tam),
            None,
            v,
            cx,
        );
        // retorno R9, item 20: a interface inteira, por cima da escala do Windows
        let zoom_atual = self.motor.config().interface.tamanho.clone();
        let i_zoom = crate::config_ui::ZOOMS
            .iter()
            .position(|(_, k)| *k == zoom_atual)
            .unwrap_or(0);
        let op_zoom: Vec<(&'static str, &'static str)> =
            crate::config_ui::ZOOMS.iter().map(|(n, _)| ("", *n)).collect();
        let ac_zoom = crate::config_ui::ZOOMS
            .iter()
            .map(|(_, k)| c(AcaoConfig::TamanhoInterface((*k).to_owned())))
            .collect();
        let seg_zoom = self
            .segmentos("tam_ui", &op_zoom, i_zoom, 80.0, ac_zoom, v, cx)
            .into_any_element();
        let zoom_agora = (crate::zoom::fator(&zoom_atual, crate::zoom::largura_da_tela()) * 100.0).round();
        let dica_zoom = trf!(
            "Tudo cresce junto, por cima da escala do Windows · agora {a0}%",
            a0 = zoom_agora
        );
        let tamanho_ui = self.linha_cfg(
            "cfg_tam_ui",
            "maximize-2",
            tr!("Tamanho da interface"),
            &dica_zoom,
            Some(seg_zoom),
            None,
            v,
            cx,
        );
        let sel_idioma = self.seletor(
            "cfg_idioma_sel",
            crate::config_ui::nome_idioma(&self.motor.config().interface.idioma),
            c(AcaoConfig::MenuIdioma),
            v,
            cx,
        );
        let idioma = self.linha_cfg(
            "cfg_idioma",
            "languages",
            tr!("Idioma"),
            tr!("Da interface; nomes de músicas, artistas e álbuns ficam como estão"),
            Some(sel_idioma.into_any_element()),
            None,
            v,
            cx,
        );
        let pacotes = self.linhas_pacotes(v, cx);
        let barra = self.linhas_barra(v, cx);
        let pedida = self.motor.config().interface.barra_do_sistema;
        let barra_win = self.op_cfg(
            "cfg_barra_sistema",
            "app-window",
            tr!("Barra de título do Windows"),
            if pedida != self.barra_sistema {
                tr!("Muda ao reabrir o Audiophile")
            } else {
                tr!("A moldura padrão do Windows no lugar da barra desenhada pelo app")
            },
            Chave::BarraDoSistema,
            v,
            cx,
        );
        vec![
            Bloco {
                titulo: tr!("Idioma"),
                linhas: vec![idioma],
            },
            Bloco {
                titulo: tr!("Tema"),
                linhas: vec![tema, cor, destaque, tamanho_ui, tamanho, mov, barra_win],
            },
            Bloco {
                titulo: tr!("Barra de reprodução"),
                linhas: barra,
            },
            Bloco {
                titulo: tr!("Pacote de tema"),
                linhas: pacotes,
            },
            Bloco {
                titulo: tr!("Sons"),
                linhas: vec![
                    sons,
                    Linha {
                        titulo: tr!("Ouvir os sons").into(),
                        sub: "testar".into(),
                        el: ouvir.into_any_element(),
                    },
                ],
            },
        ]
    }

    /// Destaque: o do tema, o do Windows ou uma das cores fixas. Bolinhas com anel no escolhido.
    /// As bolinhas de cor do destaque (Configurações e boas-vindas) e o nome do escolhido.
    pub(super) fn bolinhas_destaque(&mut self, _v: &V, cx: &mut Context<Self>) -> (Div, String) {
        let atual = self.motor.config().interface.acento;
        let padrao = crate::tokens::padrao().acento_padrao;
        let mut opcoes: Vec<(String, String, Cor, Option<&'static str>)> = vec![
            (String::new(), tr!("Do tema").into(), t().acento_padrao, None),
            (
                "sistema".into(),
                tr!("Do Windows").into(),
                self.cor_windows.unwrap_or(padrao),
                Some("monitor"),
            ),
        ];
        for (n, h) in AMOSTRAS {
            if let Some(cr) = crate::cor::hex(h) {
                opcoes.push((h.to_owned(), i18n::tr(n).to_owned(), cr, None));
            }
        }
        let nome_atual = opcoes
            .iter()
            .find(|o| o.0.eq_ignore_ascii_case(&atual))
            .map_or_else(|| tr!("Do tema").to_owned(), |o| o.1.clone());
        let mut fila = div().flex().items_center().gap(px(10.0));
        for (i, (chave, nome, cr, icone)) in opcoes.into_iter().enumerate() {
            let sel = chave.eq_ignore_ascii_case(&atual);
            let ks = format!("sel_ac{i}");
            self.alvo(&ks, "bouncy", if sel { 1.0 } else { 0.0 });
            let s_ = self.v(&ks, 0.0).clamp(0.0, 1.2);
            let kh = format!("h_ac{i}");
            let h = self.v(&kh, 0.0);
            let lado = 26.0 + 3.0 * h;
            let mut bola = div()
                .size(px(lado))
                .rounded_full()
                .bg(hsla(cr))
                .flex()
                .items_center()
                .justify_center()
                .shadow(sombra(1, self.escuro()));
            if let Some(ic) = icone {
                bola = bola.child(ico(ic, 13.0, V::h(crate::cor::sobre(cr))));
            } else if sel {
                bola = bola.child(ico("check", 14.0, V::h(crate::cor::sobre(cr))));
            }
            let chave_acao = chave.clone();
            fila = fila.child(
                div()
                    .id(SharedString::from(format!("ac{i}")))
                    .size(px(38.0))
                    .rounded_full()
                    .border_2()
                    .border_color(hsla(com_alfa(cr, 0.9 * s_.min(1.0))))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(bola)
                    .botao_a11y(nome.clone())
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(nome.clone()).build(w, cx))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&format!("h_ac{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&c(AcaoConfig::Acento(chave_acao.clone())), w, cx);
                    })),
            );
        }
        (fila, nome_atual)
    }

    fn linha_destaque(&mut self, v: &V, cx: &mut Context<Self>) -> Linha {
        let (fila, nome_atual) = self.bolinhas_destaque(v, cx);
        let capa_manda = self.cor_da_capa && self.atual.is_some();
        let sub = if capa_manda {
            trf!(
                "Agora: {nome_atual} · vale quando a capa não tem cor ou a cor da capa está desligada",
                nome_atual = nome_atual
            )
        } else {
            trf!("Agora: {nome_atual}", nome_atual = nome_atual)
        };
        let mut l = self.linha_cfg("cfg_destaque", "droplet", tr!("Destaque"), &sub, None, None, v, cx);
        l.el = div()
            .flex()
            .flex_col()
            .child(l.el)
            .child(div().pl(px(50.0)).pr(px(10.0)).pb(px(12.0)).child(fila))
            .into_any_element();
        l.sub = trf!("{a0} cor acento windows violeta azul verde rosa", a0 = l.sub);
        l
    }

    /// Pacotes de tema: seletor, galeria com amostra de cada um (clicar aplica na hora), criar e abrir.
    fn linhas_pacotes(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Linha> {
        let velho = self
            .pacotes_vistos
            .0
            .is_none_or(|t0| t0.elapsed() > std::time::Duration::from_secs(2));
        if velho {
            self.pacotes_vistos = (
                Some(std::time::Instant::now()),
                crate::pacote::todos(&self.motor.locais().temas()),
            );
        }
        let lista = self.pacotes_vistos.1.clone();
        // o pacote em uso (pode ter vindo de `--pacote`, sem passar pela configuração)
        let atual = crate::pacote::dir()
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let fab = crate::tokens::padrao();
        let mut cartoes: Vec<crate::pacote::Info> = vec![crate::pacote::Info {
            pasta: String::new(),
            nome: tr!("Padrão").into(),
            descricao: tr!("O tema do Audiophile").into(),
            amostra: Some(crate::pacote::amostra_de(&fab)),
            icones: 0,
            fontes: 0,
            erro: None,
        }];
        cartoes.extend(lista.iter().cloned());
        let nome_atual = cartoes
            .iter()
            .find(|p| p.pasta == atual)
            .map_or_else(|| atual.clone(), |p| p.nome.clone());
        let sel = self.seletor(
            "cfg_pacote_sel",
            if atual.is_empty() {
                tr!("Padrão do Audiophile").into()
            } else {
                nome_atual
            },
            c(AcaoConfig::MenuPacote),
            v,
            cx,
        );
        let escolha = self.linha_cfg(
            "cfg_pacote",
            "package",
            tr!("Pacote"),
            tr!("Cores, fontes e ícones de uma pasta em temas/. Troca na hora, sem reabrir"),
            Some(sel.into_any_element()),
            None,
            v,
            cx,
        );
        let mut galeria = div().flex().flex_wrap().gap(px(14.0));
        for (i, p) in cartoes.into_iter().enumerate() {
            galeria = galeria.child(self.cartao_pacote(i, p, &atual, v, cx));
        }
        let galeria = Linha {
            titulo: tr!("Pacotes instalados").into(),
            sub: tr!("galeria amostra pré-visualização").into(),
            el: div()
                .px(px(10.0))
                .pt(px(4.0))
                .pb(px(14.0))
                .child(galeria)
                .into_any_element(),
        };
        let novo = self.botao(
            "cfg_pacote_novo",
            Some("file-plus"),
            tr!("Criar um pacote"),
            false,
            v,
            cx,
            c(AcaoConfig::NovoPacote),
        );
        let abrir = self.botao(
            "cfg_pacote_abrir",
            Some("folder-open"),
            tr!("Abrir a pasta de temas"),
            false,
            v,
            cx,
            c(AcaoConfig::AbrirTemas),
        );
        let botoes = div().flex().gap(px(8.0)).child(novo).child(abrir);
        let fazer = self.linha_cfg(
            "cfg_pacote_fazer",
            "file-pen",
            tr!("Fazer o seu"),
            tr!("Cria um tokens.toml (cores, fontes) e um layout.toml (posição das peças) comentados; salve e o app aplica na hora"),
            Some(botoes.into_any_element()),
            None,
            v,
            cx,
        );
        let mut v_ = vec![escolha, galeria, fazer];
        if let Some(e) = lista.iter().find(|p| p.pasta == atual).and_then(|p| p.erro.clone()) {
            let l = self.linha_cfg(
                "cfg_pacote_erro",
                "circle-alert",
                tr!("Este pacote tem um problema"),
                &trf!("{e}. O app está usando o tema padrão até você corrigir", e = e),
                None,
                None,
                v,
                cx,
            );
            v_.insert(1, l);
        }
        v_
    }

    fn cartao_pacote(
        &mut self,
        i: usize,
        p: crate::pacote::Info,
        atual: &str,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let sel = p.pasta == atual;
        let ks = format!("sel_pk{i}");
        self.alvo(&ks, "snappy", if sel { 1.0 } else { 0.0 });
        let s_ = self.v(&ks, 0.0).clamp(0.0, 1.0);
        let h = self.v(&format!("h_pk{i}"), 0.0);
        let [bg, sup, tx, ac] = p.amostra.map(|a| a[usize::from(!self.escuro())]).unwrap_or([
            v.p.surface,
            v.p.surface_raised,
            v.p.text_muted,
            v.p.text_faint,
        ]);
        let linha_txt = |w: f32, a: f32| div().h(px(5.0)).w(px(w)).rounded_full().bg(hsla(com_alfa(tx, a)));
        let amostra = div()
            .relative()
            .h(px(92.0))
            .rounded(px(10.0))
            .bg(hsla(bg))
            .overflow_hidden()
            .p(px(10.0))
            .flex()
            .gap(px(8.0))
            // lateral
            .child(
                div()
                    .w(px(30.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .pt(px(2.0))
                    .child(div().h(px(5.0)).w(px(22.0)).rounded_full().bg(hsla(ac)))
                    .child(linha_txt(18.0, 0.35))
                    .child(linha_txt(24.0, 0.35))
                    .child(linha_txt(16.0, 0.35)),
            )
            // cartão
            .child(
                div()
                    .flex_1()
                    .rounded(px(7.0))
                    .bg(hsla(sup))
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .line_height(px(16.0))
                            .font_weight(peso(650.0))
                            .text_color(hsla(tx))
                            .child(tr!("Aa")),
                    )
                    .child(linha_txt(52.0, 0.5))
                    .child(div().mt_auto().h(px(14.0)).w(px(40.0)).rounded_full().bg(hsla(ac))),
            )
            .when(p.erro.is_some(), |d| {
                d.child(div().absolute().top(px(6.0)).right(px(6.0)).child(ico(
                    "circle-alert",
                    14.0,
                    hsla(t().tom_erro),
                )))
            });
        let sub = if let Some(e) = &p.erro {
            e.clone()
        } else if !p.descricao.is_empty() {
            p.descricao.clone()
        } else {
            let mut partes = Vec::new();
            if p.icones > 0 {
                partes.push(trf!("{a0} ícones", a0 = p.icones));
            }
            if p.fontes > 0 {
                partes.push(trf!("{a0} fontes", a0 = p.fontes));
            }
            if partes.is_empty() {
                tr!("Só cores").into()
            } else {
                partes.join(" · ")
            }
        };
        let erro = p.erro.is_some();
        let pasta = p.pasta.clone();
        div()
            .id(SharedString::from(format!("pk{i}")))
            .w(px(166.0))
            .p(px(6.0))
            .rounded(px(14.0))
            .border_2()
            .border_color(hsla(com_alfa(v.acento, s_)))
            .bg(hsla(com_alfa(v.p.text, 0.04 * h)))
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .mt(px(-2.0 * h))
                    .shadow(sombra(if h > 0.5 { 2 } else { 1 }, self.escuro()))
                    .rounded(px(10.0))
                    .child(amostra),
            )
            .child(
                div()
                    .px(px(4.0))
                    .pb(px(2.0))
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .font_weight(peso(600.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().truncate().child(p.nome.clone()))
                            .when(sel, |d| d.child(ico("check", 13.0, v.ac()))),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(if erro { hsla(t().tom_erro) } else { v.fraco() })
                            .line_clamp(2)
                            .child(sub),
                    ),
            )
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_pk{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| {
                me.executar(&c(AcaoConfig::Pacote(pasta.clone())), w, cx);
            }))
    }

    /// A pasta da coleção (1.1.1): uma linha só para quem já tem uma pasta; para quem tem pastas separadas, a
    /// lista de antes com a prévia de juntar; para quem não tem nenhuma, o convite para escolher.
    fn linhas_pasta_da_colecao(
        &mut self,
        cfg: &engine::config::Config,
        pastas: Vec<Linha>,
        add: gpui_kit::Stateful<Div>,
        n_faixas: impl Fn(&std::path::Path, &Self) -> usize,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Vec<Linha> {
        let col = &cfg.biblioteca.colecao;
        let mut l = Vec::new();
        if !col.as_os_str().is_empty() {
            let trocar = self.botao(
                "cfg_trocar_colecao",
                Some("folder-open"),
                tr!("Trocar…"),
                false,
                v,
                cx,
                c(AcaoConfig::EscolherColecao),
            );
            let n = n_faixas(col, self);
            let sub = trf!(
                "{n} · recebe o que você baixa e é a que o Soulseek compartilha",
                n = crate::render::colecao::plural(n, tr!("faixa"), tr!("faixas"))
            );
            let mut linha = self.linha_cfg(
                "cfg_colecao",
                "folder",
                &col.display().to_string(),
                &sub,
                Some(trocar.into_any_element()),
                Some(c(AcaoConfig::AbrirPasta(col.clone()))),
                v,
                cx,
            );
            linha.titulo = format!("pasta da coleção {}", linha.titulo);
            l.push(linha);
            if cfg.biblioteca.antes_de_juntar.is_some() {
                let desfazer = self.botao(
                    "cfg_desfazer_juntar",
                    Some("rotate-ccw"),
                    tr!("Desfazer"),
                    false,
                    v,
                    cx,
                    c(AcaoConfig::DesfazerJuntar),
                );
                l.push(self.linha_cfg(
                    "cfg_desfazer_juntar_l",
                    "history",
                    tr!("Voltar às pastas separadas"),
                    tr!("Como era antes de juntar. Nenhum arquivo foi movido, então nada se perde"),
                    Some(desfazer.into_any_element()),
                    None,
                    v,
                    cx,
                ));
            }
            return l;
        }
        if cfg.biblioteca.pastas.is_empty() && cfg.esteira.colecao.as_os_str().is_empty() {
            let escolher = self.botao(
                "cfg_add_pasta",
                Some("folder-plus"),
                tr!("Escolher…"),
                true,
                v,
                cx,
                c(AcaoConfig::EscolherColecao),
            );
            l.push(self.linha_cfg(
                "pasta_nenhuma",
                "folder-plus",
                tr!("Escolha a pasta da coleção"),
                tr!("Uma pasta só, mesmo vazia: o app lê dela, guarda nela o que você baixar e a compartilha no Soulseek"),
                Some(escolher.into_any_element()),
                None,
                v,
                cx,
            ));
            return l;
        }
        if let Some(p) = self.motor.colecao_previa()
            && !p.mudancas.is_empty()
        {
            let nome = p
                .pasta
                .file_name()
                .map_or_else(|| p.pasta.display().to_string(), |n| n.to_string_lossy().into_owned());
            let sub = trf!(
                "Tudo passa a usar a pasta {p}. Nenhum arquivo sai do lugar, e dá para desfazer.",
                p = nome
            );
            let mut detalhes = div()
                .pl(px(54.0))
                .pr(px(16.0))
                .pb(px(12.0))
                .flex()
                .flex_col()
                .gap(px(4.0));
            for linha in std::iter::once(p.pasta.display().to_string()).chain(p.mudancas.iter().map(texto_mudanca)) {
                detalhes = detalhes.child(
                    tipo(div(), t().tipo.caption)
                        .text_color(v.fraco())
                        .child(format!("• {linha}")),
                );
            }
            let juntar = self.botao(
                "cfg_juntar",
                Some("folder-plus"),
                tr!("Juntar"),
                !cfg.biblioteca.juntar_recusado,
                v,
                cx,
                c(AcaoConfig::JuntarPastas),
            );
            let mut botoes = div().flex().gap(px(8.0)).child(juntar);
            if !cfg.biblioteca.juntar_recusado {
                botoes = botoes.child(self.botao(
                    "cfg_juntar_nao",
                    None,
                    tr!("Agora não"),
                    false,
                    v,
                    cx,
                    c(AcaoConfig::RecusarJuntar),
                ));
            }
            let mut linha = self.linha_cfg(
                "cfg_juntar_l",
                "folder-search",
                tr!("Usar uma pasta só para tudo"),
                &sub,
                Some(botoes.into_any_element()),
                None,
                v,
                cx,
            );
            linha.el = div()
                .flex()
                .flex_col()
                .child(linha.el)
                .child(detalhes)
                .into_any_element();
            l.push(linha);
        }
        l.extend(pastas);
        l.push(Linha {
            titulo: tr!("Adicionar pasta").into(),
            sub: tr!("coleção música").into(),
            el: div().px(px(10.0)).py(px(10.0)).child(add).into_any_element(),
        });
        l
    }

    fn blocos_colecao(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        let cfg = self.motor.config();
        let mut pastas = Vec::new();
        const IDS_P: [&str; 12] = [
            "pasta0", "pasta1", "pasta2", "pasta3", "pasta4", "pasta5", "pasta6", "pasta7", "pasta8", "pasta9",
            "pasta10", "pasta11",
        ];
        const IDS_X: [&str; 12] = [
            "pastax0", "pastax1", "pastax2", "pastax3", "pastax4", "pastax5", "pastax6", "pastax7", "pastax8",
            "pastax9", "pastax10", "pastax11",
        ];
        let n_faixas = |p: &std::path::Path, me: &Self| -> usize {
            let pref = p.to_string_lossy().to_lowercase();
            me.colecao
                .as_ref()
                .map(|c| {
                    c.faixas
                        .iter()
                        .filter(|f| f.caminho.to_lowercase().starts_with(&pref))
                        .count()
                })
                .unwrap_or(0)
        };
        for (i, p) in cfg.biblioteca.pastas.iter().enumerate().take(IDS_P.len()) {
            let existe = p.is_dir();
            let n = n_faixas(p, self);
            let sub = if !existe {
                tr!("não está acessível agora (disco desligado?); as faixas ficam como estavam").to_owned()
            } else if n == 1 {
                tr!("1 faixa").to_owned()
            } else {
                trf!("{a0} faixas", a0 = formatar_milhar(n))
            };
            let tirar = self.botao_icone(
                IDS_X[i],
                "trash-2",
                15.0,
                false,
                tr!("Tirar da coleção"),
                v,
                cx,
                c(AcaoConfig::RemoverPasta(i)),
            );
            let mut l = self.linha_cfg(
                IDS_P[i],
                if existe { "folder" } else { "folder-x" },
                &p.display().to_string(),
                &sub,
                Some(tirar.into_any_element()),
                Some(c(AcaoConfig::AbrirPasta(p.clone()))),
                v,
                cx,
            );
            l.titulo = format!("pasta {}", l.titulo);
            pastas.push(l);
        }
        if pastas.is_empty() {
            pastas.push(self.linha_cfg(
                "pasta_nenhuma",
                "folder-plus",
                tr!("Nenhuma pasta ainda"),
                tr!("Adicione a pasta onde ficam as suas músicas; o app lê as tags e monta a coleção"),
                None,
                None,
                v,
                cx,
            ));
        }
        let add = self.botao(
            "cfg_add_pasta",
            Some("folder-plus"),
            tr!("Adicionar pasta…"),
            true,
            v,
            cx,
            c(AcaoConfig::AdicionarPasta),
        );
        let (titulo_at, sub_at, progresso) = match &self.varredura {
            Some((pasta, feitos, total)) if *total > 0 => (
                tr!("Atualizando a coleção…").to_owned(),
                trf!(
                    "{a0} de {a1} · {a2}",
                    a0 = formatar_milhar(*feitos as usize),
                    a1 = formatar_milhar(*total as usize),
                    a2 = std::path::Path::new(pasta)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                ),
                Some(*feitos as f32 / *total as f32),
            ),
            Some(_) => (
                tr!("Atualizando a coleção…").to_owned(),
                tr!("Procurando arquivos nas pastas").to_owned(),
                Some(-1.0),
            ),
            None => (
                tr!("Atualizar agora").to_owned(),
                tr!("Relê as pastas: o que entrou, mudou ou saiu").to_owned(),
                None,
            ),
        };
        let at_botao = if progresso.is_some() {
            Self::girando(16.0, v).into_any_element()
        } else {
            self.botao(
                "cfg_atualizar",
                Some("refresh-cw"),
                tr!("Atualizar"),
                false,
                v,
                cx,
                c(AcaoConfig::Atualizar),
            )
            .into_any_element()
        };
        let mut atualizar = self.linha_cfg(
            "cfg_atualizar_l",
            "refresh-cw",
            &titulo_at,
            &sub_at,
            Some(at_botao),
            None,
            v,
            cx,
        );
        if let Some(f) = progresso {
            let t0 = crate::render::segundos_desde_inicio();
            let barra = div()
                .mx(px(54.0))
                .mb(px(10.0))
                .h(px(4.0))
                .rounded_full()
                .bg(hsla(com_alfa(v.p.text, 0.10)))
                .overflow_hidden()
                .relative()
                .child(if f >= 0.0 {
                    div().h_full().w(relative(f.clamp(0.02, 1.0))).rounded_full().bg(v.ac())
                } else {
                    // indeterminado: um pedaço vai e volta
                    let x = 0.5 + 0.5 * (t0 * 2.4).sin();
                    div()
                        .absolute()
                        .h_full()
                        .w(relative(0.3))
                        .left(relative(x * 0.7))
                        .rounded_full()
                        .bg(v.ac())
                });
            atualizar.el = div()
                .flex()
                .flex_col()
                .child(atualizar.el)
                .child(barra)
                .into_any_element();
        }
        let mut formatos = div().flex().gap(px(8.0));
        for (id, f) in [
            ("exp_csv", core_library::playlist_io::Formato::Csv),
            ("exp_json", core_library::playlist_io::Formato::Json),
            ("exp_m3u8", core_library::playlist_io::Formato::M3u8),
        ] {
            formatos = formatos.child(self.botao(
                id,
                None,
                f.extensao().to_uppercase(),
                false,
                v,
                cx,
                Acao::Repetidas(crate::repetidas_ui::AcaoRepetidas::Exportar(f)),
            ));
        }
        let exportar = self.linha_cfg(
            "cfg_exportar",
            "file-down",
            tr!("Exportar a coleção"),
            tr!("A lista das suas faixas numa planilha, em JSON ou como playlist"),
            Some(formatos.into_any_element()),
            None,
            v,
            cx,
        );
        let repetidas_b = self.botao(
            "cfg_repetidas",
            Some("copy-check"),
            tr!("Ver"),
            false,
            v,
            cx,
            Acao::Ir(Tela::Repetidas),
        );
        let repetidas = self.linha_cfg(
            "cfg_repetidas_l",
            "copy-check",
            tr!("Músicas repetidas"),
            tr!("Compare as versões e fique com a melhor"),
            Some(repetidas_b.into_any_element()),
            None,
            v,
            cx,
        );
        let obs = self.op_cfg(
            "cfg_observar",
            "eye",
            tr!("Acompanhar as pastas"),
            tr!("Arquivos que entram, mudam ou saem aparecem sozinhos, sem precisar atualizar"),
            Chave::ObservarPastas,
            v,
            cx,
        );
        let nomes_l = self.linha_nomes(v, cx);
        let bloco_pastas = self.linhas_pasta_da_colecao(&cfg, pastas, add, n_faixas, v, cx);

        let sep = self.linha_cfg(
            "cfg_sep",
            "split",
            tr!("Separar artistas em"),
            tr!("“Fulano feat. Beltrano” vira dois artistas. Vale na hora para a coleção toda"),
            None,
            None,
            v,
            cx,
        );
        let sep_f = self.fichas(Lista::Separadores, v, cx);
        let nao = self.linha_cfg(
            "cfg_nao_sep",
            "link",
            tr!("Nunca separar"),
            tr!("Nomes que têm um separador mas são um artista só (Simon & Garfunkel)"),
            None,
            None,
            v,
            cx,
        );
        let nao_f = self.fichas(Lista::NaoSeparar, v, cx);
        let pre = self.linha_cfg(
            "cfg_prefixos",
            "arrow-down-a-z",
            tr!("Ignorar ao ordenar"),
            tr!("“The Beatles” entra no B. O nome continua igual na tela"),
            None,
            None,
            v,
            cx,
        );
        let pre_f = self.fichas(Lista::Prefixos, v, cx);
        let juntar = |l: Linha, f: Div| Linha {
            titulo: l.titulo,
            sub: l.sub,
            el: div().flex().flex_col().child(l.el).child(f).into_any_element(),
        };

        const MODOS_ALBUM: [(&str, &str, &str); 3] = [
            ("titulo_artista", "disc-3", tr_chave!("Título e artista")),
            ("titulo", "type", tr_chave!("Só o título")),
            ("pasta", "folder", tr_chave!("Pasta")),
        ];
        let i_alb = MODOS_ALBUM
            .iter()
            .position(|(k, _, _)| *k == cfg.biblioteca.albuns_por)
            .unwrap_or(0);
        let op: Vec<(&'static str, &'static str)> = MODOS_ALBUM.iter().map(|(_, i, n)| (*i, *n)).collect();
        let ac = MODOS_ALBUM
            .iter()
            .map(|(k, _, _)| Acao::Config(AcaoConfig::AlbunsPor(k)))
            .collect();
        let seg = self
            .segmentos("albuns_por", &op, i_alb, 128.0, ac, v, cx)
            .into_any_element();
        let albuns_por = self.linha_cfg(
            "cfg_albuns_por",
            "disc-3",
            tr!("O que forma um álbum"),
            match cfg.biblioteca.albuns_por.as_str() {
                "titulo" => tr!("Faixas com o mesmo nome de álbum ficam juntas, mesmo de artistas diferentes"),
                "pasta" => tr!("Cada pasta é um álbum: bom para coleções com etiquetas bagunçadas"),
                _ => tr!("Mesmo nome de álbum e mesmo artista do álbum (o jeito do Dopamine)"),
            },
            Some(seg),
            None,
            v,
            cx,
        );

        let telas = [
            ("albuns", "disc-3", tr!("Álbuns")),
            ("artistas", "mic-vocal", tr!("Artistas")),
            ("generos", "tags", tr!("Gêneros")),
            ("faixas", "list-music", tr!("Faixas")),
            ("playlists", "library", tr!("Playlists")),
        ];
        const IDS_T: [&str; 5] = [
            "tela_albuns",
            "tela_artistas",
            "tela_generos",
            "tela_faixas",
            "tela_playlists",
        ];
        let mut linhas_telas = Vec::new();
        for (i, (k, icone, nome)) in telas.into_iter().enumerate() {
            linhas_telas.push(self.op_cfg(IDS_T[i], icone, nome, tr!("na lateral"), Chave::Tela(k), v, cx));
        }
        // a coleção pela árvore de pastas saiu da lateral e mora aqui
        let ver_pastas = self.botao(
            "cfg_ver_pastas",
            Some("folder-open"),
            tr!("Abrir"),
            false,
            v,
            cx,
            Acao::Ir(Tela::Pastas),
        );
        let navegar_pastas = self.linha_cfg(
            "cfg_navegar_pastas",
            "folder-search",
            tr!("Navegar pelas pastas"),
            tr!("A coleção como está no disco, pasta por pasta"),
            Some(ver_pastas.into_any_element()),
            Some(Acao::Ir(Tela::Pastas)),
            v,
            cx,
        );

        vec![
            Bloco {
                titulo: tr!("Pastas da coleção"),
                linhas: {
                    let mut l = bloco_pastas;
                    l.push(navegar_pastas);
                    l
                },
            },
            Bloco {
                titulo: tr!("Atualização"),
                linhas: vec![atualizar, obs, nomes_l],
            },
            Bloco {
                titulo: tr!("Qualidade"),
                linhas: {
                    let mut l = self.linhas_conferencia(v, cx);
                    l.push(repetidas);
                    l
                },
            },
            Bloco {
                titulo: tr!("Álbuns, artistas e ordem"),
                linhas: vec![albuns_por, juntar(sep, sep_f), juntar(nao, nao_f), juntar(pre, pre_f)],
            },
            Bloco {
                titulo: tr!("Listas"),
                linhas: {
                    let mut l = self.linhas_listas(v, cx);
                    l.push(exportar);
                    l
                },
            },
            Bloco {
                titulo: tr!("Telas da lateral"),
                linhas: linhas_telas,
            },
        ]
    }

    /// Retorno R9, item 16: "Conferir sem perda": o botão, o progresso e os arquivos que não passaram.
    fn linhas_conferencia(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Linha> {
        let (titulo, sub, rodando, progresso) = match self.conferencia.as_ref() {
            None => (
                tr!("Conferir se é sem perda de verdade").to_owned(),
                tr!("Olha o espectro de cada FLAC (e WAV, AIFF…) da coleção atrás de MP3 convertido. Pode demorar; nada é mexido").to_owned(),
                false,
                None,
            ),
            Some(c) if c.rodando => (
                tr!("Conferindo…").to_owned(),
                trf!("{a0} de {a1} · {a2} com problema", a0 = formatar_milhar(c.feitos), a1 = formatar_milhar(c.total), a2 = c.ruins.len()),
                true,
                Some(c.feitos as f32 / c.total.max(1) as f32),
            ),
            Some(c) => (
                tr!("Conferir de novo").to_owned(),
                if c.ruins.is_empty() {
                    trf!("{a0} conferidas: todas sem perda de verdade", a0 = formatar_milhar(c.feitos))
                } else {
                    trf!("{a0} conferidas · {a1} com problema (abaixo)", a0 = formatar_milhar(c.feitos), a1 = c.ruins.len())
                },
                false,
                None,
            ),
        };
        let botao = if rodando {
            self.botao(
                "cfg_conferir",
                Some("square"),
                tr!("Parar"),
                false,
                v,
                cx,
                c(AcaoConfig::PararConferencia),
            )
        } else {
            self.botao(
                "cfg_conferir",
                Some("scan-search"),
                tr!("Conferir"),
                false,
                v,
                cx,
                c(AcaoConfig::ConferirSemPerda),
            )
        };
        let mut linha = self.linha_cfg(
            "cfg_conferir_l",
            "audio-waveform",
            &titulo,
            &sub,
            Some(botao.into_any_element()),
            None,
            v,
            cx,
        );
        if let Some(f) = progresso {
            let barra = div()
                .mx(px(54.0))
                .mb(px(10.0))
                .h(px(4.0))
                .rounded_full()
                .bg(hsla(com_alfa(v.p.text, 0.10)))
                .overflow_hidden()
                .child(div().h_full().w(relative(f.clamp(0.02, 1.0))).rounded_full().bg(v.ac()));
            linha.el = div().flex().flex_col().child(linha.el).child(barra).into_any_element();
        }
        let mut linhas = vec![linha];
        // depois da conferência: o que fazer com os ruins, de uma vez
        if let Some(c) = self.conferencia.as_ref().filter(|c| !c.rodando && !c.ruins.is_empty()) {
            let (falsos, todos) = (c.a_pedir(false), c.a_pedir(true));
            let (n_falsos, n_todos, total, ver_todos) = (falsos.len(), todos.len(), c.ruins.len(), c.todos);
            let sub = if n_todos == 0 {
                tr!("Tudo já foi pedido à esteira: acompanhe na tela Esteira").to_owned()
            } else {
                tr!("A Esteira procura uma versão sem perdas de verdade (nos seus plugins e no Soulseek) e troca quando ela chega e passa na verificação; a antiga vai para _substituidos").to_owned()
            };
            let mut botoes = div().flex().flex_wrap().gap(px(8.0));
            if n_falsos > 0 {
                botoes = botoes.child(self.botao(
                    "cfg_conf_falsos",
                    Some("sparkles"),
                    trf!("Versão sem perdas dos FLAC falsos ({a0})", a0 = n_falsos),
                    true,
                    v,
                    cx,
                    Acao::Config(AcaoConfig::MelhorarConferidos(falsos)),
                ));
            }
            if n_todos > n_falsos {
                botoes = botoes.child(self.botao(
                    "cfg_conf_todos",
                    Some("sparkles"),
                    trf!("Também os suspeitos ({a0} ao todo)", a0 = n_todos),
                    n_falsos == 0,
                    v,
                    cx,
                    Acao::Config(AcaoConfig::MelhorarConferidos(todos)),
                ));
            }
            botoes = botoes.child(self.botao(
                "cfg_conf_copiar",
                Some("copy"),
                tr!("Copiar a lista"),
                false,
                v,
                cx,
                Acao::Config(AcaoConfig::CopiarConferidos),
            ));
            if total > crate::conferir_ui::MOSTRAR {
                let (rotulo, icone) = if ver_todos {
                    (tr!("Mostrar menos").to_owned(), "chevron-up")
                } else {
                    (trf!("Mostrar todos ({a0})", a0 = total), "chevron-down")
                };
                botoes = botoes.child(self.botao(
                    "cfg_conf_ver",
                    Some(icone),
                    rotulo,
                    false,
                    v,
                    cx,
                    Acao::Config(AcaoConfig::ConferenciaTodos(!ver_todos)),
                ));
            }
            linhas.push(Linha {
                titulo: tr!("O que fazer com eles").to_owned(),
                sub: sub.clone(),
                el: div()
                    .px(px(16.0))
                    .pb(px(10.0))
                    .pl(px(54.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(sub))
                    .child(botoes)
                    .into_any_element(),
            });
        }
        let (ruins, pedidos): (
            Vec<(String, crate::slsk_ui::Laudinho)>,
            std::collections::HashSet<String>,
        ) = self
            .conferencia
            .as_ref()
            .map(|c| {
                let n = if c.todos {
                    c.ruins.len()
                } else {
                    crate::conferir_ui::MOSTRAR
                };
                (c.ruins.iter().take(n).cloned().collect(), c.pedidos.clone())
            })
            .unwrap_or_default();
        for (i, (caminho, l)) in ruins.into_iter().enumerate() {
            let pedido = pedidos.contains(&caminho);
            let (icone, rotulo, porque, tom) = l.selo();
            let cor = if tom == 2 {
                hsla(t().tom_erro)
            } else {
                hsla(t().tom_aviso)
            };
            let p = std::path::Path::new(&caminho);
            let nome = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let pasta = p
                .parent()
                .and_then(|x| x.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let abrir = self.mini_botao(
                ("cfg_conf_pasta", i),
                "folder-open",
                tr!("Mostrar na pasta"),
                false,
                v,
                cx,
                Acao::MostrarNaPasta(caminho.clone()),
            );
            let buscar = self.mini_botao(
                ("cfg_conf_slsk", i),
                "search",
                tr!("Buscar no Soulseek e escolher à mão"),
                false,
                v,
                cx,
                Acao::Config(AcaoConfig::BuscarConferido(caminho.clone())),
            );
            let melhorar = if pedido {
                self.mini_botao(
                    ("cfg_conf_mel", i),
                    "check",
                    tr!("Pedida à esteira: ver na tela Esteira"),
                    true,
                    v,
                    cx,
                    Acao::Ir(Tela::Esteira),
                )
            } else {
                self.mini_botao(
                    ("cfg_conf_mel", i),
                    "sparkles",
                    tr!("Pedir à esteira uma versão sem perdas de verdade"),
                    false,
                    v,
                    cx,
                    Acao::Config(AcaoConfig::MelhorarConferidos(vec![caminho.clone()])),
                )
            };
            linhas.push(Linha {
                titulo: nome.clone(),
                sub: porque.clone(),
                el: div()
                    .id(("cfg_conf", i))
                    .px(px(16.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(ico(icone, 16.0, cor))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(tipo(div(), t().tipo.callout).truncate().child(nome))
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .text_color(v.tenue())
                                    .truncate()
                                    .child(format!("{rotulo} · {pasta} · {porque}")),
                            ),
                    )
                    .child(div().flex().gap(px(6.0)).child(melhorar).child(buscar).child(abrir))
                    .into_any_element(),
            });
        }
        linhas
    }

    /// Como as listas aparecem: capas, linhas, colunas, busca, repetidas, rolagem.
    fn linhas_barra(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Linha> {
        let cfg = self.motor.config();
        let onda = self.op_cfg(
            "cfg_onda",
            "waves",
            tr!("Onda na linha do tempo"),
            tr!("A parte já tocada ondula enquanto a música toca e fica reta na pausa"),
            Chave::BarraOnda,
            v,
            cx,
        );
        let grossas = self.op_cfg(
            "cfg_grossas",
            "sliders-horizontal",
            tr!("Barras grossas"),
            tr!("Linha do tempo e volume mais altos, mais fáceis de pegar com o mouse"),
            Chave::BarrasGrossas,
            v,
            cx,
        );
        let vis = self.op_cfg(
            "cfg_vis",
            "audio-lines",
            tr!("Visualizador"),
            tr!("O som desenhado ao lado do título, na cor de destaque. Clicar nele troca o estilo"),
            Chave::Visualizador,
            v,
            cx,
        );
        let mut linhas = vec![onda, grossas, vis];
        if cfg.interface.visualizador {
            let icones = ["flame", "activity", "chart-no-axes-column"];
            let op: Vec<(&'static str, &'static str)> = crate::render::visual::ESTILOS_VIS
                .iter()
                .zip(icones)
                .map(|((_, r), i)| (i, *r))
                .collect();
            let i_est = crate::render::visual::ESTILOS_VIS
                .iter()
                .position(|(k, _)| *k == cfg.interface.visualizador_estilo)
                .unwrap_or(0);
            let ac = crate::render::visual::ESTILOS_VIS
                .iter()
                .map(|(k, _)| c(AcaoConfig::EstiloVis(k)))
                .collect();
            let seg = self
                .segmentos("vis_estilo", &op, i_est, 104.0, ac, v, cx)
                .into_any_element();
            linhas.push(self.linha_cfg(
                "cfg_vis_estilo",
                "palette",
                tr!("Estilo do visualizador"),
                tr!("Chamas espelhadas, um contorno suave ou barras"),
                Some(seg),
                None,
                v,
                cx,
            ));
            const FPS: [(u32, &str); 3] = [(10, "10"), (30, "30"), (60, "60")];
            let i_fps = FPS
                .iter()
                .position(|(f, _)| *f == cfg.interface.visualizador_fps)
                .unwrap_or(1);
            let op: Vec<(&'static str, &'static str)> = FPS.iter().map(|(_, r)| ("gauge", *r)).collect();
            let ac = FPS.iter().map(|(f, _)| c(AcaoConfig::FpsVis(*f))).collect();
            let seg = self
                .segmentos("vis_fps", &op, i_fps, 72.0, ac, v, cx)
                .into_any_element();
            linhas.push(self.linha_cfg(
                "cfg_vis_fps",
                "gauge",
                tr!("Quadros por segundo"),
                tr!("Mais quadros deixam o movimento mais liso e gastam um pouco mais de bateria"),
                Some(seg),
                None,
                v,
                cx,
            ));
        }
        linhas
    }

    fn linhas_listas(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Linha> {
        let cfg = self.motor.config();
        const CAPAS: [(&str, &str); 3] = [
            ("pequena", tr_chave!("Pequenas")),
            ("media", tr_chave!("Médias")),
            ("grande", tr_chave!("Grandes")),
        ];
        let i_capa = CAPAS.iter().position(|(k, _)| *k == cfg.vista.capa).unwrap_or(1);
        let op: Vec<(&'static str, &'static str)> = CAPAS.iter().map(|(_, n)| ("image", *n)).collect();
        let ac = CAPAS.iter().map(|(k, _)| c(AcaoConfig::Capa(k))).collect();
        let seg = self
            .segmentos("capa_tam", &op, i_capa, 104.0, ac, v, cx)
            .into_any_element();
        let capas = self.linha_cfg(
            "cfg_capas",
            "layout-grid",
            tr!("Capas nas grades"),
            tr!("Álbuns, artistas e gêneros: menores cabem mais por linha"),
            Some(seg),
            None,
            v,
            cx,
        );
        let i_pl = CAPAS
            .iter()
            .position(|(k, _)| *k == cfg.vista.capa_playlist)
            .unwrap_or(1);
        let op: Vec<(&'static str, &'static str)> = CAPAS.iter().map(|(_, n)| ("list-music", *n)).collect();
        let ac = CAPAS.iter().map(|(k, _)| c(AcaoConfig::CapaPlaylist(k))).collect();
        let seg = self
            .segmentos("capa_pl", &op, i_pl, 104.0, ac, v, cx)
            .into_any_element();
        let capa_pl = self.linha_cfg(
            "cfg_capa_pl",
            "list-music",
            tr!("Capa das playlists"),
            tr!("O mosaico no alto de cada playlist aberta"),
            Some(seg),
            None,
            v,
            cx,
        );
        let compactas = self.op_cfg(
            "cfg_compactas",
            "rows-3",
            tr!("Lista de faixas compacta"),
            tr!("Linhas mais baixas e sem miniatura da capa; cabe o dobro na tela"),
            Chave::FaixasCompactas,
            v,
            cx,
        );
        // colunas: fichas que ligam e desligam
        let mut fichas = div().flex().flex_wrap().gap(px(8.0));
        for (i, &(k, _, rotulo, _, _)) in crate::render::COLUNAS.iter().enumerate() {
            let ligada = Chave::Coluna(k).ler(&cfg);
            let kh = format!("h_colf{i}");
            let h = self.v(&kh, 0.0);
            let kl = format!("lig_colf{i}");
            self.alvo(&kl, "snappy", if ligada { 1.0 } else { 0.0 });
            let l = self.v(&kl, 0.0).clamp(0.0, 1.0);
            fichas = fichas.child(
                tipo(div(), t().tipo.callout)
                    .id(SharedString::from(format!("colf{i}")))
                    .h(px(30.0))
                    .px(px(12.0))
                    .rounded_full()
                    .border_1()
                    .border_color(hsla(cor::misturar(
                        com_alfa(v.p.outline, 1.0),
                        com_alfa(v.acento, 0.7),
                        l,
                    )))
                    .bg(hsla(cor::misturar(
                        com_alfa(v.p.text, 0.04 + 0.04 * h),
                        com_alfa(v.acento, 0.16 + 0.06 * h),
                        l,
                    )))
                    .text_color(hsla(cor::misturar(v.p.text_muted, v.p.text, l)))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .when(ligada, |d| d.child(ico("check", 13.0, v.ac())))
                    .child(i18n::tr(rotulo))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&format!("h_colf{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&c(AcaoConfig::Alternar(Chave::Coluna(k))), w, cx);
                    })),
            );
        }
        let mut colunas = self.linha_cfg(
            "cfg_colunas",
            "columns-3",
            tr!("Colunas da lista de faixas"),
            tr!("O título fica sempre. Também dá para trocar com o botão direito no cabeçalho da lista"),
            None,
            None,
            v,
            cx,
        );
        colunas.el = div()
            .flex()
            .flex_col()
            .child(colunas.el)
            .child(div().pl(px(54.0)).pr(px(10.0)).pb(px(12.0)).child(fichas))
            .into_any_element();
        let aprox = self.op_cfg(
            "cfg_aprox",
            "spell-check",
            tr!("Busca que perdoa erros"),
            tr!("“Beethovn” acha Beethoven: uma letra errada, sobrando ou trocada (palavras de 4 letras ou mais)"),
            Chave::BuscaAproximada,
            v,
            cx,
        );
        let dup = self.op_cfg(
            "cfg_dup",
            "copy-minus",
            tr!("Esconder faixas repetidas"),
            tr!("Mesma música em vários álbuns aparece uma vez na lista de faixas, a de melhor qualidade"),
            Chave::EsconderDuplicadas,
            v,
            cx,
        );
        let pular = self.op_cfg(
            "cfg_pular",
            "locate-fixed",
            tr!("Ir até a faixa tocando"),
            tr!("Ao abrir a lista de faixas ela rola até a que está tocando. Ctrl+J faz isso a qualquer hora"),
            Chave::PularParaTocando,
            v,
            cx,
        );
        let lembrar = self.op_cfg(
            "cfg_lembrar_rol",
            "history",
            tr!("Lembrar onde cada lista estava"),
            tr!("Voltar a uma tela, ou reabrir o app, deixa a lista onde você parou"),
            Chave::LembrarRolagem,
            v,
            cx,
        );
        vec![capas, capa_pl, compactas, colunas, aprox, dup, pular, lembrar]
    }

    fn blocos_reproducao(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        let cfg = self.motor.config();
        let excl = self.inst.exclusivo;
        let nome_saida = if cfg.audio.dispositivo.is_empty() {
            tr!("Padrão do Windows").to_owned()
        } else {
            self.player
                .dispositivos()
                .into_iter()
                .find(|d| d.id == cfg.audio.dispositivo)
                .map(|d| d.nome)
                .unwrap_or_else(|| tr!("Saída escolhida (desligada agora)").into())
        };
        let sel = self
            .seletor("cfg_saida_sel", nome_saida, c(AcaoConfig::MenuSaida), v, cx)
            .into_any_element();
        let saida = self.linha_cfg(
            "cfg_saida",
            "speaker",
            tr!("Saída"),
            tr!("Onde o som toca"),
            Some(sel),
            None,
            v,
            cx,
        );
        let sw = self.chave_liga("exclusivo", excl, true, v).into_any_element();
        let exclusivo = self.linha_cfg(
            "cfg_exclusivo",
            "audio-waveform",
            tr!("Modo exclusivo"),
            tr!("Fala direto com a placa: bit-perfect quando o volume está em 100% e nada mexe no som"),
            Some(sw),
            Some(Acao::AlternarExclusivo),
            v,
            cx,
        );
        let sw = self
            .chave_liga("manter_taxa", self.inst.manter_taxa, true, v)
            .into_any_element();
        let taxa = self.linha_cfg(
            "cfg_manter_taxa",
            "gauge",
            tr!("Manter a taxa entre faixas"),
            tr!("Sem intervalo quando a taxa muda; essas faixas deixam de ser bit-perfect"),
            Some(sw),
            Some(Acao::AlternarManterTaxa),
            v,
            cx,
        );
        let agora = self
            .inst
            .saida
            .as_ref()
            .map(|s| s.caminho.last().map(|e| e.rotulo()).unwrap_or_default())
            .unwrap_or_else(|| tr!("Nada tocando agora").into());
        let agora_el = tipo(div(), t().tipo.callout)
            .text_color(v.fraco())
            .font_features(tnum())
            .child(agora)
            .into_any_element();
        let agora = self.linha_cfg(
            "cfg_saida_agora",
            "activity",
            tr!("Saída agora"),
            "",
            Some(agora_el),
            None,
            v,
            cx,
        );

        // transições
        let cross_ligado = Chave::Crossfade.ler(&cfg);
        let mut cross = self.op_cfg(
            "cfg_crossfade",
            "blend",
            tr!("Crossfade"),
            tr!("Uma faixa some enquanto a próxima entra. Desligado: sem intervalo nenhum"),
            Chave::Crossfade,
            v,
            cx,
        );
        let d = self.deslizador("sl_cross", Ajuste::Crossfade, 260.0, cross_ligado, v, cx);
        cross.el = div()
            .flex()
            .flex_col()
            .child(cross.el)
            .child(div().pl(px(54.0)).pr(px(10.0)).pb(px(12.0)).child(d))
            .into_any_element();
        let lembrar = self.op_cfg(
            "cfg_lembrar",
            "history",
            tr!("Voltar de onde parou"),
            tr!("Ao abrir, a fila e a posição de quando fechou"),
            Chave::LembrarSessao,
            v,
            cx,
        );

        // ReplayGain
        let modos = [("", tr!("Desligado")), ("", tr!("Por faixa")), ("", tr!("Por álbum"))];
        let i_modo = match cfg.audio.replaygain.as_str() {
            "faixa" => 1,
            "album" | "álbum" => 2,
            _ => 0,
        };
        let acoes = vec![
            c(AcaoConfig::ModoRg("desligado")),
            c(AcaoConfig::ModoRg("faixa")),
            c(AcaoConfig::ModoRg("album")),
        ];
        let seg = self
            .segmentos("rg", &modos, i_modo, 92.0, acoes, v, cx)
            .into_any_element();
        let rg = self.linha_cfg(
            "cfg_rg",
            "equal",
            tr!("Volume igual (ReplayGain)"),
            tr!("Usa as tags de ReplayGain para tocar tudo no mesmo volume. Por álbum preserva a dinâmica do disco"),
            Some(seg),
            None,
            v,
            cx,
        );
        let rg_ligado = i_modo > 0;
        let mut preamp = self.linha_cfg(
            "cfg_preamp",
            "volume-2",
            tr!("Pré-amplificação"),
            tr!("Somada às faixas que têm ReplayGain"),
            None,
            None,
            v,
            cx,
        );
        let d = self.deslizador("sl_preamp", Ajuste::Preamp, 260.0, rg_ligado, v, cx);
        preamp.el = div()
            .flex()
            .flex_col()
            .child(preamp.el)
            .child(div().pl(px(54.0)).pr(px(10.0)).pb(px(12.0)).child(d))
            .into_any_element();
        let corte = self.op_cfg(
            "cfg_corte",
            "shield",
            tr!("Evitar distorção"),
            tr!("Nunca deixa o pico passar do máximo, mesmo com a pré-amplificação"),
            Chave::EvitarCorte,
            v,
            cx,
        );

        // equalizador
        let eq_ligado = cfg.audio.eq_ligado;
        let mut eq = self.op_cfg(
            "cfg_eq",
            "sliders-horizontal",
            tr!("Equalizador"),
            if !cfg.audio.eq_parametrico.is_empty() {
                tr!("Paramétrico: arraste os pontos (frequência e ganho); a roda do mouse num ponto muda o Q; dois cliques criam um filtro")
            } else if excl {
                tr!("No modo exclusivo com tudo plano, o som continua bit-perfect")
            } else {
                tr!("Paramétrico: escolha um predefinido, importe do AutoEQ ou arraste os pontos")
            },
            Chave::EqLigado,
            v,
            cx,
        );
        let nome_pre = if cfg.audio.eq_predefinido.is_empty() {
            tr!("Personalizado").to_owned()
        } else {
            i18n::traduzir(&cfg.audio.eq_predefinido)
        };
        let pre = self.seletor("cfg_eq_pre", nome_pre, c(AcaoConfig::MenuPredefinido), v, cx);
        let zerar = self.botao(
            "cfg_eq_zerar",
            Some("rotate-ccw"),
            tr!("Zerar"),
            false,
            v,
            cx,
            c(AcaoConfig::ZerarEq),
        );
        let autoeq = self
            .botao(
                "cfg_eq_autoeq",
                Some("headphones"),
                tr!("AutoEQ"),
                false,
                v,
                cx,
                c(AcaoConfig::MenuAutoEq),
            )
            // o menu abre embaixo do botão, no ponto do clique
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|me, e: &MouseDownEvent, _, _| {
                    me.ponto_menu = (f32::from(e.position.x), f32::from(e.position.y));
                }),
            );
        let bandas = self.editor_eq(eq_ligado, v, cx);
        eq.el = div()
            .flex()
            .flex_col()
            .child(eq.el)
            .child(
                div()
                    .px(px(14.0))
                    .pb(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .opacity(if eq_ligado { 1.0 } else { 0.6 })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(pre)
                            .child(zerar)
                            .child(div().flex_1())
                            .child(autoeq),
                    )
                    .child(bandas),
            )
            // soltar um .txt do AutoEQ em cima do cartão importa o perfil
            .id("cfg_eq_soltar")
            .rounded(px(12.0))
            .border_2()
            .border_color(gpui_kit::transparent_black())
            .drag_over::<gpui_kit::ExternalPaths>({
                let borda = v.acento;
                move |s, _, _, _| {
                    s.border_color(hsla(com_alfa(borda, 0.8)))
                        .bg(hsla(com_alfa(borda, 0.06)))
                }
            })
            .on_drop(cx.listener(|me, p: &gpui_kit::ExternalPaths, w, cx| {
                if let Some(arq) = p.paths().first() {
                    me.executar(&c(AcaoConfig::AutoEqDe(arq.clone())), w, cx);
                }
            }))
            .into_any_element();

        vec![
            Bloco {
                titulo: tr!("Saída"),
                linhas: vec![saida, exclusivo, taxa, agora],
            },
            Bloco {
                titulo: tr!("Entre as faixas"),
                linhas: vec![cross, lembrar],
            },
            Bloco {
                titulo: tr!("Volume igual"),
                linhas: vec![rg, preamp, corte],
            },
            Bloco {
                titulo: tr!("Equalizador"),
                linhas: vec![eq],
            },
        ]
    }

    fn blocos_tocando(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        let album = self.op_cfg(
            "cfg_mostrar_album",
            "disc-3",
            tr!("Mostrar o álbum"),
            tr!("Embaixo do artista"),
            Chave::MostrarAlbum,
            v,
            cx,
        );
        let ano = self.op_cfg(
            "cfg_mostrar_ano",
            "calendar",
            tr!("Mostrar o ano"),
            tr!("Ao lado do álbum"),
            Chave::MostrarAno,
            v,
            cx,
        );
        let controles = self.op_cfg(
            "cfg_controles",
            "mouse-pointer",
            tr!("Controles sempre à vista na capa cheia"),
            tr!("Senão, somem quando o mouse para e voltam quando ele mexe"),
            Chave::ControlesSempre,
            v,
            cx,
        );
        let parar = self.op_cfg(
            "cfg_parar",
            "square",
            tr!("Botão parar"),
            tr!("Na barra de reprodução, ao lado de tocar"),
            Chave::BotaoParar,
            v,
            cx,
        );
        let palavra = self.op_cfg(
            "cfg_palavra",
            "text-cursor",
            tr!("Acender palavra por palavra"),
            tr!("Nas letras com tempo por palavra. Desligado: a linha inteira de uma vez"),
            Chave::LetraPalavra,
            v,
            cx,
        );
        let mut tamanho = self.linha_cfg(
            "cfg_letra_tam",
            "a-large-small",
            tr!("Tamanho da letra"),
            tr!("No tocando agora e na capa cheia"),
            None,
            None,
            v,
            cx,
        );
        let d = self.deslizador("sl_letra", Ajuste::LetraTamanho, 260.0, true, v, cx);
        tamanho.el = div()
            .flex()
            .flex_col()
            .child(tamanho.el)
            .child(div().pl(px(54.0)).pr(px(10.0)).pb(px(12.0)).child(d))
            .into_any_element();
        let estrelas = self.op_cfg(
            "cfg_estrelas",
            "star",
            tr!("Mostrar as estrelas"),
            tr!("Nas listas, no tocando agora e no menu"),
            Chave::MostrarEstrelas,
            v,
            cx,
        );
        let amei = self.op_cfg(
            "cfg_amei",
            "heart",
            tr!("Mostrar o “amei”"),
            tr!("O coração no tocando agora, na barra e no menu"),
            Chave::MostrarAmei,
            v,
            cx,
        );
        let gravar = self.op_cfg(
            "cfg_gravar",
            "file-pen",
            tr!("Gravar as estrelas nos arquivos"),
            tr!("RATING nos FLAC e Ogg, POPM nos MP3 e WAV. O áudio não muda; o banco guarda sempre"),
            Chave::GravarNosArquivos,
            v,
            cx,
        );
        let topo = self.op_cfg(
            "cfg_mini_topo",
            "pin",
            tr!("Sempre por cima"),
            tr!("O miniplayer fica na frente das outras janelas. O alfinete no próprio mini também troca"),
            Chave::MiniNoTopo,
            v,
            cx,
        );
        let travado = self.op_cfg(
            "cfg_mini_trava",
            "lock",
            tr!("Travar a posição"),
            tr!("O miniplayer não sai do lugar ao arrastar a capa; bom para não mexer sem querer"),
            Chave::MiniTravado,
            v,
            cx,
        );
        let i_est = if self.motor.config().tocando.mini_estilo == "capa" {
            1
        } else {
            0
        };
        let op: Vec<(&'static str, &'static str)> =
            vec![("picture-in-picture-2", tr!("Barra")), ("square", tr!("Capa"))];
        let ac = vec![c(AcaoConfig::MiniEstilo("barra")), c(AcaoConfig::MiniEstilo("capa"))];
        let seg = self
            .segmentos("mini_estilo", &op, i_est, 92.0, ac, v, cx)
            .into_any_element();
        let estilo = self.linha_cfg(
            "cfg_mini_estilo",
            "picture-in-picture-2",
            tr!("Formato"),
            if i_est == 1 {
                tr!("A capa grande; os controles aparecem com o mouse em cima")
            } else {
                tr!("Capa pequena, nome e controles lado a lado")
            },
            Some(seg),
            None,
            v,
            cx,
        );
        let sempre = self.op_cfg(
            "cfg_mini_sempre",
            "text-quote",
            tr!("Nome da música sempre à vista"),
            tr!("No formato capa, o título e o artista não somem quando o mouse sai"),
            Chave::MiniSempreMusica,
            v,
            cx,
        );
        let mut opac = self.linha_cfg(
            "cfg_mini_opac",
            "blend",
            tr!("Opacidade"),
            tr!("O mini fica translúcido parado e inteiro com o mouse em cima"),
            None,
            None,
            v,
            cx,
        );
        let d = self.deslizador("sl_mini_opac", Ajuste::MiniOpacidade, 260.0, true, v, cx);
        opac.el = div()
            .flex()
            .flex_col()
            .child(opac.el)
            .child(div().pl(px(54.0)).pr(px(10.0)).pb(px(12.0)).child(d))
            .into_any_element();
        let sempre = if i_est == 1 {
            sempre
        } else {
            Linha {
                titulo: sempre.titulo,
                sub: sempre.sub,
                el: Self::desligado("mini_sempre_off", sempre.el, tr!("Só vale no formato capa")).into_any_element(),
            }
        };
        vec![
            Bloco {
                titulo: tr!("Tocando agora"),
                linhas: vec![album, ano, controles, parar],
            },
            Bloco {
                titulo: tr!("Letras"),
                linhas: vec![palavra, tamanho],
            },
            Bloco {
                titulo: tr!("Avaliação"),
                linhas: vec![estrelas, amei, gravar],
            },
            Bloco {
                titulo: tr!("Miniplayer"),
                linhas: vec![estilo, sempre, opac, topo, travado],
            },
        ]
    }

    fn blocos_servicos(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        let (contas, fundo, _) = self.linhas_servicos(v, cx);
        let nomes_c = [
            (tr!("Last.fm"), tr!("scrobbling amei perfil conta")),
            (tr!("ListenBrainz"), tr!("escutas scrobbling conta")),
            (tr!("Discord"), tr!("ouvindo perfil rich presence")),
        ];
        let nomes_f = [
            (tr!("Letras que faltam"), tr!("LRCLIB baixar letras online")),
            (tr!("Fotos e resumos dos artistas"), tr!("Wikipédia imagens artistas")),
            (tr!("Dados dos álbuns"), tr!("MusicBrainz metadados")),
            (tr!("Capas que faltam"), tr!("Cover Art Archive baixar capas")),
        ];
        vec![
            Bloco {
                titulo: tr!("Contas"),
                linhas: contas
                    .into_iter()
                    .zip(nomes_c)
                    .map(|(e, (t, s))| Self::embrulhar(e, t, s))
                    .collect(),
            },
            Bloco {
                titulo: tr!("Em segundo plano · só no computador"),
                linhas: fundo
                    .into_iter()
                    .zip(nomes_f)
                    .map(|(e, (t, s))| Self::embrulhar(e, t, s))
                    .collect(),
            },
            Bloco {
                titulo: tr!("Letras"),
                linhas: vec![self.linha_letras_massa(v, cx)],
            },
        ]
    }

    fn blocos_sistema(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        use crate::servicos_ui::{AcaoServico, Opcao};
        let cfg0 = self.motor.config();
        let icone = cfg0.sistema.icone_na_bandeja;
        // (id, ícone, título, explicação, palavras extras da busca, opção, habilitada)
        let portatil = crate::sistema::PORTATIL.load(std::sync::atomic::Ordering::Relaxed);
        let defs: [(&'static str, &'static str, &str, &str, &str, Opcao, bool); 6] = [
            (
                "cfg_iniciar",
                "power",
                tr!("Iniciar com o Windows"),
                if portatil {
                    tr!("Não vale no modo portátil")
                } else {
                    tr!("Abre minimizado ao entrar no Windows")
                },
                tr!("autostart inicializar login entrar"),
                Opcao::IniciarComWindows,
                !portatil,
            ),
            (
                "cfg_midia",
                "audio-lines",
                tr!("Controles de mídia do Windows"),
                tr!("Teclas de mídia, painel de volume e tela de bloqueio"),
                "smtc",
                Opcao::Midia,
                true,
            ),
            (
                "cfg_icone",
                "app-window",
                tr!("Ícone na área de notificação"),
                tr!("Clique mostra ou esconde; botão direito, os controles"),
                tr!("bandeja tray"),
                Opcao::Icone,
                true,
            ),
            (
                "cfg_min",
                "minimize-2",
                tr!("Minimizar para a área de notificação"),
                tr!("Some da barra de tarefas e fica só o ícone"),
                tr!("bandeja tray"),
                Opcao::Minimizar,
                icone,
            ),
            (
                "cfg_fechar",
                "x",
                tr!("Fechar para a área de notificação"),
                tr!("A música continua; “Sair” no ícone encerra"),
                tr!("bandeja tray"),
                Opcao::Fechar,
                icone,
            ),
            (
                "cfg_inverter",
                "contrast",
                tr!("Ícone escuro"),
                tr!("Para barras de tarefas claras"),
                tr!("bandeja inverter cor"),
                Opcao::Inverter,
                icone,
            ),
        ];
        let mut windows = Vec::new();
        for (id, ic, titulo, sub, extra, o, hab) in defs {
            let sw = self.chave_liga(id, o.ler(&cfg0), hab, v).into_any_element();
            let mut l = self.linha_cfg(
                id,
                ic,
                titulo,
                sub,
                Some(sw),
                hab.then_some(Acao::Servico(AcaoServico::Alternar(o))),
                v,
                cx,
            );
            if !hab {
                l.el = div().opacity(0.55).child(l.el).into_any_element();
                l.sub = trf!("{a0} · precisa do ícone na área de notificação", a0 = l.sub);
            }
            l.sub = format!("{} {extra}", l.sub);
            windows.push(l);
        }
        // a capa no ícone da barra de tarefas e o selo que diz que é o Audiophile
        let capa_icone = cfg0.sistema.capa_no_icone;
        let sw = self
            .chave_liga("cfg_capa_icone", capa_icone, true, v)
            .into_any_element();
        windows.push(self.linha_cfg(
            "cfg_capa_icone",
            "disc-3",
            tr!("Capa no ícone da barra de tarefas"),
            tr!("O ícone do Audiophile mostra a capa do que está tocando; numa playlist, o mosaico dela"),
            Some(sw),
            Some(Acao::Servico(AcaoServico::Alternar(Opcao::CapaNoIcone))),
            v,
            cx,
        ));
        let selos = ["nenhum", "ambar", "app"];
        let i_selo = selos.iter().position(|s| *s == cfg0.sistema.selo_no_icone).unwrap_or(2);
        let seg_selo = self
            .segmentos(
                "cfg_selo",
                &[("", tr!("Só a capa")), ("", tr!("Bolinha")), ("", tr!("Símbolo"))],
                i_selo,
                84.0,
                selos.iter().map(|s| Acao::Servico(AcaoServico::SeloIcone(s))).collect(),
                v,
                cx,
            )
            .into_any_element();
        let mut l = self.linha_cfg(
            "cfg_selo_icone",
            "circle",
            tr!("Selo na capa do ícone"),
            if capa_icone {
                tr!("No canto de baixo: uma bolinha âmbar ou o símbolo do app, para achar o Audiophile na barra")
            } else {
                tr!("Precisa da capa no ícone")
            },
            Some(seg_selo),
            None,
            v,
            cx,
        );
        if !capa_icone {
            l.el = div().opacity(0.55).child(l.el).into_any_element();
        }
        windows.push(l);
        let globais = cfg0.sistema.atalhos_globais;
        let sw = self.chave_liga("cfg_globais", globais, true, v).into_any_element();
        let liga_atalhos = self.linha_cfg(
            "cfg_globais",
            "keyboard",
            tr!("Atalhos globais"),
            if self.atalhos_ocupados.is_empty() || !globais {
                tr!("Funcionam mesmo com o app em segundo plano")
            } else {
                tr!("Funcionam mesmo com o app em segundo plano · alguns já são usados por outro programa")
            },
            Some(sw),
            Some(Acao::Servico(AcaoServico::Alternar(Opcao::Atalhos))),
            v,
            cx,
        );
        let cfg = self.motor.config();
        const IDS_A: [&str; 7] = [
            "atalho0", "atalho1", "atalho2", "atalho3", "atalho4", "atalho5", "atalho6",
        ];
        let mut atalhos = vec![liga_atalhos];
        for (i, nome) in ATALHOS.iter().enumerate() {
            let texto = atalho(&cfg, i);
            let ocupado = self.atalhos_ocupados.iter().any(|o| o.eq_ignore_ascii_case(&texto));
            let tamp = div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(ocupado, |d| {
                    d.child(
                        tipo(div(), t().tipo.caption)
                            .text_color(hsla(t().tom_erro))
                            .child(tr!("outro programa usa")),
                    )
                })
                .child(Self::tampinhas(&texto, false, v))
                .into_any_element();
            atalhos.push(self.linha_cfg(
                IDS_A[i],
                "keyboard",
                i18n::tr(nome),
                tr!("Clique para trocar"),
                Some(tamp),
                Some(c(AcaoConfig::Atalho(i))),
                v,
                cx,
            ));
        }
        let padrao = self.botao(
            "cfg_atalhos_padrao",
            Some("rotate-ccw"),
            tr!("Voltar aos padrões"),
            false,
            v,
            cx,
            c(AcaoConfig::AtalhosPadrao),
        );
        atalhos.push(Linha {
            titulo: tr!("Voltar aos padrões").into(),
            sub: "atalhos".into(),
            el: div().px(px(10.0)).py(px(10.0)).child(padrao).into_any_element(),
        });
        let atualizar = self.linhas_atualizacoes(v, cx);
        vec![
            Bloco {
                titulo: tr!("Windows"),
                linhas: windows,
            },
            Bloco {
                titulo: tr!("Atalhos"),
                linhas: atalhos,
            },
            Bloco {
                titulo: tr!("Instalação e atualizações"),
                linhas: atualizar,
            },
        ]
    }

    /// R8.8: instalar neste PC, procurar versões novas, baixar e instalar.
    fn linhas_atualizacoes(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Linha> {
        use crate::instalar_ui::{self as iu, Atualizacao};
        use engine::atualizacoes::{Estado, VERSAO};
        let cfg = self.motor.config().atualizacoes;
        let portatil = crate::sistema::PORTATIL.load(std::sync::atomic::Ordering::Relaxed) && !iu::em_teste();
        let mut linhas = Vec::new();

        let instalado = iu::rodando_instalado();
        let inst = match &instalado {
            Some(p) => self.linha_cfg(
                "cfg_instalado",
                "hard-drive",
                tr!("Instalado neste PC"),
                &trf!(
                    "Em {pasta} · desinstale pelo Windows, em Aplicativos instalados; seus dados ficam",
                    pasta = p.display().to_string()
                ),
                None,
                None,
                v,
                cx,
            ),
            None => {
                let b = (!portatil).then(|| {
                    self.botao(
                        "cfg_instalar",
                        Some("download"),
                        tr!("Instalar"),
                        true,
                        v,
                        cx,
                        c(AcaoConfig::InstalarAqui),
                    )
                    .into_any_element()
                });
                self.linha_cfg(
                    "cfg_instalar",
                    "hard-drive",
                    tr!("Instalar neste PC"),
                    if portatil {
                        tr!("Não vale no modo portátil")
                    } else {
                        tr!("Copia o app para a sua pasta de programas, põe no Menu Iniciar e em Aplicativos instalados. Não pede administrador")
                    },
                    b,
                    None,
                    v,
                    cx,
                )
            }
        };
        linhas.push(inst);
        linhas.push(self.op_cfg(
            "cfg_atu_verificar",
            "refresh-cw",
            tr!("Procurar versões novas ao abrir"),
            tr!("Só avisa; baixar e instalar é sempre você quem pede"),
            Chave::AtualizacoesVerificar,
            v,
            cx,
        ));
        linhas.push(self.op_cfg(
            "cfg_atu_pre",
            "sparkles",
            tr!("Incluir pré-lançamentos"),
            tr!("Versões de teste, que chegam antes e podem ter defeitos"),
            Chave::PreLancamentos,
            v,
            cx,
        ));
        let tamp = tipo(div(), t().tipo.callout)
            .text_color(v.ac())
            .child(tr!("Mudar"))
            .into_any_element();
        let endereco = if cfg.endereco.trim().is_empty() {
            tr!("o oficial (audiophile-releases)").to_owned()
        } else {
            cfg.endereco.clone()
        };
        linhas.push(self.linha_cfg(
            "cfg_atu_endereco",
            "link",
            tr!("Endereço das atualizações"),
            &trf!("De onde vêm as versões novas · {e}", e = endereco),
            Some(tamp),
            Some(c(AcaoConfig::NovoItem(Lista::EnderecoAtualizacoes))),
            v,
            cx,
        ));

        let sub = match &self.atualizacao {
            Atualizacao::Nada => tr!("Ainda não procurou nesta sessão").to_owned(),
            Atualizacao::Procurando => tr!("Procurando…").to_owned(),
            Atualizacao::Achou(Ok(Estado::Desligado)) => tr!("Sem endereço de atualizações").to_owned(),
            Atualizacao::Achou(Ok(Estado::EmDia)) => tr!("Você já tem a versão mais nova").to_owned(),
            Atualizacao::Achou(Ok(Estado::Nova(l))) => {
                let mut s = if l.pre {
                    trf!("Pré-lançamento {v} disponível", v = l.versao)
                } else {
                    trf!("Versão {v} disponível", v = l.versao)
                };
                match &l.pacote {
                    Some(p) if p.sha256.is_none() => s.push_str(tr!(" · sem SHA-256 publicado: baixe pela página")),
                    Some(p) if p.tamanho > 0 => s.push_str(&format!(" · {:.0} MB", p.tamanho as f64 / 1_048_576.0)),
                    None => s.push_str(tr!(" · sem pacote para Windows")),
                    _ => {}
                }
                s
            }
            Atualizacao::Achou(Err(e)) => trf!("Não deu para procurar: {e}", e = e),
            Atualizacao::Baixando => tr!("Baixando e conferindo o pacote… o app recomeça sozinho").to_owned(),
            Atualizacao::Falhou(e) => trf!("Não deu para atualizar: {e}", e = e),
        };
        let nova = match &self.atualizacao {
            Atualizacao::Achou(Ok(Estado::Nova(l))) => Some((
                l.pacote.as_ref().is_some_and(|p| p.sha256.is_some()),
                !l.pagina.is_empty(),
            )),
            _ => None,
        };
        let ocupado = matches!(self.atualizacao, Atualizacao::Procurando | Atualizacao::Baixando);
        let mut botoes = div().flex().items_center().gap(px(8.0));
        if let Some((baixavel, pagina)) = nova {
            if pagina {
                botoes = botoes.child(self.botao(
                    "cfg_atu_notas",
                    Some("file-text"),
                    tr!("Notas"),
                    false,
                    v,
                    cx,
                    c(AcaoConfig::AtualizacoesPagina),
                ));
            }
            if baixavel && !portatil && !ocupado {
                botoes = botoes.child(self.botao(
                    "cfg_atu_baixar",
                    Some("download"),
                    tr!("Baixar e instalar"),
                    true,
                    v,
                    cx,
                    c(AcaoConfig::AtualizacoesBaixar),
                ));
            }
        }
        if !ocupado {
            botoes = botoes.child(self.botao(
                "cfg_atu_procurar",
                Some("refresh-cw"),
                tr!("Procurar agora"),
                nova.is_none(),
                v,
                cx,
                c(AcaoConfig::AtualizacoesProcurar),
            ));
        }
        linhas.push(self.linha_cfg(
            "cfg_atu_estado",
            "package",
            &trf!("Versão {v}", v = VERSAO),
            &sub,
            Some(botoes.into_any_element()),
            None,
            v,
            cx,
        ));
        // R9 (questionário R9, item 3): o pacote para mandar a quem for ajudar
        let b = self.botao(
            "cfg_diagnostico",
            Some("upload"),
            tr!("Exportar"),
            true,
            v,
            cx,
            c(AcaoConfig::Diagnostico),
        );
        linhas.push(self.linha_cfg(
            "cfg_diagnostico",
            "file-text",
            tr!("Pacote de diagnóstico"),
            tr!("Um .zip com logs, configuração e contagens, para mandar a quem for ajudar. Senhas, chaves e e-mails não vão"),
            Some(b.into_any_element()),
            None,
            v,
            cx,
        ));
        linhas
    }

    /// Aparelhos (R5.5): o canal, o pareamento, o nome do PC e as pastas que não vão.
    fn blocos_aparelhos(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        use crate::aparelhos_ui::AcaoAparelhos;
        let cfg = self.motor.config().rede;
        let ligado = self.motor.remoto().is_some();
        let sw = self
            .chave_liga("cfg_rede_ligada", cfg.ligada, true, v)
            .into_any_element();
        let canal = self.linha_cfg(
            "cfg_rede_ligada",
            "wifi",
            tr!("Conexão com o celular"),
            if cfg.ligada && !ligado {
                tr!("Ligado, mas não subiu (veja o registro)")
            } else {
                tr!("O celular pareia, toca a coleção do PC, pede álbuns e controla o player")
            },
            Some(sw),
            Some(Acao::Aparelhos(AcaoAparelhos::LigarCanal(!cfg.ligada))),
            v,
            cx,
        );
        let aceitar = self.op_cfg(
            "cfg_rede_aceitar",
            "qr-code",
            tr!("Aceitar pareamento"),
            tr!("Desligado, só os aparelhos já pareados conectam"),
            Chave::AceitarPareamento,
            v,
            cx,
        );
        let nome = if cfg.nome.is_empty() {
            tr!("O nome do computador").to_owned()
        } else {
            cfg.nome.clone()
        };
        let tamp = tipo(div(), t().tipo.callout)
            .text_color(v.ac())
            .child(tr!("Mudar"))
            .into_any_element();
        let nome = self.linha_cfg(
            "cfg_rede_nome",
            "laptop",
            tr!("Nome do PC"),
            &trf!("Como o aparelho mostra este computador · {nome}", nome = nome),
            Some(tamp),
            Some(c(AcaoConfig::NovoItem(Lista::NomePc))),
            v,
            cx,
        );
        let abrir = self.linha_cfg(
            "cfg_rede_tela",
            "smartphone",
            tr!("Aparelhos pareados"),
            tr!("Permitir, permissões e o que vai para cada um (Ctrl D)"),
            None,
            Some(Acao::Ir(crate::app::Tela::Aparelhos)),
            v,
            cx,
        );
        use engine::streaming::PcAcordado;
        let st = self.motor.config().streaming;
        const QUANDO: [PcAcordado; 3] = [PcAcordado::Sempre, PcAcordado::Ouvindo, PcAcordado::Nunca];
        let seg = self
            .segmentos(
                "acordado",
                &[
                    ("", tr!("Com o app aberto")),
                    ("", tr!("Só ouvindo")),
                    ("", tr!("Nunca")),
                ],
                QUANDO.iter().position(|q| *q == st.pc_acordado).unwrap_or(0),
                132.0,
                QUANDO.iter().map(|q| c(AcaoConfig::PcAcordado(*q))).collect(),
                v,
                cx,
            )
            .into_any_element();
        let acordado = self.linha_cfg(
            "cfg_pc_acordado",
            "laptop",
            tr!("PC acordado"),
            tr!("O PC não dorme, para o celular ouvir; a tela pode apagar. Na bateria, só enquanto um aparelho ouve"),
            Some(seg),
            None,
            v,
            cx,
        );
        const GB: [u32; 4] = [2, 5, 10, 20];
        let mut opcoes = GB.to_vec();
        if !opcoes.contains(&st.cache_gb) {
            opcoes.push(st.cache_gb);
            opcoes.sort_unstable();
        }
        let nomes: Vec<(&'static str, String)> = opcoes.iter().map(|n| ("", format!("{n} GB"))).collect();
        let seg = self
            .segmentos_prontos(
                "cache_ouvir",
                &nomes,
                opcoes.iter().position(|n| *n == st.cache_gb).unwrap_or(0),
                64.0,
                opcoes.iter().map(|n| c(AcaoConfig::CacheDoStreaming(*n))).collect(),
                v,
                cx,
            )
            .into_any_element();
        let limpar = self
            .botao(
                "cfg_cache_ouvir_x",
                Some("trash-2"),
                tr!("Esvaziar"),
                false,
                v,
                cx,
                c(AcaoConfig::EsvaziarCacheDoStreaming),
            )
            .into_any_element();
        let usado = match self.cache_ouvir {
            Some((quando, n)) if quando.elapsed().as_secs() < 5 => n,
            _ => {
                let n = self.motor.cache_de_ouvir_bytes();
                self.cache_ouvir = Some((Instant::now(), n));
                n
            }
        } as f64
            / 1_048_576.0;
        let cache = self.linha_cfg(
            "cfg_cache_ouvir",
            "database",
            tr!("Espaço das conversões"),
            &trf!(
                "As versões leves feitas para o celular ficam prontas para a próxima vez · {mb} MB em uso",
                mb = usado.ceil() as u64
            ),
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(seg)
                    .child(limpar)
                    .into_any_element(),
            ),
            None,
            v,
            cx,
        );
        let mudar = tipo(div(), t().tipo.callout)
            .text_color(v.ac())
            .child(tr!("Mudar"))
            .into_any_element();
        let situacao = match self.motor.remoto().and_then(|r| r.servidor().relay_ligado()) {
            _ if cfg.relay.is_empty() => {
                tr!("Quando não há caminho direto, a música passa cifrada pelos relays públicos. Quem tem um servidor pode usar o seu").to_owned()
            }
            Some(true) => trf!("{relay} · ligado", relay = cfg.relay),
            _ => trf!("{relay} · sem resposta por enquanto; os públicos ajudam", relay = cfg.relay),
        };
        let relay = self.linha_cfg(
            "cfg_relay",
            "server",
            tr!("Relay próprio"),
            &situacao,
            Some(mudar),
            Some(c(AcaoConfig::NovoItem(Lista::RelayProprio))),
            v,
            cx,
        );
        use sync::ipv6::Estado as Ipv6;
        let ipv6 = match &self.ipv6 {
            Some((quando, e)) if quando.elapsed().as_secs() < 5 => e.clone(),
            _ => {
                let e = match self.motor.remoto() {
                    Some(r) => r.servidor().ipv6(),
                    None => sync::ipv6::estado_sem_canal(),
                };
                self.ipv6 = Some((Instant::now(), e.clone()));
                e
            }
        };
        let texto = match &ipv6 {
            Ipv6::Funciona => {
                tr!(
                    "Funcionando: o celular pode chegar direto a este PC, mesmo quando a operadora divide o IPv4 entre clientes"
                )
            }
            Ipv6::DesligadoNaPlaca { .. } => {
                tr!(
                    "Desligado no Windows nesta placa de rede. Ligado, ajuda o celular a chegar direto ao PC, com som melhor fora de casa"
                )
            }
            Ipv6::DesligadoNoWindows => {
                tr!("Desligado no Windows inteiro, por uma configuração do sistema. O app não mexe nela")
            }
            Ipv6::SemEndereco => {
                tr!("Ligado no Windows, mas sem endereço: quem dá é o roteador ou a operadora")
            }
            Ipv6::NaoSei => tr!("Ainda não deu para conferir nesta rede"),
        };
        let ligar = match ipv6 {
            Ipv6::DesligadoNaPlaca { guid } => {
                let rotulo = if self.ipv6_ligando {
                    tr!("Esperando o Windows…")
                } else {
                    tr!("Ligar IPv6")
                };
                Some(
                    self.botao(
                        "cfg_ipv6_ligar",
                        Some("shield"),
                        rotulo,
                        false,
                        v,
                        cx,
                        c(AcaoConfig::LigarIpv6(guid)),
                    )
                    .into_any_element(),
                )
            }
            _ => None,
        };
        let ipv6 = self.linha_cfg("cfg_ipv6", "network", "IPv6", texto, ligar, None, v, cx);
        let ver = self
            .botao(
                "cfg_relay_guia",
                Some("external-link"),
                tr!("Abrir o guia"),
                false,
                v,
                cx,
                Acao::Servico(crate::servicos_ui::AcaoServico::AbrirUrl(
                    "https://github.com/Alamuto/audiophile-rs/blob/main/docs/FORA-DE-CASA.md".into(),
                )),
            )
            .into_any_element();
        let guia_relay = self.linha_cfg(
            "cfg_relay_ajuda",
            "book-open",
            tr!("Ouvir fora de casa"),
            tr!("Como o celular acha o PC, o Tailscale e como montar um relay próprio"),
            Some(ver),
            None,
            v,
            cx,
        );
        let ign = self.linha_cfg(
            "cfg_rede_ignorar",
            "folder-x",
            tr!("Pastas que não vão"),
            tr!("Pastas que nunca vão para o celular, mesmo com \"tudo\""),
            None,
            None,
            v,
            cx,
        );
        let ign_f = self.fichas(Lista::IgnorarRede, v, cx);
        let ign = Linha {
            titulo: ign.titulo,
            sub: ign.sub,
            el: div().flex().flex_col().child(ign.el).child(ign_f).into_any_element(),
        };
        vec![
            Bloco {
                titulo: tr!("Conexão"),
                linhas: vec![canal, aceitar, nome, abrir],
            },
            Bloco {
                titulo: tr!("Ouvir no celular"),
                linhas: vec![acordado, cache],
            },
            Bloco {
                titulo: tr!("Fora de casa"),
                linhas: vec![ipv6, relay, guia_relay],
            },
            Bloco {
                titulo: tr!("Baixado no celular"),
                linhas: vec![ign],
            },
        ]
    }

    /// Esteira (R4.8): pastas, conferência, conversão, metadados e curadoria.
    fn blocos_esteira(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        use crate::esteira_ui::AcaoEsteira;
        let ee = |a: AcaoEsteira| Acao::Esteira(a);
        let cfg = self.motor.config().esteira;
        let ligada = self.motor.esteira_ligada();
        let sw = self
            .chave_liga("cfg_est_ligada", cfg.ligada, true, v)
            .into_any_element();
        let mut geral = vec![self.linha_cfg(
            "cfg_est_ligada",
            "zap",
            tr!("Esteira ligada"),
            if cfg.ligada && !ligada {
                tr!("Ligada, mas falta a coleção")
            } else {
                tr!("Busca, baixa, confere, organiza e converte sozinha")
            },
            Some(sw),
            Some(c(AcaoConfig::Alternar(Chave::Esteira("ligada")))),
            v,
            cx,
        )];
        let pastas: [(&'static str, &'static str, &str, &str, &std::path::Path, u8); 3] = [
            (
                "cfg_est_colecao",
                "library",
                tr!("Coleção"),
                tr!("Onde ficam os álbuns organizados"),
                &cfg.colecao,
                0,
            ),
            (
                "cfg_est_recebidos",
                "inbox",
                tr!("Recebidos"),
                tr!("Downloads do Soulseek e o que chega de fora"),
                &cfg.recebidos,
                1,
            ),
            (
                "cfg_est_prontos",
                "folder-clock",
                tr!("Para o celular"),
                tr!("As cópias leves que o celular guarda"),
                &cfg.prontos,
                2,
            ),
        ];
        // uma pasta só: a coleção e os recebidos seguem a pasta da coleção (Configurações › Coleção)
        let unica = !self.motor.config().biblioteca.colecao.as_os_str().is_empty();
        if unica {
            geral.push(self.linha_cfg(
                "cfg_est_unica",
                "folder",
                tr!("Pasta da coleção"),
                &trf!(
                    "{p} · o que você baixa chega organizado aqui (troque em Coleção)",
                    p = cfg.colecao.display().to_string()
                ),
                None,
                Some(c(AcaoConfig::Secao(Secao::Colecao))),
                v,
                cx,
            ));
        }
        for (id, ic, titulo, sub, caminho, qual) in pastas {
            if unica && qual < 2 {
                continue;
            }
            let vazio = caminho.as_os_str().is_empty();
            let texto = if vazio {
                trf!("{sub} · não escolhida", sub = sub)
            } else {
                format!("{sub} · {}", caminho.display())
            };
            let tamp = tipo(div(), t().tipo.callout)
                .text_color(v.ac())
                .child(if vazio { tr!("Escolher") } else { tr!("Trocar") })
                .into_any_element();
            geral.push(self.linha_cfg(
                id,
                ic,
                titulo,
                &texto,
                Some(tamp),
                Some(ee(AcaoEsteira::EscolherPasta(qual))),
                v,
                cx,
            ));
        }
        let ffmpeg = self.linha_cfg(
            "cfg_est_ffmpeg",
            "audio-lines",
            "ffmpeg",
            if core_pipeline::ffmpeg::achar().is_some() {
                tr!("Encontrado: o app também confere e converte APE, WMA e DSD")
            } else {
                tr!("Recomendado para APE, WMA e DSD. No terminal: winget install Gyan.FFmpeg, e reabra o app")
            },
            None,
            None,
            v,
            cx,
        );
        let conferir = vec![
            ffmpeg,
            self.op_cfg(
                "cfg_est_verificar",
                "shield-check",
                tr!("Conferir integridade"),
                tr!("Decodifica cada arquivo antes de organizar"),
                Chave::Esteira("verificar"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_falso",
                "audio-waveform",
                tr!("Detectar FLAC falso"),
                tr!("Olha o espectro atrás de corte de MP3"),
                Chave::Esteira("flac_falso"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_quar",
                "shield",
                tr!("Quarentena de FLAC falso"),
                tr!("Segura o álbum suspeito até você decidir"),
                Chave::Esteira("quarentena_flac_falso"),
                v,
                cx,
            ),
        ];
        use core_pipeline::conversao::formatos;
        let fmt_p = if cfg.formato_prontos.is_empty() {
            "opus"
        } else {
            cfg.formato_prontos.as_str()
        };
        let q_atual = if fmt_p == "opus" {
            cfg.taxa_opus.as_str()
        } else {
            cfg.qualidade_prontos.as_str()
        };
        let seg_taxa = self.seg_qualidade(
            "est_taxa",
            fmt_p,
            q_atual,
            |q| Acao::Esteira(AcaoEsteira::QualidadeProntos(q)),
            v,
            cx,
        );
        let capas = [500u32, 600, 800, 1000];
        let i_capa = capas.iter().position(|x| *x == cfg.capa_max).unwrap_or(1);
        let seg_capa = self
            .segmentos(
                "est_capa",
                &[("", "500"), ("", "600"), ("", "800"), ("", "1000")],
                i_capa,
                64.0,
                capas.iter().map(|x| ee(AcaoEsteira::CapaMax(*x))).collect(),
                v,
                cx,
            )
            .into_any_element();
        // o formato dos prontos (o que vai ao celular)
        let formatos_p = ["opus", "mp3", "m4a"];
        let i_fmt = formatos_p.iter().position(|x| *x == cfg.formato_prontos).unwrap_or(0);
        let seg_fmt = self
            .segmentos(
                "est_fmt",
                &[("", "Opus"), ("", "MP3"), ("", "AAC")],
                i_fmt,
                64.0,
                formatos_p.iter().map(|x| ee(AcaoEsteira::FormatoProntos(x))).collect(),
                v,
                cx,
            )
            .into_any_element();
        let converter = vec![
            self.linha_cfg(
                "cfg_est_fmt",
                "file-music",
                tr!("Formato para o celular"),
                tr!("O que vai para o celular; o Opus é o menor com a mesma qualidade"),
                Some(seg_fmt),
                None,
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_recomp",
                "refresh-cw",
                tr!("Recomprimir o que já tem perdas"),
                tr!("Desligado, um MP3 (às vezes a melhor edição achada) vai como está, sem perder mais qualidade"),
                Chave::Esteira("recomprimir_com_perdas"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_org",
                "folder-open",
                tr!("Organizar arquivos"),
                tr!("Artista / (ano) Álbum / 01 - Faixa"),
                Chave::Esteira("organizar_arquivos"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_gen",
                "tags",
                tr!("Pastas por gênero"),
                tr!("Uma pasta de gênero antes do artista"),
                Chave::Esteira("organizar_generos"),
                v,
                cx,
            ),
            self.linha_cfg(
                "cfg_est_taxa",
                "audio-lines",
                tr!("Qualidade para o celular"),
                &if fmt_p == "opus" {
                    tr!("kbps por canal par; 160 é transparente para quase todos").to_string()
                } else {
                    trf!(
                        "V0 e V2: taxa variável (V0 a melhor); padrão {q}",
                        q = formatos::qualidade_padrao(fmt_p)
                    )
                },
                Some(seg_taxa),
                None,
                v,
                cx,
            ),
            self.linha_cfg(
                "cfg_est_capa",
                "image",
                tr!("Capa embutida"),
                tr!("Lado máximo em pixels"),
                Some(seg_capa),
                None,
                v,
                cx,
            ),
        ];
        let horas = [3u32, 6, 12, 24];
        let i_h = horas
            .iter()
            .position(|h| (*h as f64 - cfg.wishlist_horas).abs() < 0.01)
            .unwrap_or(1);
        let seg_h = self
            .segmentos(
                "est_wish",
                &[("", tr!("3 h")), ("", tr!("6 h")), ("", tr!("12 h")), ("", tr!("24 h"))],
                i_h,
                64.0,
                horas.iter().map(|h| ee(AcaoEsteira::WishlistHoras(*h))).collect(),
                v,
                cx,
            )
            .into_any_element();
        let meta = vec![
            self.op_cfg(
                "cfg_est_meta",
                "sparkles",
                tr!("Completar metadados"),
                tr!("MusicBrainz e AcoustID preenchem o que falta"),
                Chave::Esteira("completar_metadados"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_rev",
                "file-pen",
                tr!("Revisar as incertas"),
                tr!("Abaixo de 80% de certeza, espera você aprovar"),
                Chave::Esteira("revisar_incertas"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_lrc",
                "text-quote",
                tr!("Letras em .lrc"),
                tr!("Uma ao lado de cada faixa"),
                Chave::Esteira("letras_lrc"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_lrc_on",
                "globe",
                tr!("Buscar letras na internet"),
                tr!("LRCLIB, quando o arquivo não tem"),
                Chave::Esteira("letras_online"),
                v,
                cx,
            ),
            self.linha_cfg(
                "cfg_est_wish",
                "star-plus",
                tr!("Wishlist"),
                tr!("De quanto em quanto tempo busca de novo"),
                Some(seg_h),
                None,
                v,
                cx,
            ),
        ];
        let rodar = self.botao(
            "cfg_est_curar",
            Some("refresh-cw"),
            tr!("Rodar agora"),
            false,
            v,
            cx,
            ee(AcaoEsteira::Curar(false)),
        );
        let lixeira = self.motor.lixeira();
        let curadoria = vec![
            self.op_cfg(
                "cfg_est_rem",
                "trash-2",
                tr!("Remoção propagada"),
                tr!("Apagou da coleção, sai do celular (lixeira por 30 dias)"),
                Chave::Esteira("remocao_propagada"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_bib",
                "database",
                tr!("Índice da coleção no celular"),
                tr!("Para o celular saber tudo o que existe no PC"),
                Chave::Esteira("biblioteca_json"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_pl",
                "list-music",
                tr!("Playlists nos dois sentidos"),
                tr!("As do app vão ao celular; as do celular voltam"),
                Chave::Esteira("playlists_celular"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_stats",
                "chart-bar",
                tr!("Estatísticas do PC"),
                tr!("O que você ouve aqui, para o celular somar"),
                Chave::Esteira("estatisticas_pc"),
                v,
                cx,
            ),
            self.op_cfg(
                "cfg_est_acordado",
                "sun",
                tr!("Manter o PC acordado"),
                tr!("Enquanto a esteira trabalha, o Windows não suspende"),
                Chave::Esteira("manter_acordado"),
                v,
                cx,
            ),
            self.linha_cfg(
                "cfg_est_lixeira",
                "folder-x",
                tr!("Lixeira"),
                &trf!("{a0} · abrir", a0 = lixeira.display()),
                Some(rodar.into_any_element()),
                Some(ee(AcaoEsteira::AbrirPasta(lixeira.clone()))),
                v,
                cx,
            ),
        ];
        // perfis de conversão (os do Audiophile em Python continuam valendo): rodam pelo `audiophile`
        const IDS_PERFIL: [&str; 8] = [
            "cfg_perfil0",
            "cfg_perfil1",
            "cfg_perfil2",
            "cfg_perfil3",
            "cfg_perfil4",
            "cfg_perfil5",
            "cfg_perfil6",
            "cfg_perfil7",
        ];
        let salvos = core_pipeline::conversao::perfis::carregar(&core_pipeline::conversao::perfis::caminho_padrao());
        let mut perfis = Vec::new();
        for (i, (nome, destinos)) in salvos.iter().enumerate().take(IDS_PERFIL.len()) {
            let sub = destinos
                .iter()
                .map(|d| {
                    let fora = if core_pipeline::conversao::perfis::unidade_presente(d.saida()) {
                        ""
                    } else {
                        tr!(" (unidade desconectada)")
                    };
                    format!("{}{fora}", d.rotulo())
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let rodando = self.esteira.perfis_rodando.contains(nome);
            let controle = if rodando {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(Self::girando(14.0, v))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.fraco())
                            .child(tr!("Rodando…")),
                    )
                    .into_any_element()
            } else {
                tipo(div(), t().tipo.callout)
                    .text_color(v.ac())
                    .child(tr!("Rodar"))
                    .into_any_element()
            };
            perfis.push(self.linha_cfg(
                IDS_PERFIL[i],
                "copy-minus",
                nome,
                &sub,
                Some(controle),
                (!rodando).then(|| ee(AcaoEsteira::RodarPerfil(nome.clone()))),
                v,
                cx,
            ));
        }
        if perfis.is_empty() {
            perfis.push(self.linha_cfg(
                "cfg_perfil_vazio",
                "copy-minus",
                tr!("Nenhum perfil salvo"),
                tr!("Crie com: audiophile converter ORIGEM DESTINO --to mp3 --save-profile NOME"),
                None,
                None,
                v,
                cx,
            ));
        }
        // saídas extras: cada pedido convertido também vai para elas (um arquivo em MP3, por exemplo)
        type Ids = (
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
        );
        const IDS_SAIDA: [Ids; 4] = [
            (
                "cfg_saida_0",
                "seg_saida_0",
                "liga_saida_0",
                "tira_saida_0",
                "pasta_saida_0",
                "q_saida_0",
                "capa_saida_0",
                "cfg_saida_q_0",
            ),
            (
                "cfg_saida_1",
                "seg_saida_1",
                "liga_saida_1",
                "tira_saida_1",
                "pasta_saida_1",
                "q_saida_1",
                "capa_saida_1",
                "cfg_saida_q_1",
            ),
            (
                "cfg_saida_2",
                "seg_saida_2",
                "liga_saida_2",
                "tira_saida_2",
                "pasta_saida_2",
                "q_saida_2",
                "capa_saida_2",
                "cfg_saida_q_2",
            ),
            (
                "cfg_saida_3",
                "seg_saida_3",
                "liga_saida_3",
                "tira_saida_3",
                "pasta_saida_3",
                "q_saida_3",
                "capa_saida_3",
                "cfg_saida_q_3",
            ),
        ];
        let formatos_s = ["mp3", "opus", "m4a", "flac"];
        let mut saidas = Vec::new();
        for (i, s) in cfg.saidas_extras.iter().take(IDS_SAIDA.len()).enumerate() {
            let (id, id_seg, id_liga, id_tira, id_pasta, id_q, id_capa, id_linha_q) = IDS_SAIDA[i];
            let trocar_pasta = self.botao_icone(
                id_pasta,
                "folder-open",
                14.0,
                false,
                tr!("Trocar a pasta"),
                v,
                cx,
                ee(AcaoEsteira::PastaSaida(i)),
            );
            let i_f = formatos_s.iter().position(|x| *x == s.formato).unwrap_or(0);
            let seg = self
                .segmentos(
                    id_seg,
                    &[("", "MP3"), ("", "Opus"), ("", "AAC"), ("", "FLAC")],
                    i_f,
                    56.0,
                    formatos_s.iter().map(|x| ee(AcaoEsteira::FormatoSaida(i, x))).collect(),
                    v,
                    cx,
                )
                .into_any_element();
            let liga = self.botao_icone(
                id_liga,
                if s.ligada { "circle-check" } else { "circle" },
                14.0,
                s.ligada,
                if s.ligada {
                    tr!("Desligar esta saída")
                } else {
                    tr!("Ligar esta saída")
                },
                v,
                cx,
                ee(AcaoEsteira::LigarSaida(i)),
            );
            let tirar = self.botao_icone(
                id_tira,
                "trash-2",
                14.0,
                false,
                tr!("Tirar esta saída"),
                v,
                cx,
                ee(AcaoEsteira::RemoverSaida(i)),
            );
            let controles = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(seg)
                .child(trocar_pasta)
                .child(liga)
                .child(tirar)
                .into_any_element();
            let sub = if s.ligada {
                s.pasta.display().to_string()
            } else {
                trf!("{p} · desligada", p = s.pasta.display().to_string())
            };
            let linha_saida = self.linha_cfg(
                id,
                "folder",
                &trf!("Saída {n}", n = i + 1),
                &sub,
                Some(controles),
                None,
                v,
                cx,
            );
            saidas.push(linha_saida);
            // qualidade e capa da saída
            let seg_q = self.seg_qualidade(
                id_q,
                &s.formato,
                &s.qualidade,
                move |q| ee(AcaoEsteira::QualidadeSaida(i, q)),
                v,
                cx,
            );
            let capas_s = [0u32, 600, 1000];
            let i_c = capas_s.iter().position(|c| *c == s.capa_max).unwrap_or(0);
            let seg_c = self
                .segmentos(
                    id_capa,
                    &[("", tr!("Original")), ("", "600"), ("", "1000")],
                    i_c,
                    64.0,
                    capas_s.iter().map(|c| ee(AcaoEsteira::CapaSaida(i, *c))).collect(),
                    v,
                    cx,
                )
                .into_any_element();
            saidas.push(
                self.linha_cfg(
                    id_linha_q,
                    "audio-lines",
                    tr!("Qualidade e capa"),
                    tr!("Capa original guarda a imagem inteira, bom para arquivar"),
                    Some(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(seg_q)
                            .child(seg_c)
                            .into_any_element(),
                    ),
                    None,
                    v,
                    cx,
                ),
            );
        }
        if cfg.saidas_extras.len() < IDS_SAIDA.len() {
            saidas.push(self.linha_cfg(
                "cfg_saida_mais",
                "folder-plus",
                tr!("Acrescentar uma saída"),
                tr!("Uma pasta a mais, em outro formato (ex.: tudo também em MP3, que toca em qualquer lugar)"),
                None,
                Some(ee(AcaoEsteira::AdicionarSaida)),
                v,
                cx,
            ));
        }
        vec![
            Bloco {
                titulo: tr!("Esteira"),
                linhas: geral,
            },
            Bloco {
                titulo: tr!("Conferir"),
                linhas: conferir,
            },
            Bloco {
                titulo: tr!("Organizar e converter"),
                linhas: converter,
            },
            Bloco {
                titulo: tr!("Saídas extras"),
                linhas: saidas,
            },
            Bloco {
                titulo: tr!("Metadados"),
                linhas: meta,
            },
            Bloco {
                titulo: tr!("Curadoria"),
                linhas: curadoria,
            },
            Bloco {
                titulo: tr!("Perfis de conversão"),
                linhas: perfis,
            },
        ]
    }

    /// R8.7: o assistente da migração: o que foi achado, simular, trazer, trocar e desfazer.
    fn blocos_migracao(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        use engine::migracao::{self, Estado};
        let texto = |titulo: String, sub: String, v: &V| Linha {
            titulo: titulo.clone(),
            sub: sub.clone(),
            el: div()
                .px(px(10.0))
                .py(px(8.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(tipo(div(), t().tipo.callout).text_color(hsla(v.p.text)).child(titulo))
                .when(!sub.is_empty(), |d| {
                    d.child(
                        tipo(div(), t().tipo.caption)
                            .text_color(hsla(v.p.text_muted))
                            .child(sub),
                    )
                })
                .into_any_element(),
        };
        let locais = self.motor.locais().clone();
        let origens = self
            .migracao_origens
            .get_or_insert_with(|| migracao::descrever(&migracao::Origens::achar()))
            .clone();
        let mut achados: Vec<Linha> = origens
            .iter()
            .map(|o| texto(format!("{} — {}", o.origem, o.resumo), o.onde.clone(), v))
            .collect();
        if achados.is_empty() {
            achados.push(texto(
                tr!("Nenhum app antigo encontrado neste PC").into(),
                String::new(),
                v,
            ));
        }

        let portatil = crate::sistema::PORTATIL.load(std::sync::atomic::Ordering::Relaxed);
        let mut passos = Vec::new();
        let defs: [(&'static str, &'static str, &str, &str, Acao); 4] = [
            (
                "mig_simular",
                "search",
                tr!("Simular"),
                tr!("Mostra tudo o que viria, item por item, sem mudar nada"),
                c(AcaoConfig::MigrarSimular),
            ),
            (
                "mig_aplicar",
                "download",
                tr!("Trazer"),
                tr!("Guarda um ponto de volta e traz uso, playlists, pedidos e configurações. O app recomeça"),
                c(AcaoConfig::MigrarRodar("aplicar")),
            ),
            (
                "mig_trocar",
                "split",
                tr!("Trocar os apps"),
                tr!(
                    "O Nicotine+ para de entrar sozinho, este app inicia com o Windows no lugar do antigo e entra no \"Abrir com\". O app recomeça"
                ),
                c(AcaoConfig::MigrarRodar("trocar")),
            ),
            (
                "mig_desfazer",
                "rotate-ccw",
                tr!("Desfazer o último"),
                tr!("Volta o perfil e o Windows ao ponto de volta mais recente. O app recomeça"),
                c(AcaoConfig::MigrarRodar("desfazer")),
            ),
        ];
        for (id, ic, titulo, sub, acao) in defs {
            let hab = (id == "mig_simular" || !portatil)
                && (id != "mig_simular" || !self.migracao_rodando)
                && (id != "mig_desfazer"
                    || migracao::pontos(&locais)
                        .iter()
                        .any(|p| !p.to_string_lossy().ends_with("-desfeito")));
            let b = self.botao(id, Some(ic), titulo, id == "mig_simular", v, cx, acao);
            let mut l = self.linha_cfg(id, ic, titulo, sub, Some(b.into_any_element()), None, v, cx);
            if !hab {
                l.el = div().opacity(0.45).child(l.el).into_any_element();
            }
            passos.push(l);
        }
        if portatil {
            passos.push(texto(tr!("Não vale no modo portátil").into(), String::new(), v));
        }

        let mut blocos = vec![
            Bloco {
                titulo: tr!("Apps antigos neste PC"),
                linhas: achados,
            },
            Bloco {
                titulo: tr!("Passos"),
                linhas: passos,
            },
        ];

        if let Some(u) = self
            .migracao_ultimo
            .get_or_insert_with(|| {
                std::fs::read_to_string(migracao::pasta_pontos(&locais).join("ultimo.txt")).unwrap_or_default()
            })
            .clone()
            .lines()
            .next()
            .map(str::to_string)
            && !u.is_empty()
        {
            let resumo = self
                .migracao_ultimo
                .as_deref()
                .unwrap_or("")
                .lines()
                .find(|l| l.contains(" · "))
                .unwrap_or("")
                .to_string();
            blocos.push(Bloco {
                titulo: tr!("Último passo feito"),
                linhas: vec![texto(u, resumo, v)],
            });
        }
        if !migracao::pontos(&locais).is_empty() {
            let linhas = migracao::pontos(&locais)
                .iter()
                .take(8)
                .map(|p| {
                    let nome = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let desfeito = nome.ends_with("-desfeito");
                    texto(
                        nome,
                        if desfeito {
                            tr!("desfeito").into()
                        } else {
                            p.display().to_string()
                        },
                        v,
                    )
                })
                .collect();
            blocos.push(Bloco {
                titulo: tr!("Pontos de volta"),
                linhas,
            });
        }

        match &self.migracao_rel {
            _ if self.migracao_rodando => blocos.push(Bloco {
                titulo: tr!("Simulação"),
                linhas: vec![texto(
                    tr!("Simulando…").into(),
                    tr!("Copiando o perfil e lendo os apps antigos").into(),
                    v,
                )],
            }),
            Some(Err(e)) => blocos.push(Bloco {
                titulo: tr!("Simulação"),
                linhas: vec![texto(tr!("Não deu").into(), e.clone(), v)],
            }),
            Some(Ok(r)) => {
                let cont = r.contagem();
                let resumo = cont
                    .iter()
                    .map(|(e, n)| format!("{n} {}", e.rotulo()))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let mut linhas = vec![texto(tr!("Nada foi gravado").into(), resumo, v)];
                let mut itens: Vec<&migracao::Item> = r.itens.iter().collect();
                // o que muda primeiro, depois o que fica de fora
                itens.sort_by_key(|i| match i.estado {
                    Estado::Falhou => 0,
                    Estado::Importado | Estado::Juntado => 1,
                    Estado::Descartado => 2,
                    _ => 3,
                });
                for i in itens.into_iter().take(400) {
                    let sub = if i.detalhe.is_empty() {
                        format!("{} · {} › {}", i.estado.rotulo(), i.origem, i.area)
                    } else {
                        format!("{} · {} › {} · {}", i.estado.rotulo(), i.origem, i.area, i.detalhe)
                    };
                    linhas.push(texto(i.nome.clone(), sub, v));
                }
                blocos.push(Bloco {
                    titulo: tr!("Simulação"),
                    linhas,
                });
            }
            None => {}
        }
        blocos
    }

    fn blocos_avancado(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        let cfg = self.motor.config();
        let niveis = [
            ("", tr!("Erros")),
            ("", tr!("Avisos")),
            ("", tr!("Normal")),
            ("", tr!("Detalhado")),
        ];
        let chaves = ["erro", "aviso", "info", "depuracao"];
        let i_nivel = match cfg.filtro_de_log() {
            "error" => 0,
            "warn" => 1,
            "debug" | "trace" => 3,
            _ => 2,
        };
        let acoes = chaves.iter().map(|k| c(AcaoConfig::NivelLog(k))).collect();
        let seg = self
            .segmentos("log", &niveis, i_nivel, 84.0, acoes, v, cx)
            .into_any_element();
        let log = self.linha_cfg(
            "cfg_log",
            "scroll-text",
            tr!("Registro"),
            tr!("Quanto o app anota para achar defeitos. Vale na próxima vez que abrir"),
            Some(seg),
            None,
            v,
            cx,
        );
        let abrir = self.botao(
            "cfg_abrir_dados",
            Some("folder-open"),
            tr!("Abrir"),
            false,
            v,
            cx,
            c(AcaoConfig::AbrirDados),
        );
        let dados = self.linha_cfg(
            "cfg_dados",
            "database",
            tr!("Pasta de dados"),
            &self.motor.locais().dados.display().to_string(),
            Some(abrir.into_any_element()),
            None,
            v,
            cx,
        );
        let capas = self.linha_capas_guardadas(v, cx);
        // R11: as cópias que o app fez sozinho antes de mudar a estrutura do banco
        const IDS: [(&str, &str); core_store::copias::GUARDAR] = [
            ("cfg_copia0", "cfg_voltar0"),
            ("cfg_copia1", "cfg_voltar1"),
            ("cfg_copia2", "cfg_voltar2"),
        ];
        let guardadas = core_store::copias::listar(&self.motor.locais().banco());
        let mut copias = Vec::new();
        for (copia, (id, id_botao)) in guardadas.iter().zip(IDS) {
            let armada = self.volta_armada.as_ref() == Some(&copia.arquivo);
            let botao = self.botao(
                id_botao,
                Some("rotate-ccw"),
                if armada {
                    tr!("Fechar e voltar")
                } else {
                    tr!("Voltar a esta")
                },
                armada,
                v,
                cx,
                c(AcaoConfig::VoltarCopia(copia.arquivo.clone())),
            );
            let sub = if armada {
                tr!("O app fecha e a biblioteca volta a ser a deste dia. A de agora também fica guardada. A música não muda.").to_owned()
            } else {
                trf!(
                    "A biblioteca como estava neste dia · {mb} MB",
                    mb = (copia.bytes as f64 / 1_048_576.0).ceil() as u64
                )
            };
            copias.push(self.linha_cfg(
                id,
                "history",
                &super::colecao::data_curta(copia.quando),
                &sub,
                Some(botao.into_any_element()),
                None,
                v,
                cx,
            ));
        }
        let medidas = medir(&self.quadros);
        let quadros = medidas.map_or_else(
            || tr!("Mexa em algo para medir os quadros.").to_owned(),
            |m| {
                trf!(
                    "{a0} quadros animados · p50 {a1_f} ms · p99 {a2_f} ms · pior {a3_f} ms",
                    a0 = m.0,
                    a1_f = format!("{:.1}", m.1),
                    a2_f = format!("{:.1}", m.2),
                    a3_f = format!("{:.1}", m.3)
                )
                .replace('.', i18n::virgula())
            },
        );
        let desempenho = self.linha_cfg(
            "cfg_quadros",
            "activity",
            tr!("Desempenho"),
            &quadros,
            None,
            None,
            v,
            cx,
        );
        let versao = self.linha_cfg(
            "cfg_versao",
            "info",
            tr!("Audiophile"),
            &trf!("Versão {a0} · reconstrução em Rust", a0 = env!("CARGO_PKG_VERSION")),
            None,
            None,
            v,
            cx,
        );
        // a licença CC BY-SA 4.0 da tabela de países pede o crédito visível no produto
        let site = self.botao(
            "cfg_ip2location_site",
            Some("external-link"),
            tr!("Abrir site"),
            false,
            v,
            cx,
            Acao::Servico(crate::servicos_ui::AcaoServico::AbrirUrl(
                "https://lite.ip2location.com".into(),
            )),
        );
        let paises = self.linha_cfg(
            "cfg_ip2location",
            "globe",
            tr!("Dados de país"),
            tr!("Inclui dados IP2Location LITE disponíveis em https://lite.ip2location.com (CC BY-SA 4.0). Usados na bandeira dos resultados e no bloqueio por país do Soulseek."),
            Some(site.into_any_element()),
            None,
            v,
            cx,
        );
        let mut blocos = vec![Bloco {
            titulo: tr!("Diagnóstico"),
            linhas: vec![log, dados, capas, desempenho],
        }];
        if !copias.is_empty() {
            blocos.push(Bloco {
                titulo: tr!("Cópias da biblioteca"),
                linhas: copias,
            });
        }
        blocos.extend([Bloco {
            titulo: tr!("Sobre"),
            linhas: vec![versao, paises],
        }]);
        blocos
    }

    // ------------------------------------------------------------------ diálogos

    pub(super) fn dialogo_item_lista(&mut self, l: Lista, v: &V, cx: &mut Context<Self>) -> Div {
        let campo = self.campo_servico(0, v);
        let rodape = self.rodape_cfg(tr!("Adicionar"), true, v, cx);
        div()
            .flex()
            .flex_col()
            .child(Self::cabeca_conta("pen-line", l.titulo_dialogo(), l.dica(), v))
            .child(div().mt(px(16.0)).child(campo))
            .when_some(self.mensagem_dialogo(v), |d, e| d.child(e))
            .child(rodape)
    }

    pub(super) fn dialogo_atalho(&mut self, i: usize, v: &V, cx: &mut Context<Self>) -> Div {
        let atual = atalho(&self.motor.config(), i);
        let pulso = 0.55 + 0.45 * crate::render::pulso_lento();
        let rodape = self.rodape_cfg("", false, v, cx);
        div()
            .flex()
            .flex_col()
            .child(Self::cabeca_conta(
                "keyboard",
                &trf!("Atalho para “{a0}”", a0 = i18n::tr(ATALHOS[i])),
                tr!("Funciona mesmo com o app em segundo plano"),
                v,
            ))
            .child(
                div()
                    .mt(px(22.0))
                    .h(px(110.0))
                    .rounded(px(t().raio.large))
                    .border_1()
                    .border_dashed()
                    .border_color(v.ac_a(0.3 + 0.3 * pulso))
                    .bg(v.ac_a(0.05))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .child(Self::tampinhas(&atual, true, v))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.fraco())
                            .opacity(pulso)
                            .child(tr!("Aperte as teclas novas agora")),
                    ),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .mt(px(10.0))
                    .text_color(v.tenue())
                    .child(tr!("Use Ctrl, Alt ou Win junto com uma tecla. Esc cancela.")),
            )
            .when_some(self.mensagem_dialogo(v), |d, e| d.child(e))
            .child(rodape)
    }

    /// Rodapé dos diálogos desta tela: Cancelar e, se houver, o botão principal.
    fn rodape_cfg(&mut self, botao: &str, com_ok: bool, v: &V, cx: &mut Context<Self>) -> Div {
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            v,
            cx,
            Acao::Lista(AcaoLista::Fechar),
        );
        let mut d = div().mt(px(20.0)).flex().justify_end().gap(px(8.0)).child(cancelar);
        if com_ok {
            d = d.child(self.botao_dialogo(
                "dlg_ok",
                botao,
                Estilo::Primario,
                v,
                cx,
                Acao::Lista(AcaoLista::Confirmar),
            ));
        }
        d
    }
}

/// 4827 → "4.827".
fn formatar_milhar(n: usize) -> String {
    i18n::milhar(n as u64)
}

/// Uma linha da prévia de juntar as pastas.
fn texto_mudanca(m: &engine::colecao::Mudanca) -> String {
    use engine::colecao::Mudanca::*;
    let lista = |v: &[std::path::PathBuf]| v.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
    match m {
        BibliotecaDeixa(v) => trf!(
            "A biblioteca deixa de ler {a0} (os arquivos ficam onde estão)",
            a0 = lista(v)
        ),
        BibliotecaLe => tr!("A biblioteca passa a ler esta pasta").to_owned(),
        EsteiraGuardava(p) => trf!(
            "O que você baixar chega aqui, e não mais em {a0}",
            a0 = p.display().to_string()
        ),
        CompartilhavaOutras(v) => trf!("O Soulseek deixa de compartilhar {a0}", a0 = lista(v)),
        PassaACompartilhar => tr!("O Soulseek passa a compartilhar esta pasta").to_owned(),
        DownloadsInternos(p) => trf!(
            "Os downloads em andamento saem de {a0} e vão para uma pasta interna do app",
            a0 = p.display().to_string()
        ),
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn milhar() {
        assert_eq!(super::formatar_milhar(4827), "4.827");
        assert_eq!(super::formatar_milhar(999), "999");
        assert_eq!(super::formatar_milhar(1_000_000), "1.000.000");
    }
}
