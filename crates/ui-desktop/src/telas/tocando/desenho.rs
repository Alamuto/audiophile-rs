//! "Tocando agora" (R2.4): capa, dados e caminho do sinal à esquerda; letra sincronizada ou fila à
//! direita. Também a capa cheia (por cima de tudo) e o menu de contexto das faixas e álbuns.

use std::rc::Rc;
use std::time::{Duration, Instant};

use core_meta::letras::{self, Letra};
use gpui_kit::{IntoElement, ParentElement, Render, uniform_list};

use crate::render::*;
use crate::telas::barra::AcaoBarra;
use crate::telas::esteira::AlvoEsteira;
use crate::telas::tocando::Painel;
use crate::telas::tocando::{AcaoFila, LinhaFila, momento};

const LINHA_FILA: f32 = 56.0;

/// O que se arrasta na fila (e a prévia que segue o mouse).
#[derive(Clone)]
pub struct ArrastoFila {
    pub de: usize,
    pub titulo: String,
    pub fundo: Hsla,
    pub texto: Hsla,
}

impl Render for ArrastoFila {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        tipo(div(), t().tipo.callout)
            .px(px(14.0))
            .h(px(36.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded_full()
            .bg(self.fundo)
            .text_color(self.texto)
            .font_weight(peso(600.0))
            .shadow(sombra(4, true))
            .child(ico("grip-vertical", 14.0, self.texto))
            .child(self.titulo.clone())
    }
}

impl Casca {
    pub(crate) fn tela_tocando(&mut self, p: f32, ds: &mut Desenho, largura: f32, altura: f32) -> Div {
        let v = ds.v;
        let Some(a) = self.atual.clone() else {
            let b = self.botao(
                "tocar_tudo_vazio",
                Some("shuffle"),
                tr!("Tocar tudo no aleatório"),
                true,
                ds,
                Acao::TocarTudo,
            );
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(14.0))
                .child(Self::entrar(
                    div()
                        .size(px(76.0))
                        .rounded_full()
                        .bg(v.ac_a(0.12))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ico("audio-lines", 32.0, v.ac())),
                    0,
                    p,
                ))
                .child(Self::entrar(
                    tipo(div(), t().tipo.title2).child(tr!("Nada tocando")),
                    1,
                    p,
                ))
                .child(Self::entrar(
                    tipo(div(), t().tipo.body).text_color(v.fraco()).child(tr!(
                        "Escolha algo na coleção, na busca (Ctrl K) ou deixe o app escolher."
                    )),
                    2,
                    p,
                ))
                .child(Self::entrar(div().mt(px(6.0)).child(b), 3, p));
        };
        let util_l = largura - 72.0;
        let util_a = altura - 72.0;
        let esq_l = (util_l * 0.42).clamp(300.0, 520.0);
        let lado = (util_a * 0.56).min(esq_l).clamp(180.0, 420.0);
        let tp = suave(0.15, 1.0, p);

        let b_cheia = self.botao_icone(
            "capa_cheia",
            Icone("maximize-2", 16.0),
            false,
            tr!("Capa cheia (F11)"),
            ds,
            Acao::AlternarCapaCheia,
        );
        let b_mini = self.botao_icone(
            "abrir_mini",
            Icone("picture-in-picture-2", 16.0),
            false,
            tr!("Miniplayer"),
            ds,
            Acao::AlternarMini,
        );
        // o campo vem delimitado (";Thundercat;"): o primeiro pedaço do split era vazio e o clique não
        // achava o artista (retorno R9, item 7)
        let artista_principal = core_library::delimitado::de_delimitado(&a.artistas)
            .into_iter()
            .find(|n| core_model::texto::visivel(n))
            .unwrap_or_default();
        let h_art = self.v("h_art_toc", 0.0);
        let artista = tipo(div(), t().tipo.headline)
            .id("toc_artista")
            .text_color(hsla(cor::misturar(v.p.text_muted, v.acento, h_art)))
            .cursor_pointer()
            .truncate()
            .child(artistas(&a.artistas))
            .on_hover(ds.cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_art_toc", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click({
                let n = artista_principal.clone();
                ds.cx
                    .listener(move |me, _, w, cx| me.executar(&Acao::AbrirArtistaDoNome(n.clone()), w, cx))
            });
        let artista = Self::com_esteira(artista, Some(AlvoEsteira::Artista(artista_principal.clone())), ds.cx);
        let id_atual = a.id;
        let cfg_toc = self.motor.config().tocando.clone();
        let h_alb = self.v("h_alb_toc", 0.0);
        let album = tipo(div(), t().tipo.body)
            .id("toc_album")
            .text_color(hsla(cor::misturar(v.p.text_faint, v.acento, h_alb)))
            .cursor_pointer()
            .truncate()
            .child(
                [
                    if cfg_toc.mostrar_album {
                        a.album.clone()
                    } else {
                        String::new()
                    },
                    if cfg_toc.mostrar_ano && a.ano > 0 {
                        a.ano.to_string()
                    } else {
                        String::new()
                    },
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            )
            .on_hover(ds.cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_alb_toc", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(
                ds.cx
                    .listener(move |me, _, w, cx| me.executar(&Acao::AbrirAlbumDaFaixa(id_atual), w, cx)),
            );
        let album = Self::com_esteira(album, Some(AlvoEsteira::AlbumDaFaixa(id_atual)), ds.cx);

        let (nota, amada) = self.avaliacao_de(&a.caminho);
        let avaliar = div()
            .mt(px(6.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(self.estrelas_el(
                SharedString::from("toc_estrelas"),
                Rc::new(vec![a.caminho.clone()]),
                nota,
                18.0,
                0.55,
                ds,
            ))
            .child(self.coracao_el("toc_amei", vec![a.caminho.clone()], amada, 18.0, ds));
        let esquerda = div()
            .w(px(esq_l))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(18.0))
            .child(Self::com_esteira(
                div()
                    .id("capa_toc")
                    .botao_a11y(tr!("Capa cheia"))
                    .relative()
                    .w(px(lado))
                    .opacity(if self.tocando.voo.is_some() {
                        0.0
                    } else {
                        suave(0.0, 0.6, p)
                    })
                    .mt(px(if self.tocando.voo.is_some() {
                        0.0
                    } else {
                        16.0 * (1.0 - p)
                    }))
                    .child({
                        let c = self.tocando.caixa_capa_toc.clone();
                        canvas(move |b, _, _| c.set(b), |_, _, _, _| {}).absolute().size_full()
                    })
                    .rounded(px(t().raio.large))
                    .shadow(sombra(4, true))
                    .cursor_pointer()
                    .child(self.capa(a.capa.as_deref(), lado, t().raio.large, v))
                    .on_click(
                        ds.cx
                            .listener(|me, _, w, cx| me.executar(&Acao::AlternarCapaCheia, w, cx)),
                    ),
                Some(AlvoEsteira::Faixa(id_atual)),
                ds.cx,
            ))
            .child(
                div()
                    .opacity(tp)
                    .ml(px(16.0 * (1.0 - tp)))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(tipo(div(), t().tipo.micro).text_color(v.ac()).child(
                                if self.inst.estado == Estado::Tocando {
                                    tr!("TOCANDO AGORA")
                                } else {
                                    tr!("EM PAUSA")
                                },
                            ))
                            .child(div().flex().gap(px(4.0)).child(b_mini).child(b_cheia)),
                    )
                    .child(Self::com_esteira(
                        tipo(div(), t().tipo.title1)
                            .id("toc_titulo")
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(a.titulo.clone()),
                        Some(AlvoEsteira::Faixa(id_atual)),
                        ds.cx,
                    ))
                    .child(artista)
                    .child(album)
                    .child(avaliar)
                    .child(div().mt(px(14.0)).child(self.caminho_do_sinal(&a, v))),
            );

        // R7.13: o pacote de layout põe a letra e a fila do outro lado, ou as tira
        let lado = crate::layout::atual().painel_tocando;
        if lado == crate::layout::Lado::Oculta {
            return div().size_full().flex().justify_center().child(esquerda);
        }
        let painel = self.painel_direito(ds, util_a);
        let painel = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .opacity(suave(0.2, 1.0, p))
            .ml(px(30.0 * (1.0 - p)))
            .child(painel);
        if lado == crate::layout::Lado::Esquerda {
            div().size_full().flex().gap(px(40.0)).child(painel).child(esquerda)
        } else {
            div().size_full().flex().gap(px(40.0)).child(esquerda).child(painel)
        }
    }

    /// Formato, taxa e as etapas do sinal até a placa, em fichas.
    fn caminho_do_sinal(&self, a: &core_store::ParaTocar, v: &V) -> Div {
        let fonte = {
            let bits = if a.bits > 0 {
                format!("{} bits ", a.bits)
            } else {
                String::new()
            };
            let khz = format!("{:.1}", a.taxa as f64 / 1000.0);
            let khz = khz.strip_suffix(".0").unwrap_or(&khz).replace('.', i18n::virgula());
            trf!(
                "{a0} · {bits}{khz} kHz",
                a0 = a.formato.to_uppercase(),
                bits = bits,
                khz = khz
            )
        };
        let caminho = self.inst.saida.as_ref().map(|s| (s.bitperfect, s.caminho.clone()));
        let mut cadeia = div().flex().flex_wrap().items_center().gap(px(6.0));
        if let Some((_, etapas)) = &caminho {
            for (i, e) in etapas.iter().enumerate() {
                if i > 0 {
                    cadeia = cadeia.child(ico("chevron-right", 12.0, v.tenue()));
                }
                let destaque = matches!(
                    e,
                    core_audio::player::Etapa::Fonte { .. } | core_audio::player::Etapa::Saida { .. }
                );
                cadeia = cadeia.child(
                    tipo(div(), t().tipo.caption)
                        .px(px(9.0))
                        .h(px(24.0))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(if destaque {
                            v.ac_a(0.14)
                        } else {
                            hsla(com_alfa(v.p.surface_raised, 0.8))
                        })
                        .text_color(if destaque { v.texto() } else { v.fraco() })
                        .child(e.rotulo()),
                );
            }
        }
        let selo = caminho.as_ref().map(|(bp, _)| {
            let (cor_s, texto, icone) = if *bp {
                (t().tom_ok, tr!("Bit-perfect"), "shield-check")
            } else {
                (v.p.text_muted, tr!("Com processamento"), "sliders-horizontal")
            };
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(ico(icone, 14.0, hsla(cor_s)))
                .child(tipo(div(), t().tipo.caption).text_color(hsla(cor_s)).child(texto))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .font_features(tnum())
                            .child(fonte),
                    )
                    .children(selo),
            )
            .child(cadeia)
    }

    // ------------------------------------------------------------------ painel da direita

    fn painel_direito(&mut self, ds: &mut Desenho, altura: f32) -> Div {
        let v = ds.v;
        let seg = self.segmentado_painel(ds);
        let (extra, corpo): (Option<AnyElement>, AnyElement) = match self.tocando.painel {
            Painel::Letra => {
                let letra = self.letra.atual.as_ref().map(|(_, l)| l.clone());
                let origem = letra.as_ref().and_then(|l| l.as_ref()).map(|l| {
                    let (lt, o) = &**l;
                    let tipo_l = if lt.rica() {
                        tr!("palavra por palavra")
                    } else if lt.sincronizada() {
                        tr!("sincronizada")
                    } else {
                        tr!("sem tempos")
                    };
                    let dito = SharedString::from(format!("{tipo_l} · {}", o.nome()));
                    let dica = dito.clone();
                    tipo(div(), t().tipo.caption)
                        .id("letra_origem")
                        .max_w_full()
                        .truncate()
                        .text_color(v.tenue())
                        .tooltip(move |w, cx| Tooltip::new(dica.clone()).build(w, cx))
                        .child(dito)
                        .into_any_element()
                });
                (origem, self.vista_letra(letra, ds, altura).into_any_element())
            }
            Painel::Fila => {
                let n = self.tocando.fila_itens.len();
                let limpar = (n > 0).then(|| {
                    self.botao("fila_limpar", Some("x"), tr!("Limpar"), false, ds, Acao::LimparFila)
                        .into_any_element()
                });
                (limpar, self.vista_fila(ds).into_any_element())
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(t().raio.large))
            .bg(hsla(com_alfa(v.p.surface, 0.55)))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.45)))
            .overflow_hidden()
            .child(
                div()
                    .min_h(px(60.0))
                    .flex_none()
                    .px(px(16.0))
                    .py(px(8.0))
                    // no painel estreito, o que não cabe ao lado das abas desce
                    .flex()
                    .flex_wrap()
                    .gap_x(px(12.0))
                    .gap_y(px(6.0))
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(hsla(com_alfa(v.p.outline, 0.35)))
                    .child(seg)
                    .children(extra),
            )
            .child(div().flex_1().min_h_0().relative().child(corpo))
    }

    fn segmentado_painel(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        const W: f32 = 96.0;
        let i_atual = if self.tocando.painel == Painel::Letra { 0.0 } else { 1.0 };
        self.alvo("seg_painel", "smooth", i_atual);
        let x = self.v("seg_painel", i_atual);
        let mut seg = div()
            .relative()
            .flex()
            .p(px(3.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.surface_raised, 0.8)))
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(px(3.0 + W * x))
                    .w(px(W))
                    .h(px(30.0))
                    .rounded(px(t().raio.small + 1.0))
                    .bg(v.sup())
                    .shadow(sombra(2, self.escuro())),
            );
        let n_fila = self.tocando.fila_itens.len();
        for (i, (pn, nome, icone)) in [
            (Painel::Letra, tr!("Letra").to_owned(), "mic-vocal"),
            (
                Painel::Fila,
                if n_fila > 0 {
                    trf!("Fila · {a0}", a0 = formatar_num(n_fila as u64))
                } else {
                    tr!("Fila").to_owned()
                },
                "list-music",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let sel = pn == self.tocando.painel;
            seg = seg.child(
                tipo(div(), t().tipo.callout)
                    .id(("painel", i))
                    .relative()
                    .min_w(px(W))
                    .h(px(30.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .text_color(if sel { v.texto() } else { v.fraco() })
                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                    .child(ico(icone, 14.0, if sel { v.ac() } else { v.tenue() }))
                    .child(nome)
                    .on_click(
                        ds.cx
                            .listener(move |me, _, w, cx| me.executar(&Acao::Painel(pn), w, cx)),
                    ),
            );
        }
        seg
    }

    // ------------------------------------------------------------------ letra

    /// Um redesenho daqui a `passo`, enquanto a letra preenche (sem pedir quadro a 144 Hz quando nada
    /// mais mexe).
    pub(crate) fn agendar_tique(&mut self, passo: Duration, cx: &mut Context<Self>) {
        if self.tocando.tique_agendado {
            return;
        }
        self.tocando.tique_agendado = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(passo).await;
            let _ = this.update(cx, |me, cx| {
                me.tocando.tique_agendado = false;
                cx.notify();
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ fila

    fn vista_fila(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let n = self.tocando.fila_itens.len();
        if n == 0 {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(ico("list-music", 28.0, v.tenue()))
                .child(tipo(div(), t().tipo.headline).child(tr!("A fila está vazia")))
                .child(
                    tipo(div(), t().tipo.callout)
                        .text_color(v.fraco())
                        .child(tr!("Clique com o botão direito numa faixa ou álbum para pôr aqui.")),
                );
        }
        let vv = *v;
        let n_linhas = self.tocando.linhas_fila.len();
        let lista = uniform_list(
            "fila",
            n_linhas,
            ds.cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                r.map(|k| match me.tocando.linhas_fila.get(k).copied() {
                    Some(LinhaFila::Cabeca { bloco, inicio, n }) => {
                        me.cabeca_fila(k, bloco, inicio, n, &mut Desenho { v: &vv, cx })
                    }
                    Some(LinhaFila::Item(i)) => me.linha_fila(i, &mut Desenho { v: &vv, cx }),
                    None => div().id(("fila_nada", k)),
                })
                .collect()
            }),
        )
        .track_scroll(&self.rolagem("fila"))
        .size_full()
        .py(px(6.0));
        div().size_full().image_cache(self.capas_lru.clone()).child(lista)
    }

    /// R7.8: o cabeçalho de um bloco: de onde veio, quantas faltam, e embaralhar/repetir/tirar o bloco.
    fn cabeca_fila(&mut self, k: usize, bloco: u32, inicio: usize, n: usize, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let (nome, icone) = self.bloco(bloco);
        let ja_veio = self.tocando.linhas_fila[..k]
            .iter()
            .any(|l| matches!(l, LinhaFila::Cabeca { bloco: b, .. } if *b == bloco));
        let quando = match momento(inicio, n, self.tocando.fila_pos) {
            "A SEGUIR" if ja_veio => tr_chave!("CONTINUA"),
            m => m,
        };
        let passado = quando == "JÁ TOCOU";
        let repete = self.inst.repetir_bloco == Some(bloco);
        let faltam = self
            .tocando
            .fila_pos
            .map_or(n, |p| (inicio + n).saturating_sub((p + 1).max(inicio)));
        let botao = |id: &'static str,
                     icone: &'static str,
                     dica: &'static str,
                     ativo: bool,
                     acao: AcaoFila,
                     cx: &mut Context<Self>| {
            div()
                .id((id, k))
                .size(px(28.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .when(ativo, |d| d.bg(v.ac_a(0.16)))
                .hover(|s| s.bg(hsla(com_alfa(v.p.text, 0.10))))
                .cursor_pointer()
                .child(ico(icone, 14.0, if ativo { v.ac() } else { v.fraco() }))
                .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
                .botao_a11y(dica)
                .on_click(cx.listener(move |me, _, w, cx| {
                    cx.stop_propagation();
                    me.executar(&Acao::Fila(acao.clone()), w, cx);
                }))
        };
        let mut d = div()
            .id(("fila_bloco", k))
            .w_full()
            .h(px(LINHA_FILA))
            .px(px(14.0))
            .pt(px(10.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .opacity(if passado { 0.6 } else { 1.0 })
            .child(ico(
                icone,
                16.0,
                if quando == "TOCANDO DE" { v.ac() } else { v.fraco() },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        tipo(div(), t().tipo.micro)
                            .text_color(if quando == "TOCANDO DE" { v.ac() } else { v.tenue() })
                            .child(i18n::tr(quando)),
                    )
                    .child(
                        tipo(div(), t().tipo.callout)
                            .font_weight(peso(650.0))
                            .truncate()
                            .child(nome),
                    ),
            );
        if !passado && faltam > 0 {
            d = d
                .child(
                    tipo(div(), t().tipo.caption)
                        .font_features(tnum())
                        .text_color(v.tenue())
                        .child(formatar_num(faltam as u64)),
                )
                .when(faltam > 1, |d| {
                    d.child(botao(
                        "bloco_emb",
                        "shuffle",
                        tr!("Embaralhar este bloco"),
                        false,
                        AcaoFila::Embaralhar(bloco),
                        ds.cx,
                    ))
                })
                .child(botao(
                    "bloco_rep",
                    "repeat",
                    tr!("Repetir só este bloco"),
                    repete,
                    AcaoFila::Repetir(bloco),
                    ds.cx,
                ))
                .child(botao(
                    "bloco_x",
                    "x",
                    tr!("Tirar o bloco da fila"),
                    false,
                    AcaoFila::Tirar(bloco),
                    ds.cx,
                ));
        }
        // soltar uma faixa no cabeçalho a põe no começo do bloco
        d.drag_over::<ArrastoFila>(move |s, _, _, _| s.bg(hsla(com_alfa([0.5, 0.5, 0.5, 1.0], 0.12))))
            .on_drop(ds.cx.listener(move |me, a: &ArrastoFila, w, cx| {
                let para = if a.de < inicio {
                    inicio.saturating_sub(1)
                } else {
                    inicio
                };
                me.executar(&Acao::MoverNaFila { de: a.de, para }, w, cx);
            }))
    }

    fn linha_fila(&mut self, i: usize, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let Some(it) = self.tocando.fila_itens.get(i).cloned() else {
            return div().id(("fila", i));
        };
        let (titulo, artista, capa, dur) = self.rotulo_do_item(&it);
        // o artista leva à página dele (como nas linhas das playlists e da tabela de faixas)
        let ir_artista = self
            .por_id
            .get(&it.id)
            .and_then(|&fi| self.colecao.as_ref()?.faixas.get(fi)?.artistas.first().cloned())
            .map(Acao::AbrirArtistaDoNome);
        let artista_el = (!artista.is_empty()).then(|| {
            self.celula_link(("fila_art", i), artista.clone(), v.fraco(), ir_artista, ds)
                .text_size(px(t().tipo.caption.tamanho))
        });
        let atual = self.tocando.fila_pos == Some(i);
        let passada = self.tocando.fila_pos.is_some_and(|p| i < p);
        let tocando = atual && self.inst.estado == Estado::Tocando;
        let chave = format!("hq{i}");
        let h = self.v(&chave, 0.0);
        let capa_el = self.capa_grade_el(capa.as_deref(), 40.0, t().raio.small, ds);
        let num: AnyElement = if tocando {
            ico("audio-lines", 15.0, v.ac()).into_any_element()
        } else if h > 0.5 && !atual {
            ico("play", 14.0, v.texto()).into_any_element()
        } else {
            tipo(div(), t().tipo.caption)
                .font_features(tnum())
                .text_color(if atual { v.ac() } else { v.tenue() })
                .child(formatar_num(i as u64 + 1))
                .into_any_element()
        };
        let remover = div()
            .id(("fila_x", i))
            .size(px(28.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .opacity(revelar(h))
            .hover(|s| s.bg(hsla(com_alfa(v.p.text, 0.10))))
            .cursor_pointer()
            .child(ico("x", 14.0, v.fraco()))
            .tooltip(|w, cx| Tooltip::new(tr!("Tirar da fila")).build(w, cx))
            .botao_a11y(tr!("Tirar da fila"))
            .on_click(ds.cx.listener(move |me, _, w, cx| {
                cx.stop_propagation();
                me.executar(&Acao::RemoverDaFila(i), w, cx);
            }));
        let arrasto = ArrastoFila {
            de: i,
            titulo: titulo.clone(),
            fundo: hsla(v.acento),
            texto: V::h(v.sobre_ui),
        };
        div()
            .id(("fila", i))
            .w_full()
            .h(px(LINHA_FILA))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .bg(if atual {
                v.ac_a(0.12 + 0.04 * h)
            } else {
                hsla(com_alfa(v.p.text, 0.05 * h))
            })
            .opacity(if passada { 0.55 + 0.45 * h } else { 1.0 })
            .cursor_pointer()
            .child(
                div()
                    .w(px(14.0))
                    .opacity(0.3 + 0.7 * h)
                    .child(ico("grip-vertical", 14.0, v.tenue())),
            )
            .child(div().w(px(26.0)).flex().justify_center().child(num))
            .child(capa_el)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        tipo(div(), t().tipo.callout)
                            .truncate()
                            .font_weight(peso(if atual { 600.0 } else { 500.0 }))
                            .text_color(if atual { v.ac() } else { v.texto() })
                            .child(titulo),
                    )
                    .when_some(artista_el, |d, a| d.child(a)),
            )
            .when(dur > 0, |d| {
                d.child(
                    tipo(div(), t().tipo.caption)
                        .font_features(tnum())
                        .text_color(v.tenue())
                        .child(tempo(dur as f64 / 1000.0)),
                )
            })
            .child(remover)
            .on_hover(ds.cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("hq{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(
                ds.cx
                    .listener(move |me, _, w, cx| me.executar(&Acao::IrNaFila(i), w, cx)),
            )
            .on_drag(arrasto, |d, _, _, cx| cx.new(|_| d.clone()))
            .drag_over::<ArrastoFila>(move |s, _, _, _| {
                s.border_t_2().border_color(hsla(com_alfa([0.5, 0.5, 0.5, 1.0], 0.0)))
            })
            .on_drop(ds.cx.listener(move |me, d: &ArrastoFila, w, cx| {
                me.executar(&Acao::MoverNaFila { de: d.de, para: i }, w, cx);
            }))
    }

    /// A capa em voo entre a barra e o "Tocando agora", por cima de tudo, nas posições reais das duas
    /// pontas (lidas do quadro anterior).
    pub(crate) fn voo_vista(&mut self, v: &V) -> Option<AnyElement> {
        let ida = self.tocando.voo?;
        let a = self.atual.clone()?;
        let k = self.v("voo", 1.0).clamp(0.0, 1.0);
        let (de, para) = if ida {
            (self.tocando.caixa_capa_barra.get(), self.tocando.caixa_capa_toc.get())
        } else {
            (self.tocando.caixa_capa_toc.get(), self.tocando.caixa_capa_barra.get())
        };
        let mix = |x: gpui_kit::Pixels, y: gpui_kit::Pixels| f32::from(x) + (f32::from(y) - f32::from(x)) * k;
        let lado = mix(de.size.width, para.size.width);
        let (r_de, r_para) = if ida {
            (t().raio.small, t().raio.large)
        } else {
            (t().raio.large, t().raio.small)
        };
        let raio = r_de + (r_para - r_de) * k;
        // um leve arco: sobe um pouco no meio do caminho
        let arco = -24.0 * (std::f32::consts::PI * k).sin();
        Some(
            div()
                .absolute()
                .left(px(mix(de.origin.x, para.origin.x)))
                .top(px(mix(de.origin.y, para.origin.y) + arco))
                .rounded(px(raio))
                .shadow(sombra(4, true))
                .child(self.capa(a.capa.as_deref(), lado, raio, v))
                .into_any_element(),
        )
    }

    // ------------------------------------------------------------------ capa cheia

    pub(crate) fn capa_cheia_vista(&mut self, ds: &mut Desenho, largura: f32, altura: f32) -> Option<AnyElement> {
        let v = ds.v;
        let k = self.v("capa_cheia", 0.0).clamp(0.0, 1.0);
        if k < 0.005 && !self.tocando.capa_cheia {
            return None;
        }
        let a = self.atual.clone()?;
        // com os controles à vista, a capa divide a altura com eles; parado o mouse, eles somem e a capa
        // cresce para o espaço que sobrou (mola suave, a mesma que esconde os controles)
        let ui_agora = self.v("cc_ui", 1.0).clamp(0.0, 1.0);
        let base = (altura * 0.50).min(largura * 0.42).max(200.0);
        let grande = (altura * 0.70).min(largura * 0.56).max(base);
        let lado = base + (grande - base) * (1.0 - ui_agora);
        let escala = 0.94 + 0.06 * k;
        let tocando = self.inst.estado == Estado::Tocando;
        // a linha da letra que está sendo cantada, se houver
        let linha_atual = self
            .letra
            .atual
            .as_ref()
            .and_then(|(_, l)| l.clone())
            .and_then(|l| match &l.0 {
                Letra::Sincronizada(ls) => {
                    let ms = (self.posicao_agora() * 1000.0) as u64;
                    letras::linha_em(ls, ms)
                        .map(|i| ls[i].texto.clone())
                        .filter(|s| !s.is_empty())
                }
                Letra::Simples(_) => None,
            });
        let dur = self.duracao();
        let pos = self.posicao_agora();
        let frac = dur.map_or(0.0, |d| (pos / d).clamp(0.0, 1.0)) as f32;
        let b_ant = self.botao_icone(
            "cc_ant",
            Icone("skip-back", 22.0),
            false,
            tr!("Anterior"),
            ds,
            Acao::Anterior,
        );
        let b_prox = self.botao_icone(
            "cc_prox",
            Icone("skip-forward", 22.0),
            false,
            tr!("Próxima"),
            ds,
            Acao::Proxima,
        );
        let hp = self.v("h_cc_play", 0.0);
        let b_play = div()
            .id("cc_play")
            .size(px(60.0 + 4.0 * hp))
            .rounded_full()
            .bg(hsla(cor::misturar(v.acento, v.sobre_ui, 0.08 * hp)))
            .shadow(sombra(3, true))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(ico(if tocando { "pause" } else { "play" }, 24.0, V::h(v.sobre_ui)))
            .botao_a11y(if tocando { tr!("Pausar") } else { tr!("Tocar") })
            .on_hover(ds.cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_cc_play", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(ds.cx.listener(|me, _, w, cx| me.executar(&Acao::TocarPausar, w, cx)));
        let b_fechar = self.botao_icone(
            "cc_fechar",
            Icone("minimize-2", 18.0),
            false,
            tr!("Sair da capa cheia (Esc)"),
            ds,
            Acao::AlternarCapaCheia,
        );
        // R7.8: Amei, "+" e os 5 atalhos (Dispositivos, Compartilhar, Letra, Fila, Mais), como no celular
        let b_amei = {
            let c = a.caminho.clone();
            let (_, amada) = self.avaliacao_de(&c);
            Some(self.coracao_el("cc_amei", vec![c], amada, 20.0, ds))
        };
        let b_mais = self.botao_icone(
            "cc_mais",
            Icone("circle-plus", 20.0),
            false,
            tr!("Adicionar à playlist"),
            ds,
            Acao::Barra(AcaoBarra::Playlist),
        );
        use crate::telas::barra::AtalhoCheio as At;
        let atalhos: Vec<AnyElement> = [
            (
                "cc_disp",
                "monitor-speaker",
                tr!("Dispositivos"),
                AcaoBarra::DaCapaCheia(At::Dispositivos),
            ),
            ("cc_comp", "share-2", tr!("Compartilhar"), AcaoBarra::Compartilhar),
            ("cc_letra", "mic-vocal", tr!("Letra"), AcaoBarra::DaCapaCheia(At::Letra)),
            ("cc_fila", "list-music", tr!("Fila"), AcaoBarra::DaCapaCheia(At::Fila)),
            ("cc_mais2", "ellipsis", tr!("Mais"), AcaoBarra::DaCapaCheia(At::Mais)),
        ]
        .into_iter()
        .map(|(id, icone, rotulo, acao)| {
            div()
                .id(id)
                .size(px(36.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(hsla(com_alfa(v.p.text, 0.10))))
                .cursor_pointer()
                .child(ico(icone, 17.0, v.fraco()))
                .tooltip(move |w, cx| Tooltip::new(rotulo).build(w, cx))
                .botao_a11y(rotulo)
                .on_click(
                    ds.cx
                        .listener(move |me, _, w, cx| me.executar(&Acao::Barra(acao.clone()), w, cx)),
                )
                .into_any_element()
        })
        .collect();
        // controles e textos somem depois de 3 s sem mexer o mouse (a não ser que a opção peça sempre)
        let sempre = self.motor.config().tocando.controles_sempre;
        let parado = self.tocando.capa_cheia_mov.elapsed();
        let mostrar = sempre || parado < Duration::from_secs(3);
        self.alvo("cc_ui", "smooth", if mostrar { 1.0 } else { 0.0 });
        let ui = self.v("cc_ui", 1.0).clamp(0.0, 1.0);
        if !sempre && mostrar && self.tocando.capa_cheia {
            self.agendar_tique(
                Duration::from_secs(3).saturating_sub(parado) + Duration::from_millis(20),
                ds.cx,
            );
        }
        let mut fundo = div().absolute().size_full().bg(hsla(v.p.bg));
        if let Some(f) = self.aparencia.fundo_atual.clone() {
            fundo = fundo.child(img(f).absolute().size_full().object_fit(ObjectFit::Cover).opacity(0.75));
        }
        fundo = fundo.child(div().absolute().size_full().bg(gpui_kit::linear_gradient(
            180.0,
            gpui_kit::linear_color_stop(hsla(com_alfa(v.p.bg, 0.35)), 0.0),
            gpui_kit::linear_color_stop(hsla(com_alfa(v.p.bg, 0.80)), 1.0),
        )));
        Some(
            div()
                .id("capa_cheia")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .opacity(k)
                .occlude()
                .on_mouse_move(ds.cx.listener(|me, _: &MouseMoveEvent, _, cx| {
                    let antes = me.tocando.capa_cheia_mov.elapsed() >= Duration::from_secs(3);
                    me.tocando.capa_cheia_mov = Instant::now();
                    if antes {
                        cx.notify();
                    }
                }))
                .child(fundo)
                // os atalhos (Dispositivos, Compartilhar, Letra, Fila, Mais) ficam no canto, como ícones
                .child(
                    div()
                        .absolute()
                        .top(px(14.0))
                        .right(px(18.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .opacity(ui)
                        .children(atalhos)
                        .child(
                            div()
                                .w(px(1.0))
                                .h(px(20.0))
                                .mx(px(6.0))
                                .bg(hsla(com_alfa(v.p.text, 0.15))),
                        )
                        .child(b_fechar),
                )
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(22.0))
                        .child(
                            div()
                                .rounded(px(t().raio.large + 4.0))
                                .shadow(sombra(4, true))
                                .child(self.capa(a.capa.as_deref(), lado * escala, t().raio.large + 4.0, v)),
                        )
                        .child(
                            div()
                                .w(px(lado.max(420.0)))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(4.0))
                                .mt(px(12.0 * (1.0 - k)))
                                .child(
                                    tipo(div(), t().tipo.title1)
                                        .text_center()
                                        .line_clamp(2)
                                        .text_ellipsis()
                                        .child(a.titulo.clone()),
                                )
                                .child(
                                    tipo(div(), t().tipo.headline)
                                        .text_color(v.fraco())
                                        .text_center()
                                        .child(artistas(&a.artistas)),
                                ),
                        )
                        // a linha cantada, só quando há letra sincronizada
                        .when_some(linha_atual, |d, linha| {
                            d.child(
                                div()
                                    .h(px(30.0))
                                    .max_w(px(760.0))
                                    .px(px(24.0))
                                    .text_size(px(20.0))
                                    .line_height(px(30.0))
                                    .font_weight(peso(600.0))
                                    .text_color(hsla(com_alfa(v.p.text, 0.85)))
                                    .truncate()
                                    .child(linha),
                            )
                        })
                        // progresso e controles: somem juntos e devolvem o espaço à capa
                        .child(
                            div()
                                .h(px(118.0 * ui))
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(18.0))
                                .opacity(ui)
                                .child(
                                    div()
                                        .w(px(lado.max(420.0)))
                                        .flex()
                                        .items_center()
                                        .gap(px(12.0))
                                        .child(
                                            tipo(div(), t().tipo.caption)
                                                .font_features(tnum())
                                                .text_color(v.fraco())
                                                .child(tempo(pos)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .h(px(4.0))
                                                .rounded_full()
                                                .bg(hsla(com_alfa(v.p.text, 0.15)))
                                                .child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac())),
                                        )
                                        .child(
                                            tipo(div(), t().tipo.caption)
                                                .font_features(tnum())
                                                .text_color(v.fraco())
                                                .child(dur.map_or("–:––".into(), tempo)),
                                        ),
                                )
                                // "+" e Amei nas pontas dos controles, como no celular
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(28.0))
                                        .child(b_mais)
                                        .child(b_ant)
                                        .child(b_play)
                                        .child(b_prox)
                                        .children(b_amei),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    // ------------------------------------------------------------------ menu de contexto
}
