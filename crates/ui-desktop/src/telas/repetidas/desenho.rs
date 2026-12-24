//! A tela Repetidas: cada música com as versões lado a lado.

use crate::render::*;
use crate::telas::colecao::desenho::plural;
use crate::telas::plugins::desenho::etiqueta;
use crate::telas::repetidas::{AcaoRepetidas, Cartao, Grupo, IGNORADAS, Lote, PAGINA, VAO};
use crate::telas::slsk::bytes;
use core_library::colecao::PorQue;

fn a(x: AcaoRepetidas) -> Acao {
    Acao::Repetidas(x)
}

/// O motivo da sugestão, em poucas palavras.
fn motivo(q: PorQue) -> &'static str {
    match q {
        PorQue::Qualidade => tr!("Melhor qualidade"),
        PorQue::NaoECopia => tr!("As outras são cópias"),
        PorQue::AlbumMaisCompleto => tr!("Álbum mais completo"),
        PorQue::TemCapa => tr!("Tem capa"),
        PorQue::MaisOuvida => tr!("Mais ouvida"),
        PorQue::Iguais => tr!("A mais antiga; são iguais"),
    }
}

impl Casca {
    pub(crate) fn tela_repetidas(&mut self, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let filtro = self.repetidas_ui.filtro;
        let seg = self.segmentos(
            "rep_filtro",
            &[
                ("copy", tr!("Todas")),
                ("disc-3", tr!("No mesmo álbum")),
                ("library", tr!("Em álbuns diferentes")),
                ("eye-off", tr!("Ignoradas")),
            ],
            filtro,
            172.0,
            (0..4).map(|i| a(AcaoRepetidas::Filtro(i))).collect(),
            v,
            cx,
        );
        let topo = div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .flex_wrap()
            .gap(px(12.0))
            .child(Self::cabecalho_flex(
                tr!("Repetidas"),
                tr!("Escolha a versão que fica. As outras vão para a lixeira do app, e tudo pode ser desfeito."),
                v,
            ))
            .child(seg);
        let desfazer = self.repetidas_ui.tem_o_que_desfazer().then(|| {
            self.botao(
                "rep_desfazer",
                Some("undo-2"),
                tr!("Desfazer a última"),
                false,
                v,
                cx,
                a(AcaoRepetidas::Desfazer(None)),
            )
        });
        let mut corpo = div()
            .w_full()
            .flex()
            .flex_col()
            .pb(px(48.0))
            .child(Self::entrar(topo, 0, p).mb(px(VAO)));
        self.repetidas_quadro();
        match (self.repetidas(), self.repetidas_cartoes()) {
            (Some(abertos), Some(cartoes)) => {
                if let Some(l) = self.repetidas_ui.lote.clone() {
                    let faixa = self.repetidas_andamento(&l, v, cx);
                    corpo = corpo.child(faixa.mb(px(VAO)));
                }
                if abertos.is_empty() && cartoes.is_empty() {
                    let (titulo, texto) = match filtro {
                        1 => (tr!("Nada repetido"), tr!("Nenhum álbum tem a mesma faixa duas vezes.")),
                        2 => (tr!("Nada repetido"), tr!("Nenhuma faixa aparece em mais de um álbum.")),
                        IGNORADAS => (
                            tr!("Nenhum grupo ignorado"),
                            tr!("Quando você marca “Não são repetidas”, o grupo fica guardado aqui."),
                        ),
                        _ => (
                            tr!("Nada repetido"),
                            tr!("Cada música da coleção está guardada uma vez só."),
                        ),
                    };
                    corpo = corpo.child(Self::entrar(
                        div().child(Self::vazio_slsk(
                            "copy-check",
                            titulo,
                            texto,
                            false,
                            desfazer.map(IntoElement::into_any_element),
                            v,
                        )),
                        1,
                        p,
                    ));
                } else {
                    let resumo = self.repetidas_resumo(&abertos, desfazer, v, cx);
                    corpo = corpo.child(Self::entrar(resumo.mb(px(VAO)), 1, p));
                    let total = cartoes.len();
                    let mostrar = self.repetidas_ui.mostrando.max(PAGINA);
                    for (n, x) in cartoes.into_iter().take(mostrar).enumerate() {
                        let cartao = match x {
                            Cartao::Aberto(g) => {
                                let c = self.repetidas_grupo(&g, v, cx);
                                Self::entrar(div().pb(px(VAO)).child(c), 2 + n.min(6), p)
                            }
                            Cartao::Resolvido(chave, n, titulo, texto, altura, k) => {
                                self.repetidas_resolvido(chave, n, titulo, texto, altura, k, v, cx)
                            }
                        };
                        corpo = corpo.child(cartao);
                    }
                    if total > mostrar {
                        let mais = self.botao(
                            "rep_mais",
                            Some("chevron-down"),
                            tr!("Mostrar mais"),
                            false,
                            v,
                            cx,
                            a(AcaoRepetidas::MostrarMais),
                        );
                        corpo = corpo.child(div().flex().justify_center().child(mais));
                    }
                }
            }
            _ => {
                corpo = corpo.child(Self::vazio_slsk(
                    "loader-circle",
                    tr!("Lendo a coleção…"),
                    tr!("Um instante."),
                    true,
                    None,
                    v,
                ));
            }
        }
        div().size_full().child(
            div()
                .id("rep_rola")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.repetidas_ui.rolagem)
                .on_mouse_move(cx.listener(|me, ev: &MouseMoveEvent, _, _| {
                    me.repetidas_ui.mouse = Some((ev.position, std::time::Instant::now()));
                }))
                .on_hover(cx.listener(|me, dentro: &bool, _, cx| {
                    if !*dentro {
                        me.repetidas_ui.mouse = None;
                        if me.repetidas_recolher() {
                            cx.notify();
                        }
                    }
                }))
                .child(corpo),
        )
    }

    /// Quantos faltam, quanto libera, a ação em massa, o "Desfazer" e as teclas.
    fn repetidas_resumo(
        &mut self,
        abertos: &[Grupo],
        desfazer: Option<Stateful<Div>>,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let r = self.repetidas_resta(abertos);
        let ignoradas = self.repetidas_ui.filtro == IGNORADAS;
        let na_fila = self.repetidas_ui.na_fila();
        let em_lote = self.repetidas_ui.lote.is_some();
        let sugeridas = (!ignoradas && !em_lote && r.grupos > 0).then(|| {
            self.botao(
                "rep_sugeridas",
                Some("sparkles"),
                tr!("Ficar com as sugeridas"),
                true,
                v,
                cx,
                a(AcaoRepetidas::Sugeridas),
            )
        });
        let teclas: &[(&str, &'static str)] = if ignoradas {
            &[("↑ ↓", tr!("escolher")), ("I", tr!("voltar para a lista"))]
        } else {
            &[
                ("↑ ↓", tr!("grupo")),
                ("← →", tr!("versão")),
                ("Enter", tr!("ficar com esta")),
                ("I", tr!("não são repetidas")),
                ("Ctrl Z", tr!("desfazer")),
            ]
        };
        let titulo = if ignoradas {
            plural(r.grupos, tr!("grupo ignorado"), tr!("grupos ignorados"))
        } else {
            trf!(
                "{a0} · {a1} a mais · libera {a2}",
                a0 = plural(r.grupos, tr!("música repetida"), tr!("músicas repetidas")),
                a1 = plural(r.arquivos, tr!("arquivo"), tr!("arquivos")),
                a2 = bytes(r.bytes)
            )
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(t().medida("label-min")))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                tipo(div(), t().tipo.headline)
                                    .id("rep_resta")
                                    .font_features(tnum())
                                    .child(titulo),
                            )
                            .when(na_fila > 0 && !em_lote, |d| {
                                d.child(Self::girando(14.0, v)).child(
                                    tipo(div(), t().tipo.caption)
                                        .text_color(v.fraco())
                                        .child(trf!("guardando {n}", n = na_fila)),
                                )
                            }),
                    )
                    .when(r.grupos > 0, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(12.0))
                                .children(teclas.iter().map(|(k, o)| {
                                    div().flex().items_center().gap(px(6.0)).child(Self::kbd(k, v)).child(
                                        tipo(div(), t().tipo.caption)
                                            .text_color(v.tenue())
                                            .child((*o).to_owned()),
                                    )
                                })),
                        )
                    }),
            )
            .children(desfazer)
            .children(sugeridas)
    }

    /// A ação em massa em andamento: quanto já foi, e parar.
    fn repetidas_andamento(&mut self, l: &Lote, v: &V, cx: &mut Context<Self>) -> Div {
        let frac = l.feitas as f32 / l.total.max(1) as f32;
        let parar = self.botao(
            "rep_parar",
            Some("x"),
            tr!("Parar"),
            false,
            v,
            cx,
            a(AcaoRepetidas::Parar),
        );
        div()
            .p(px(16.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(Self::girando(18.0, v))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .flex_1()
                            .min_w_0()
                            .font_features(tnum())
                            .child(trf!(
                                "Resolvendo {a0} de {a1}. Pode continuar usando o app.",
                                a0 = l.feitas,
                                a1 = l.total
                            )),
                    )
                    .child(parar),
            )
            .child(
                div()
                    .h(px(4.0))
                    .w_full()
                    .rounded_full()
                    .bg(hsla(com_alfa(v.p.outline, 0.4)))
                    .child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac())),
            )
    }

    /// Um grupo resolvido: guarda o lugar na lista até o mouse sair de cima, com o "Desfazer".
    #[allow(clippy::too_many_arguments)]
    fn repetidas_resolvido(
        &mut self,
        chave: i64,
        n: u64,
        titulo: String,
        texto: String,
        altura: f32,
        k: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let desfazer = self.mini_botao(
            ("rep_volta", chave as usize),
            "undo-2",
            tr!("Desfazer"),
            true,
            v,
            cx,
            a(AcaoRepetidas::Desfazer(Some(n))),
        );
        div()
            .w_full()
            .relative()
            .h(px((altura + VAO) * k))
            .flex_none()
            .overflow_hidden()
            .opacity(k)
            .child(
                div()
                    .h(px(altura))
                    .px(px(16.0))
                    .rounded(px(t().raio.card))
                    .border_1()
                    .border_color(hsla(com_alfa(v.p.outline, 0.35)))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(ico("circle-check", 20.0, crate::acesso_ui::tom(t().tom_ok)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(tipo(div(), t().tipo.callout).truncate().child(titulo))
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .truncate()
                                    .text_color(v.fraco())
                                    .child(texto),
                            ),
                    )
                    .child(desfazer),
            )
            .child(self.repetidas_medir(chave))
    }

    /// Anota onde o cartão ficou (o recolher e o teclado usam).
    fn repetidas_medir(&self, chave: i64) -> impl IntoElement + use<> {
        let limites = self.repetidas_ui.limites.clone();
        gpui_kit::canvas(
            move |b, _, _| {
                limites.borrow_mut().insert(chave, b);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn repetidas_grupo(&mut self, grupo: &Grupo, v: &V, cx: &mut Context<Self>) -> Div {
        let Some(c) = self.colecao.clone() else { return div() };
        let g: Vec<usize> = grupo.ids.iter().filter_map(|i| self.por_id.get(i).copied()).collect();
        if g.is_empty() {
            return div();
        }
        let cursor = self
            .repetidas_ui
            .cursor
            .filter(|(k, _)| *k == grupo.chave())
            .and_then(|(_, i)| grupo.ids.get(i).copied());
        let ignorar = if grupo.ignorado {
            self.mini_botao(
                ("rep_voltar", grupo.chave() as usize),
                "undo-2",
                tr!("Voltar para a lista"),
                true,
                v,
                cx,
                a(AcaoRepetidas::Voltar(grupo.chave())),
            )
        } else {
            self.mini_botao(
                ("rep_ignorar", grupo.chave() as usize),
                "eye-off",
                tr!("Não são repetidas"),
                false,
                v,
                cx,
                a(AcaoRepetidas::Ignorar(grupo.chave())),
            )
        };
        let f0 = &c.faixas[g[0]];
        let id0 = f0.id as usize;
        let comparar = self.mini_botao(
            ("rep_comparar", id0),
            "scan-search",
            tr!("Comparar no Verificador"),
            false,
            v,
            cx,
            a(AcaoRepetidas::Comparar(f0.id)),
        );
        let mut cartao = div()
            .w_full()
            .p(px(16.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .relative()
            .border_color(if cursor.is_some() {
                v.ac()
            } else {
                hsla(com_alfa(v.p.outline, 0.5))
            })
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(self.repetidas_medir(grupo.chave()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                tipo(div(), t().tipo.headline)
                                    .truncate()
                                    .child(f0.titulo_ou_arquivo().to_owned()),
                            )
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .truncate()
                                    .text_color(v.fraco())
                                    .child(f0.artistas_texto()),
                            ),
                    )
                    .child(ignorar)
                    .child(comparar),
            );
        for i in g {
            let f = &c.faixas[i];
            let (id, caminho) = (f.id, f.caminho.clone());
            let capa = self.capa_grade_el(f.capa.as_deref(), 40.0, t().raio.small, v, cx);
            let trecho = self.trecho.de(std::path::Path::new(&caminho));
            let tocar = self.trecho_mini_botao(("rep_tocar", id as usize), trecho, &grupo.ids, id, v, cx);
            let pasta = self.mini_botao(
                ("rep_pasta", id as usize),
                "folder-search",
                tr!("Mostrar na pasta"),
                false,
                v,
                cx,
                Acao::MostrarNaPasta(caminho.clone()),
            );
            let sugerida = id == grupo.sugerida && !grupo.ignorado;
            let marcada = cursor == Some(id);
            let ficar = (!grupo.ignorado).then(|| self.repetidas_ficar_el(id, sugerida, v, cx));
            let hk = format!("h_rep{id}");
            let h = self.v(&hk, 0.0);
            cartao = cartao.child(
                div()
                    .id(("rep_linha", id as usize))
                    .p(px(8.0))
                    .rounded(px(t().raio.medium))
                    .bg(if marcada {
                        v.ac_a(0.12)
                    } else {
                        hsla(com_alfa(v.p.text, 0.045 * h))
                    })
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    // numa janela estreita os botões descem: o nome e o caminho nunca somem
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(div().flex_none().child(capa))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(tipo(div(), t().tipo.callout).truncate().child(if f.album.is_empty() {
                                        tr!("Sem álbum").to_owned()
                                    } else {
                                        f.album.clone()
                                    }))
                                    .child(
                                        tipo(div(), t().tipo.caption)
                                            .truncate()
                                            .text_color(v.tenue())
                                            .child(caminho),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .ml_auto()
                            .gap(px(12.0))
                            .when(sugerida, |d| d.child(etiqueta(motivo(grupo.porque), t().tom_ok)))
                            .child(etiqueta(&f.qualidade(), v.p.text_muted))
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .flex_none()
                                    .text_color(if trecho.is_some() { v.ac() } else { v.tenue() })
                                    .child(match trecho.and_then(|x| x.falta) {
                                        Some(s) => format!("−{}", tempo(s)),
                                        None => tempo(f.duracao_ms as f64 / 1000.0),
                                    }),
                            )
                            .children(tocar)
                            .child(pasta)
                            .children(ficar),
                    ),
            );
        }
        cartao
    }

    /// Ouvir um trecho desta cópia: enquanto toca, vira "parar", com o tempo andando em volta.
    fn trecho_mini_botao(
        &mut self,
        el: (&'static str, usize),
        no_ar: Option<crate::trecho_ui::NoAr>,
        ids: &[i64],
        id: i64,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let acao = self.trecho_da_copia(ids, id)?;
        let (icone, dica) = match no_ar {
            Some(_) => ("square", tr!("Parar")),
            None => ("play", tr!("Ouvir um trecho")),
        };
        let b = self.mini_botao(el, icone, dica, no_ar.is_some(), v, cx, acao);
        let Some(x) = no_ar else { return Some(b) };
        let (trilho, cor) = (v.ac_a(0.25), v.ac());
        Some(
            b.relative().child(
                canvas(
                    |_, _, _| {},
                    move |b, _, w, _| {
                        let (cx, cy) = (f32::from(b.center().x), f32::from(b.center().y));
                        let raio = f32::from(b.size.width) / 2.0 - 1.0;
                        let mut arco = |ate: f32, cor: gpui_kit::Hsla| {
                            let n = (48.0 * ate).ceil() as usize;
                            if n == 0 {
                                return;
                            }
                            let mut p = gpui_kit::PathBuilder::stroke(px(2.0));
                            for i in 0..=n {
                                let g = std::f32::consts::TAU * (ate * i as f32 / n as f32 - 0.25);
                                let pt = gpui_kit::point(px(cx + raio * g.cos()), px(cy + raio * g.sin()));
                                if i == 0 { p.move_to(pt) } else { p.line_to(pt) }
                            }
                            if let Ok(p) = p.build() {
                                w.paint_path(p, cor);
                            }
                        };
                        arco(1.0, trilho);
                        arco(x.feito, cor);
                    },
                )
                .absolute()
                .inset_0(),
            ),
        )
    }

    /// "Ficar com esta": um botão com texto (é a ação da tela), cheio na sugerida.
    fn repetidas_ficar_el(&mut self, id: i64, sugerida: bool, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let chave = format!("h_rep_ficar{id}");
        let h = self.v(&chave, 0.0);
        let (fundo, frente) = if sugerida {
            (hsla(cor::misturar(v.acento, v.sobre, 0.10 * h)), V::h(v.sobre))
        } else {
            (v.ac_a(0.06 + 0.10 * h), v.texto())
        };
        tipo(div(), t().tipo.caption)
            .id(("rep_ficar", id as usize))
            .h(px(30.0))
            .px(px(12.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .bg(fundo)
            .text_color(frente)
            .font_weight(peso(600.0))
            .child(ico("check", 14.0, frente))
            .child(tr!("Ficar com esta"))
            .botao_a11y(tr!("Ficar com esta"))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| {
                me.executar(&a(AcaoRepetidas::Ficar(id)), w, cx);
            }))
    }
}
