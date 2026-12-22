//! As páginas da R7.7: o artista com abas e busca interna, e a página da faixa (Letra, Créditos,
//! Parecidas). O álbum em duas colunas fica em `colecao.rs` (`detalhe_album`). Aqui também mora o
//! jeito de desenhar abas sublinhadas, que a Buscar usa.

use super::colecao::{VAO, plural};
use super::*;
use std::rc::Rc;

use crate::paginas_ui::{ABAS_ARTISTA, ABAS_FAIXA, AcaoPagina};
use core_library::colecao::TipoArtista;

/// Uma aba sublinhada: o rótulo, um ícone opcional e uma contagem opcional.
pub(super) struct AbaSub {
    pub rotulo: String,
    pub icone: Option<&'static str>,
    pub n: Option<usize>,
}

impl AbaSub {
    pub fn de(rotulo: impl Into<String>, n: Option<usize>) -> Self {
        AbaSub {
            rotulo: rotulo.into(),
            icone: None,
            n,
        }
    }
}

impl Casca {
    /// Abas de texto com um traço embaixo da aberta (o traço cresce com uma mola). `chave` separa as
    /// molas de cada lugar; `acao(i)` é o que o clique na aba `i` faz. Abas com `n == Some(0)` somem.
    pub(super) fn abas_sublinhadas(
        &mut self,
        chave: &str,
        abas: Vec<AbaSub>,
        aberta: usize,
        acao: impl Fn(usize) -> Acao + Clone + 'static,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut linha = div()
            .flex()
            .items_end()
            .gap(px(22.0))
            .border_b_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)));
        for (i, mut aba) in abas.into_iter().enumerate() {
            // rótulos das tabelas fixas vêm em português; os já traduzidos passam iguais
            aba.rotulo = i18n::traduzir(&aba.rotulo);
            if aba.n == Some(0) && i != aberta {
                continue;
            }
            let hk = format!("h_{chave}{i}");
            let sk = format!("s_{chave}{i}");
            let h = self.v(&hk, 0.0);
            let sel = self.v(&sk, if i == aberta { 1.0 } else { 0.0 });
            self.alvo(&sk, "snappy", if i == aberta { 1.0 } else { 0.0 });
            let cor_txt = hsla(cor::misturar(
                cor::misturar(v.p.text_muted, v.p.text, 0.5 * h),
                v.p.text,
                sel,
            ));
            let nome_a11y = match aba.n {
                Some(n) => format!("{} ({n})", aba.rotulo),
                None => aba.rotulo.to_string(),
            };
            let mut rotulo = div().flex().items_center().gap(px(6.0)).child(
                tipo(div(), t().tipo.body)
                    .font_weight(peso(if i == aberta { 650.0 } else { 500.0 }))
                    .text_color(cor_txt)
                    .child(aba.rotulo),
            );
            if let Some(ic) = aba.icone {
                rotulo = rotulo.child(ico(ic, 14.0, cor_txt));
            }
            if let Some(n) = aba.n {
                rotulo = rotulo.child(
                    tipo(div(), t().tipo.micro)
                        .font_features(tnum())
                        .text_color(if i == aberta { v.ac() } else { v.tenue() })
                        .child(n.to_string()),
                );
            }
            let acao = acao.clone();
            linha = linha.child(
                div()
                    .id(SharedString::from(format!("{chave}{i}")))
                    .com_papel(Role::Tab, nome_a11y)
                    .aria_selected(i == aberta)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .child(rotulo)
                    .child(
                        div()
                            .h(px(3.0))
                            .w(relative(sel.clamp(0.0, 1.0)))
                            .rounded_full()
                            .bg(v.ac()),
                    )
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao(i), w, cx))),
            );
        }
        linha
    }

    /// Um título de seção com "Ver tudo" à direita (que abre a aba `aba` da página).
    fn titulo_ver_tudo(
        &mut self,
        id: &str,
        titulo: &str,
        n: usize,
        acao: Option<Acao>,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let hk = format!("h_vt_{id}");
        let h = self.v(&hk, 0.0);
        div()
            .flex()
            .items_baseline()
            .gap(px(10.0))
            .child(tipo(div(), t().tipo.title2).child(titulo.to_owned()))
            .child(
                tipo(div(), t().tipo.caption)
                    .font_features(tnum())
                    .text_color(v.tenue())
                    .child(n.to_string()),
            )
            .child(div().flex_1())
            .when_some(acao, |d, acao| {
                d.child(
                    tipo(div(), t().tipo.callout)
                        .id(SharedString::from(format!("vt_{id}")))
                        .cursor_pointer()
                        .font_weight(peso(600.0))
                        .text_color(hsla(cor::misturar(v.p.text_muted, v.acento, 0.3 + 0.7 * h)))
                        .child(tr!("Ver tudo"))
                        .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                            me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao, w, cx))),
                )
            })
    }

    // ------------------------------------------------------------------ artista

    pub(super) fn detalhe_artista(
        &mut self,
        tipo_a: TipoArtista,
        ai: usize,
        v: &V,
        largura: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(c) = self.colecao.clone() else { return div() };
        let Some(a) = c.artistas(tipo_a).get(ai) else {
            return div();
        };
        let nome = if a.nome.is_empty() {
            core_library::colecao::artista_desconhecido().to_owned()
        } else {
            a.nome.clone()
        };
        let Some(pg) = self.pagina_do_artista(&a.nome) else {
            return div();
        };
        let voltar = self.botao_voltar(Tela::Artistas.nome(), v, cx);
        let ids: Vec<i64> = a.faixas.iter().map(|&i| c.faixas[i].id).collect();
        let tocar = self.botao(
            "art_tocar",
            Some("play"),
            tr!("Tocar"),
            true,
            v,
            cx,
            Acao::Pagina(AcaoPagina::TocarArtista(a.nome.clone())),
        );
        let aleat = self.botao(
            "art_aleat",
            Some("shuffle"),
            tr!("Aleatório"),
            false,
            v,
            cx,
            Acao::TocarIds {
                ids,
                inicio: 0,
                aleatorio: true,
            },
        );
        self.pedir_artista(&a.nome);
        let info = self.info_do_artista(&a.nome);
        let rotulo = info
            .as_ref()
            .map(|i| super::colecao::tipo_de_artista_mb(&i.tipo, &i.pais))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| tr!("ARTISTA").to_owned());
        let fundo = self
            .foto_do_artista(&a.nome)
            .map(|f| core_library::capas::fundo_foto(&f))
            .filter(|f| f.exists());
        let tem_bio = info.as_ref().is_some_and(|i| !i.bio.is_empty());

        let busca = self.busca_artista.read(cx).value().trim().to_string();
        let campo = div()
            .w(px(240.0))
            .h(px(36.0))
            .px(px(12.0))
            .rounded_full()
            .bg(hsla(com_alfa(v.p.surface_raised, 0.85)))
            .border_1()
            .border_color(v.borda())
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(ico("search", 15.0, v.tenue()))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.busca_artista)
                        .appearance(false)
                        .bordered(false)
                        .cleanable(true),
                ),
            );

        let cabeca = div()
            .flex()
            .items_center()
            .gap(px(24.0))
            .child(Self::com_esteira(
                Self::com_trocar(
                    div()
                        .id("art_foto")
                        .size(px(128.0))
                        .flex_none()
                        .rounded_full()
                        .shadow(sombra(3, self.escuro()))
                        .child(self.avatar_grande(&a.nome, 128.0)),
                    "art_foto_g",
                    tr!("Trocar foto"),
                    crate::imagens_ui::AcaoImagens::Foto(a.nome.clone()),
                    v,
                    cx,
                ),
                Some(crate::esteira_ui::AlvoEsteira::Artista(a.nome.clone())),
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(tipo(div(), t().tipo.micro).text_color(v.ac()).child(rotulo))
                    .child(Self::com_esteira(
                        tipo(div(), t().tipo.display)
                            .id("art_nome")
                            .truncate()
                            .child(nome.clone()),
                        Some(crate::esteira_ui::AlvoEsteira::Artista(a.nome.clone())),
                        cx,
                    ))
                    .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(format!(
                        "{} · {}",
                        plural(a.albuns.len(), tr!("álbum"), tr!("álbuns")),
                        plural(a.faixas.len(), tr!("faixa"), tr!("faixas"))
                    )))
                    .child(
                        div()
                            .mt(px(12.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(tocar)
                            .child(aleat)
                            .child(div().flex_1())
                            .child(campo),
                    ),
            );

        let aba = self.artista_aba.min(ABAS_ARTISTA.len() - 1);
        let contagens = [
            None,
            Some(pg.albuns.len()),
            Some(pg.singles.len()),
            Some(pg.coletaneas.len()),
            Some(pg.participacoes.len()),
            if tem_bio { None } else { Some(0) },
        ];
        let abas = ABAS_ARTISTA
            .iter()
            .zip(contagens)
            .map(|(r, n)| AbaSub::de(*r, n))
            .collect();
        let abas = self.abas_sublinhadas("art_aba", abas, aba, |i| Acao::Pagina(AcaoPagina::AbaArtista(i)), v, cx);

        let util = largura;
        let cols = ((util + VAO) / (self.cartao_min() + VAO)).floor().max(3.0) as usize;
        let w = (util - VAO * (cols as f32 - 1.0)) / cols as f32;
        let mut corpo = div().flex().flex_col().gap(px(30.0)).pt(px(8.0));
        if !busca.is_empty() {
            // a busca interna: faixas e álbuns dele que casam
            let q = core_store::dobrar(&busca);
            let faixas: Vec<usize> = a
                .faixas
                .iter()
                .copied()
                .filter(|&f| c.faixas[f].busca.contains(&q))
                .collect();
            let albuns: Vec<usize> = pg
                .albuns
                .iter()
                .chain(&pg.singles)
                .chain(&pg.coletaneas)
                .chain(&pg.participacoes)
                .copied()
                .filter(|&al| c.albuns[al].busca.contains(&q))
                .collect();
            if faixas.is_empty() && albuns.is_empty() {
                corpo = corpo.child(tipo(div(), t().tipo.body).text_color(v.fraco()).child(trf!(
                    "Nada de {nome} com “{busca}”.",
                    nome = nome,
                    busca = busca
                )));
            }
            if !faixas.is_empty() {
                let el = self.faixas_grade(&faixas, util, faixas.len().min(30), v, cx);
                let t = self.titulo_ver_tudo("bf", tr!("Faixas"), faixas.len(), None, v, cx);
                corpo = corpo.child(div().flex().flex_col().gap(px(14.0)).child(t).child(el));
            }
            if !albuns.is_empty() {
                let el = self.grade_simples(&albuns, util, v, cx);
                let t = self.titulo_ver_tudo("ba", tr!("Álbuns"), albuns.len(), None, v, cx);
                corpo = corpo.child(div().flex().flex_col().gap(px(14.0)).child(t).child(el));
            }
        } else {
            match aba {
                0 => {
                    // suas mais tocadas e o destaque, lado a lado
                    let mut topo = div().flex().gap(px(28.0)).items_start();
                    if !pg.mais_tocadas.is_empty() {
                        let lista = self.lista_mais_tocadas(&pg.mais_tocadas, v, cx);
                        topo = topo.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(10.0))
                                .child(tipo(div(), t().tipo.title2).child(tr!("Suas mais tocadas")))
                                .child(lista),
                        );
                    }
                    if let Some(d) = pg.destaque {
                        let mais = c.albuns[d].tocadas > 0;
                        topo = topo.child(self.cartao_destaque(d, mais, v, cx));
                    }
                    corpo = corpo.child(topo);
                    let secoes: [(&str, &Vec<usize>, usize); 4] = [
                        (tr!("Álbuns"), &pg.albuns, 1),
                        (tr!("Singles e EPs"), &pg.singles, 2),
                        (tr!("Coletâneas"), &pg.coletaneas, 3),
                        (tr!("Participações"), &pg.participacoes, 4),
                    ];
                    for (titulo, l, ab) in secoes {
                        if l.is_empty() {
                            continue;
                        }
                        let linha: Vec<usize> = l.iter().copied().take(cols).collect();
                        let el = self.linha_albuns(&linha, w, v, cx);
                        let ver = (l.len() > cols).then_some(Acao::Pagina(AcaoPagina::AbaArtista(ab)));
                        let t = self.titulo_ver_tudo(&format!("s{ab}"), titulo, l.len(), ver, v, cx);
                        corpo = corpo.child(div().flex().flex_col().gap(px(14.0)).child(t).child(el));
                    }
                    if let Some(i) = info.as_ref().filter(|i| !i.bio.is_empty()) {
                        let b = self.bio_artista(i, util, v, cx);
                        corpo = corpo.child(
                            div()
                                .flex()
                                .flex_col()
                                .child(tipo(div(), t().tipo.title2).child(tr!("Sobre")))
                                .child(b),
                        );
                    }
                }
                1..=4 => {
                    let l = match aba {
                        1 => &pg.albuns,
                        2 => &pg.singles,
                        3 => &pg.coletaneas,
                        _ => &pg.participacoes,
                    };
                    if l.is_empty() {
                        corpo = corpo.child(
                            tipo(div(), t().tipo.body)
                                .text_color(v.fraco())
                                .child(tr!("Nada aqui.")),
                        );
                    } else {
                        corpo = corpo.child(self.grade_simples(l, util, v, cx));
                    }
                }
                _ => {
                    corpo = match info.as_ref().filter(|i| !i.bio.is_empty()) {
                        Some(i) => corpo.child(self.bio_artista(i, util, v, cx)),
                        None => corpo.child(tipo(div(), t().tipo.body).text_color(v.fraco()).child(tr!(
                            "Sem biografia ainda. Ligue os serviços em Configurações › Serviços para baixar."
                        ))),
                    };
                }
            }
        }

        let pagina = div().size_full().relative().child(
            div()
                .id("det_artista")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.rolagem_pagina)
                .flex()
                .flex_col()
                .child(div().pb(px(18.0)).child(voltar))
                .child(cabeca)
                .child(div().mt(px(26.0)).child(abas))
                .child(corpo)
                .child(div().h(px(24.0))),
        );
        match fundo {
            Some(f) => div().size_full().relative().child(self.fundo_foto(f, v)).child(pagina),
            None => pagina,
        }
    }

    /// A foto do artista atrás do topo da página, sumindo para o fundo.
    pub(super) fn fundo_foto(&self, f: std::path::PathBuf, v: &V) -> Div {
        div()
            .absolute()
            .top(px(-36.0))
            .left(px(-36.0))
            .right(px(-36.0))
            .h(px(380.0))
            .overflow_hidden()
            // a foto (que no modo "cobrir" é desenhada além do próprio quadro) fica cortada num quadro
            // menor, e o degradê, opaco antes dela acabar, passa da borda: sem isso a última fileira
            // de pixels deixava um fio da foto no meio da página
            .child(
                div()
                    .w_full()
                    .h(px(360.0))
                    .overflow_hidden()
                    .child(img(f).w_full().h(px(360.0)).object_fit(ObjectFit::Cover).opacity(0.45)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom(px(-4.0))
                    .bg(gpui_kit::linear_gradient(
                        180.0,
                        gpui_kit::linear_color_stop(hsla(com_alfa(v.p.surface, 0.25)), 0.0),
                        gpui_kit::linear_color_stop(hsla(v.p.surface), 0.85),
                    )),
            )
    }

    /// As faixas do artista que você mais tocou: número, capa, título, álbum e quantas vezes.
    fn lista_mais_tocadas(&mut self, fis: &[usize], v: &V, cx: &mut Context<Self>) -> Div {
        let Some(c) = self.colecao.clone() else { return div() };
        let ids: Rc<Vec<i64>> = Rc::new(fis.iter().map(|&i| c.faixas[i].id).collect());
        let mut l = div().flex().flex_col();
        for (pos, &fi) in fis.iter().enumerate() {
            let f = &c.faixas[fi];
            let chave = format!("h_mt{pos}");
            let h = self.v(&chave, 0.0);
            let esta = self.atual.as_ref().is_some_and(|a| a.id == f.id);
            let capa = self.capa_grade_el(f.capa.as_deref(), 40.0, t().raio.small, v, cx);
            let ids = ids.clone();
            l = l.child(
                div()
                    .id(("mt", pos))
                    .h(px(54.0))
                    .px(px(10.0))
                    .rounded(px(t().raio.medium))
                    .bg(if esta {
                        v.ac_a(0.10 + 0.04 * h)
                    } else {
                        hsla(com_alfa(v.p.text, 0.05 * h))
                    })
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .cursor_pointer()
                    .child(div().w(px(20.0)).flex().justify_center().child(if h > 0.5 {
                        ico("play", 14.0, v.texto()).into_any_element()
                    } else {
                        tipo(div(), t().tipo.callout)
                            .font_features(tnum())
                            .text_color(v.tenue())
                            .child((pos + 1).to_string())
                            .into_any_element()
                    }))
                    .child(capa)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                tipo(div(), t().tipo.body)
                                    .truncate()
                                    .font_weight(peso(550.0))
                                    .text_color(if esta { v.ac() } else { v.texto() })
                                    .child(f.titulo_ou_arquivo().to_owned()),
                            )
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .truncate()
                                    .text_color(v.fraco())
                                    .child(f.album.clone()),
                            ),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .font_features(tnum())
                            .text_color(v.tenue())
                            .child(plural(f.tocada_vezes as usize, tr!("vez"), tr!("vezes"))),
                    )
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |me, e: &MouseDownEvent, _, cx| {
                            me.menu_da_faixa(fi, Vec::new(), f32::from(e.position.x), f32::from(e.position.y));
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(
                            &Acao::TocarIds {
                                ids: ids.to_vec(),
                                inicio: pos,
                                aleatorio: false,
                            },
                            w,
                            cx,
                        );
                    })),
            );
        }
        l
    }

    /// O Destaque: o álbum que você mais toca dele (ou o último que chegou), grande.
    fn cartao_destaque(&mut self, ai: usize, mais: bool, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(c) = self.colecao.clone() else {
            return div().id("destaque");
        };
        let a = &c.albuns[ai];
        let h = self.v("h_destaque", 0.0);
        let capa = self.capa_grade_el(a.capa.as_deref(), 120.0, t().raio.medium, v, cx);
        div()
            .id("destaque")
            .w(px(360.0))
            .flex_none()
            .p(px(16.0))
            .rounded(px(t().raio.card))
            .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.05 + 0.05 * h)))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .cursor_pointer()
            .child(tipo(div(), t().tipo.title2).child(tr!("Destaque")))
            .child(
                div()
                    .flex()
                    .gap(px(14.0))
                    .items_center()
                    .child(div().relative().top(px(-3.0 * h)).child(capa))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(tipo(div(), t().tipo.micro).text_color(v.ac()).child(if mais {
                                tr!("O QUE VOCÊ MAIS TOCA")
                            } else {
                                tr!("CHEGOU POR ÚLTIMO")
                            }))
                            .child(tipo(div(), t().tipo.headline).line_clamp(2).child(a.titulo.clone()))
                            .child(
                                tipo(div(), t().tipo.caption).text_color(v.fraco()).child(
                                    [
                                        (a.ano > 0).then(|| a.ano.to_string()),
                                        Some(plural(a.faixas.len(), tr!("faixa"), tr!("faixas"))),
                                        (a.tocadas > 0).then(|| plural(a.tocadas as usize, tr!("vez"), tr!("vezes"))),
                                    ]
                                    .into_iter()
                                    .flatten()
                                    .collect::<Vec<_>>()
                                    .join(" · "),
                                ),
                            ),
                    ),
            )
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_destaque", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&Acao::AbrirAlbum(ai), w, cx)))
    }

    // ------------------------------------------------------------------ álbum

    /// As ações em massa da seleção do álbum (aparece com duas ou mais faixas selecionadas).
    pub(super) fn painel_selecao(&mut self, ai: usize, v: &V, cx: &mut Context<Self>) -> Option<Div> {
        let c = self.colecao.clone()?;
        let sel: Vec<usize> = c.albuns[ai]
            .faixas
            .iter()
            .copied()
            .filter(|i| self.sel_faixas.contains(i))
            .collect();
        if sel.len() < 2 {
            return None;
        }
        let ids: Vec<i64> = sel.iter().map(|&i| c.faixas[i].id).collect();
        let caminhos: Vec<String> = sel.iter().map(|&i| c.faixas[i].caminho.clone()).collect();
        let b1 = self.botao(
            "sel_seguida",
            Some("list-start"),
            tr!("Tocar em seguida"),
            false,
            v,
            cx,
            Acao::TocarEmSeguida(ids.clone()),
        );
        let b2 = self.botao(
            "sel_fila",
            Some("list-end"),
            tr!("Pôr na fila"),
            false,
            v,
            cx,
            Acao::AdicionarAFila(ids),
        );
        let b3 = self.botao(
            "sel_salvar",
            Some("bookmark"),
            tr!("Salvar"),
            false,
            v,
            cx,
            Acao::Pagina(AcaoPagina::Salvar(sel.clone())),
        );
        let b4 = self.botao(
            "sel_celular",
            Some("smartphone"),
            tr!("Baixar no celular"),
            false,
            v,
            cx,
            Acao::Pagina(AcaoPagina::ParaCelular(caminhos)),
        );
        let hm = self.v("h_sel_mais", 0.0);
        let sel_menu = sel.clone();
        let mais = tipo(div(), t().tipo.callout)
            .id("sel_mais")
            .h(px(36.0))
            .px(px(14.0))
            .rounded(px(t().raio.medium))
            .border_1()
            .border_color(v.borda())
            .bg(hsla(com_alfa(v.p.text, 0.04 + 0.05 * hm)))
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .child(ico("list-plus", 15.0, v.texto()))
            .child(tr!("Playlist e mais…"))
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_sel_mais", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, _, cx| {
                let (x, y) = me.mouse;
                me.menu_de_faixas(tr!("Seleção").to_owned(), &sel_menu, None, x, y);
                cx.notify();
            }));
        let limpar = self.botao(
            "sel_limpar",
            Some("x"),
            tr!("Limpar"),
            false,
            v,
            cx,
            Acao::Pagina(AcaoPagina::LimparSelecao),
        );
        Some(
            div()
                .p(px(14.0))
                .rounded(px(t().raio.card))
                .bg(v.ac_a(0.08))
                .border_1()
                .border_color(v.ac_a(0.3))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(ico("check-check", 16.0, v.ac()))
                        .child(tipo(div(), t().tipo.headline).child(trf!("{a0} selecionadas", a0 = sel.len())))
                        .child(div().flex_1())
                        .child(
                            tipo(div(), t().tipo.caption)
                                .text_color(v.tenue())
                                .child(tr!("Esc limpa")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(b1)
                        .child(b2)
                        .child(b3)
                        .child(b4)
                        .child(mais)
                        .child(limpar),
                ),
        )
    }

    // ------------------------------------------------------------------ faixa

    pub(super) fn detalhe_faixa(&mut self, fi: usize, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let Some(c) = self.colecao.clone() else { return div() };
        let Some(f) = c.faixas.get(fi) else { return div() };
        let Some(info) = self.info_da_faixa(fi, cx) else {
            return div();
        };
        let a = &c.albuns[f.album_idx];
        let voltar = self.botao_voltar(self.tela.nome(), v, cx);
        let oculta = self.oculta(&f.caminho);
        let tocar = self.botao(
            "fx_pg_tocar",
            Some("play"),
            tr!("Tocar"),
            true,
            v,
            cx,
            Acao::TocarIds {
                ids: a.faixas.iter().map(|&i| c.faixas[i].id).collect(),
                inicio: a.faixas.iter().position(|&i| i == fi).unwrap_or(0),
                aleatorio: false,
            },
        );
        let radio = self.botao(
            "fx_pg_radio",
            Some("radio-tower"),
            tr!("Rádio"),
            false,
            v,
            cx,
            Acao::Pagina(AcaoPagina::Radio(fi)),
        );
        let ocultar = self.botao(
            "fx_pg_oc",
            Some(if oculta { "eye" } else { "eye-off" }),
            if oculta { tr!("Mostrar") } else { tr!("Ocultar") },
            false,
            v,
            cx,
            Acao::Pagina(AcaoPagina::Ocultar(f.caminho.clone())),
        );
        let fundo = a.capa.as_deref().and_then(|h| self.fundo_de(h, cx));

        // artista(s) e álbum clicáveis
        let mut links = div().flex().flex_wrap().items_center().gap(px(6.0));
        for (k, nome) in f.artistas.iter().enumerate() {
            if k > 0 {
                links = links.child(tipo(div(), t().tipo.headline).text_color(v.fraco()).child(","));
            }
            links =
                links.child(self.link_pagina(&format!("fxa{k}"), nome, Acao::AbrirArtistaDoNome(nome.clone()), v, cx));
        }
        links = links
            .child(tipo(div(), t().tipo.headline).text_color(v.tenue()).child("·"))
            .child(self.link_pagina("fxal", &a.titulo, Acao::AbrirAlbum(f.album_idx), v, cx));
        let mut meta = Vec::new();
        if f.ano > 0 {
            meta.push(f.ano.to_string());
        }
        meta.push(tempo(f.duracao_ms as f64 / 1000.0));
        if f.tocada_vezes > 0 {
            meta.push(format!(
                "tocada {}",
                plural(f.tocada_vezes as usize, tr!("vez"), tr!("vezes"))
            ));
        }
        let cabeca = div()
            .flex()
            .items_end()
            .gap(px(28.0))
            .child(
                div()
                    .rounded(px(t().raio.large))
                    .shadow(sombra(4, self.escuro()))
                    .child(self.capa(f.capa.as_deref(), 200.0, t().raio.large, v)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(tipo(div(), t().tipo.micro).text_color(v.ac()).child(tr!("FAIXA")))
                            .when(oculta, |d| d.child(Self::selo(tr!("Escondida"), false, v))),
                    )
                    .child(
                        tipo(div(), t().tipo.display)
                            .line_clamp(2)
                            .child(f.titulo_ou_arquivo().to_owned()),
                    )
                    .child(links)
                    .child(
                        div()
                            .mt(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .text_color(v.fraco())
                                    .font_features(tnum())
                                    .child(meta.join(" · ")),
                            )
                            .child(Self::selo(f.qualidade(), false, v)),
                    )
                    .child(
                        div()
                            .mt(px(14.0))
                            .flex()
                            .gap(px(10.0))
                            .child(tocar)
                            .child(radio)
                            .child(ocultar),
                    ),
            );

        let aba = self.faixa_aba.min(ABAS_FAIXA.len() - 1);
        let abas = vec![
            AbaSub {
                rotulo: tr!("Letra").into(),
                icone: None,
                n: None,
            },
            AbaSub {
                rotulo: tr!("Créditos").into(),
                icone: None,
                n: None,
            },
            AbaSub {
                rotulo: tr!("Parecidas").into(),
                icone: None,
                n: Some(info.parecidas.len()),
            },
        ];
        let abas = self.abas_sublinhadas("fx_aba", abas, aba, |i| Acao::Pagina(AcaoPagina::AbaFaixa(i)), v, cx);
        let corpo = match aba {
            0 => self.letra_estatica(&info, v),
            1 => self.creditos_da_faixa(fi, &info, v),
            _ => {
                if info.parecidas.is_empty() {
                    tipo(div(), t().tipo.body)
                        .text_color(v.fraco())
                        .child(tr!("Nada parecido na coleção."))
                } else {
                    let l = info.parecidas.clone();
                    self.faixas_grade(&l, largura, l.len(), v, cx)
                }
            }
        };

        let pagina = div().size_full().relative().child(
            div()
                .id("det_faixa")
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(div().pb(px(18.0)).child(voltar))
                .child(cabeca)
                .child(div().mt(px(28.0)).child(abas))
                .child(div().pt(px(20.0)).child(corpo))
                .child(div().h(px(24.0))),
        );
        let mut raiz = div().size_full().relative();
        if let Some(f) = fundo {
            raiz = raiz.child(self.fundo_foto(f, v));
        }
        raiz.child(pagina)
    }

    fn link_pagina(&mut self, id: &str, texto: &str, acao: Acao, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let hk = format!("h_lk_{id}");
        let h = self.v(&hk, 0.0);
        tipo(div(), t().tipo.headline)
            .id(SharedString::from(format!("lk_{id}")))
            .cursor_pointer()
            .text_color(hsla(cor::misturar(v.p.text_muted, v.acento, h)))
            .when(h > 0.5, |d| d.underline())
            .child(texto.to_owned())
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao, w, cx)))
    }

    /// A letra inteira, sem acompanhar a música (a que acompanha fica no "tocando agora").
    fn letra_estatica(&self, info: &crate::paginas_ui::InfoFaixa, v: &V) -> Div {
        use core_meta::letras::Letra;
        let Some((letra, origem)) = &info.letra else {
            return div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    tipo(div(), t().tipo.title2)
                        .text_color(v.fraco())
                        .child(tr!("Sem letra")),
                )
                .child(tipo(div(), t().tipo.callout).text_color(v.tenue()).child(tr!(
                    "Ponha um .lrc ao lado do arquivo, deixe o app baixar do LRCLIB quando a faixa tocar, ou procure nos seus plugins."
                )));
        };
        let linhas: Vec<String> = match letra {
            Letra::Sincronizada(l) => l.iter().map(|x| x.texto.clone()).collect(),
            Letra::Simples(l) => l.clone(),
        };
        let mut d = div().flex().flex_col().gap(px(6.0)).max_w(px(760.0));
        for l in linhas {
            d = if l.trim().is_empty() {
                d.child(div().h(px(14.0)))
            } else {
                d.child(tipo(div(), t().tipo.title2).font_weight(peso(600.0)).child(l))
            };
        }
        let fonte = match origem {
            core_meta::letras::Origem::Lrclib => tr!("Letra: LRCLIB"),
            _ => tr!("Letra: do arquivo"),
        };
        d.child(
            tipo(div(), t().tipo.caption)
                .mt(px(18.0))
                .text_color(v.tenue())
                .child(fonte),
        )
    }

    /// Os créditos das etiquetas e de onde o arquivo veio.
    fn creditos_da_faixa(&self, fi: usize, info: &crate::paginas_ui::InfoFaixa, v: &V) -> Div {
        let Some(c) = self.colecao.as_ref() else { return div() };
        let f = &c.faixas[fi];
        let a = &c.albuns[f.album_idx];
        let mut pares: Vec<(String, String)> = Vec::new();
        pares.push((tr!("Intérpretes").into(), f.artistas_texto()));
        if !f.artistas_album.is_empty() {
            pares.push((tr!("Artista do álbum").into(), f.artistas_album.join(", ")));
        }
        for (papel, nome) in &info.creditos {
            pares.push((primeira_maiuscula(papel), nome.clone()));
        }
        pares.push((tr!("Álbum").into(), a.titulo.clone()));
        if f.numero > 0 {
            pares.push((
                tr!("Faixa").into(),
                if a.discos > 1 {
                    trf!("{a0} (disco {a1})", a0 = f.numero, a1 = f.disco.max(1))
                } else {
                    f.numero.to_string()
                },
            ));
        }
        if !f.generos.is_empty() {
            pares.push((tr!("Gêneros").into(), f.generos.join(", ")));
        }
        pares.push((tr!("Arquivo").into(), f.qualidade()));
        pares.push((tr!("De onde veio").into(), f.caminho.clone()));
        let mut grade = div().flex().flex_col().gap(px(12.0)).max_w(px(900.0));
        for (k, val) in pares {
            grade = grade.child(
                div()
                    .flex()
                    .gap(px(18.0))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .w(px(160.0))
                            .flex_none()
                            .text_color(v.tenue())
                            .child(k),
                    )
                    .child(tipo(div(), t().tipo.body).flex_1().min_w_0().child(val)),
            );
        }
        if info.creditos.is_empty() {
            grade = grade.child(
                tipo(div(), t().tipo.caption)
                    .mt(px(6.0))
                    .text_color(v.tenue())
                    .child(tr!(
                        "Compositor, produtor e os outros créditos aparecem quando estão nas etiquetas do arquivo."
                    )),
            );
        }
        grade
    }
}

fn primeira_maiuscula(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}
