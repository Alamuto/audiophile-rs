//! O desenho da aba Descobrir: o feed de prévias, uma faixa por vez.

use crate::registro_ui::Ouvir as _;
use crate::render::*;
use crate::telas::barra::visual;

impl Casca {
    /// A aba Descobrir (R7.2; o feed de prévias chega na R7.5).
    pub(crate) fn tela_descobrir(&mut self, p: f32, ds: &mut Desenho, largura: f32, altura: f32) -> Div {
        let v = ds.v;
        use crate::telas::descobrir::{AcaoDescobrir as D, PREVIA};
        let generos = self.descobrir.generos.clone();
        let atual_g = self.descobrir.genero.clone();
        // fichas: "Para você" e os gêneros com faixas suficientes
        let mut fichas = div().flex().flex_wrap().gap(px(8.0));
        let mut opcoes: Vec<(Option<String>, String)> = vec![(None, tr!("Para você").into())];
        opcoes.extend(generos.into_iter().map(|g| (Some(g.clone()), g)));
        for (i, (g, nome)) in opcoes.into_iter().enumerate() {
            let ativa = g == atual_g;
            let hk = format!("h_desc_g{i}");
            let h = self.v(&hk, 0.0);
            fichas = fichas.child(
                tipo(div(), t().tipo.callout)
                    .id(("desc_g", i))
                    .h(px(32.0))
                    .px(px(14.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .font_weight(peso(if ativa { 600.0 } else { 500.0 }))
                    .bg(if ativa {
                        v.ac()
                    } else {
                        hsla(cor::misturar(v.p.surface_raised, v.p.text, 0.05 * h))
                    })
                    .text_color(if ativa { V::h(v.sobre) } else { v.texto() })
                    .when(i == 0, |d| {
                        d.child(ico("sparkles", 14.0, if ativa { V::h(v.sobre) } else { v.fraco() }))
                    })
                    .child(nome)
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(
                        ds.cx
                            .ouvir(move |me, _, w, cx| me.executar(&Acao::Descobrir(D::Genero(g.clone())), w, cx)),
                    ),
            );
        }
        let topo = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(Self::cabecalho(
                tr!("Descobrir"),
                tr!("Prévias da sua coleção, começando no melhor trecho. O que você menos ouviu vem antes."),
                v,
            ))
            .child(fichas);

        let Some(c) = self.colecao.clone() else {
            return div().size_full().child(Self::entrar(topo, 0, p));
        };
        let Some(fi) = self.faixa_descobrir() else {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .gap(px(24.0))
                .child(Self::entrar(topo, 0, p))
                .child(Self::entrar(
                    tipo(div(), t().tipo.body)
                        .text_color(v.fraco())
                        .child(tr!("Nada para descobrir aqui: escolha outro gênero.")),
                    1,
                    p,
                ));
        };
        let f = c.faixas[fi].clone();
        let a = &c.albuns[f.album_idx];
        // com pouca altura (janela mínima, aviso aberto) a capa encolhe até 160; se nem assim couber, a página rola
        let lado = (altura - 330.0)
            .clamp(160.0, 460.0)
            .min(largura - 72.0 - 188.0 * crate::tokens::escala().max(1.35));
        let k = self.v("desc_troca", 1.0);
        let dir = self.descobrir.direcao;
        let dur = f.duracao_ms as f64 / 1000.0;
        let onda = self.descobrir.ondas.get(&f.caminho).cloned().flatten();
        let climax = onda.as_ref().map_or(dur * 0.3, |o| o.climax);
        let tocando_esta = self.atual.as_ref().is_some_and(|x| x.caminho == f.caminho);
        let pos = if tocando_esta { self.posicao_agora() } else { climax };
        let frac = if dur > 0.0 {
            (pos / dur).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let previa = self
            .descobrir
            .inicio
            .map_or(0.0, |t| (t.elapsed().as_secs_f32() / PREVIA.as_secs_f32()).min(1.0));
        let tocando = self.inst.estado == core_audio::player::Estado::Tocando && tocando_esta;
        if tocando {
            // a barrinha da prévia anda a cada quadro
            ds.cx.notify();
        }
        let cor_onda = v.ac();
        let resto = hsla(com_alfa(v.p.text, 0.22));
        let janela = if dur > 0.0 {
            (
                (climax / dur) as f32,
                ((climax + PREVIA.as_secs_f64()) / dur).min(1.0) as f32,
            )
        } else {
            (0.0, 0.0)
        };
        let cresce = 1.0;
        let forma = div()
            .w(px(lado))
            .h(px(36.0))
            .relative()
            .child(
                // a janela da prévia, um realce atrás da onda
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(janela.0))
                    .w(relative((janela.1 - janela.0).max(0.0)))
                    .rounded(px(6.0))
                    .bg(v.ac_a(0.10)),
            )
            .when_some(onda.clone(), |d, o| {
                d.child(
                    canvas(
                        |_, _, _| {},
                        move |b, _, w, _| {
                            let n = ((f32::from(b.size.width) / 4.0) as usize).clamp(24, 160);
                            visual::pintar_picos(b, &o.em(n), frac, cresce, cor_onda, resto, w);
                        },
                    )
                    .absolute()
                    .size_full(),
                )
            });

        let caminho = f.caminho.clone();
        let (_, amada) = self.avaliacao_de(&caminho);
        let amei = self.coracao_el("desc_amei", vec![caminho.clone()], amada, 22.0, ds);
        let salva = self.salva_descobrir();
        let acao_redonda = |me: &mut Self,
                            id: &'static str,
                            icone: &'static str,
                            rotulo: &'static str,
                            ativo: bool,
                            acao: Acao,
                            cx: &mut Context<Self>| {
            let hk = format!("h_{id}");
            let h = me.v(&hk, 0.0);
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .id(id)
                        .size(px(52.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(if ativo {
                            v.ac()
                        } else {
                            hsla(cor::misturar(v.p.surface_raised, v.p.text, 0.06 + 0.08 * h))
                        })
                        .shadow(sombra(if h > 0.3 { 3 } else { 1 }, me.escuro()))
                        .child(ico(icone, 22.0, if ativo { V::h(v.sobre) } else { v.texto() }))
                        .botao_a11y(rotulo)
                        .tooltip(move |w, cx| Tooltip::new(rotulo).build(w, cx))
                        .on_hover(cx.ouvir(move |me, e: &bool, _, cx| {
                            me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                            cx.notify();
                        }))
                        .on_click(cx.ouvir(move |me, _, w, cx| me.executar(&acao, w, cx))),
                )
                .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(rotulo))
        };
        let acoes = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .items_center()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .size(px(52.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(hsla(cor::misturar(v.p.surface_raised, v.p.text, 0.06)))
                            .child(amei),
                    )
                    .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(tr!("Amei"))),
            )
            .child(acao_redonda(
                self,
                "desc_salvar",
                if salva { "bookmark-check" } else { "bookmark" },
                if salva { tr!("Salva") } else { tr!("Salvar") },
                salva,
                Acao::Descobrir(D::Salvar),
                ds.cx,
            ))
            .child(acao_redonda(
                self,
                "desc_inteira",
                "play",
                tr!("Tocar inteira"),
                false,
                Acao::Descobrir(D::TocarInteira),
                ds.cx,
            ))
            .child(acao_redonda(
                self,
                "desc_album",
                "disc-3",
                tr!("Álbum"),
                false,
                Acao::Descobrir(D::AbrirAlbum),
                ds.cx,
            ));
        let navegar = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(acao_redonda(
                self,
                "desc_ant",
                "chevron-up",
                tr!("Anterior"),
                false,
                Acao::Descobrir(D::Anterior),
                ds.cx,
            ))
            .child(acao_redonda(
                self,
                "desc_prox",
                "chevron-down",
                tr!("Próxima"),
                false,
                Acao::Descobrir(D::Proxima),
                ds.cx,
            ));

        let seguinte = self.descobrir.feed.get(self.descobrir.i + 1).map(|&j| {
            let g = &c.faixas[j];
            trf!(
                "A seguir: {a0} · {a1}",
                a0 = g.titulo_ou_arquivo(),
                a1 = g.artistas.join(", ")
            )
        });
        let capa = div()
            .id("desc_capa")
            .botao_a11y(tr!("Tocar ou pausar"))
            .relative()
            .cursor_pointer()
            .rounded(px(t().raio.large))
            .shadow(sombra(5, self.escuro()))
            .child(self.capa(f.capa.as_deref(), lado, t().raio.large, v))
            .child(
                // a barrinha da prévia (30 s) por cima da capa
                div()
                    .absolute()
                    .left(px(16.0))
                    .right(px(16.0))
                    .bottom(px(14.0))
                    .h(px(4.0))
                    .rounded_full()
                    .bg(hsla(com_alfa([1.0, 1.0, 1.0, 1.0], 0.25)))
                    .child(
                        div()
                            .h_full()
                            .w(relative(previa))
                            .rounded_full()
                            .bg(hsla([1.0, 1.0, 1.0, 1.0])),
                    ),
            )
            .when(!tocando, |d| {
                d.child(
                    div().absolute().inset_0().flex().items_center().justify_center().child(
                        div()
                            .size(px(72.0))
                            .rounded_full()
                            .bg(hsla(com_alfa([0.0, 0.0, 0.0, 1.0], 0.45)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ico("play", 30.0, hsla([1.0, 1.0, 1.0, 1.0]))),
                    ),
                )
            })
            .on_click(
                ds.cx
                    .ouvir(|me, _, w, cx| me.executar(&Acao::Descobrir(D::Alternar), w, cx)),
            );
        let generos_txt = f.generos.join(" · ");
        let linha_info = [
            a.titulo.clone(),
            if a.ano > 0 { a.ano.to_string() } else { String::new() },
            generos_txt,
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        let cartao = div()
            .relative()
            .top(px(dir * 40.0 * (1.0 - k)))
            .opacity(0.3 + 0.7 * k)
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(capa)
            .child(
                div()
                    .w(px(lado))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        tipo(div(), t().tipo.title1)
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(f.titulo_ou_arquivo().to_owned()),
                    )
                    .child(
                        tipo(div(), t().tipo.body)
                            .text_color(v.texto())
                            .truncate()
                            .child(f.artistas.join(", ")),
                    )
                    .child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.fraco())
                            .truncate()
                            .child(linha_info),
                    ),
            )
            .child(forma);
        let palco = div()
            .flex_grow(1.0)
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(36.0))
            .child(navegar.flex_none())
            .child(cartao)
            .child(acoes.flex_none())
            .on_scroll(ds.cx.ouvir(|me, ev: &gpui_kit::ScrollEvent, w, cx| {
                // a roda sobre o palco troca a faixa (não rola a página)
                cx.stop_propagation();
                let d = f32::from(ev.delta.pixel_delta(px(20.0)).y);
                if d.abs() < 4.0
                    || me
                        .descobrir
                        .giro
                        .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(450))
                {
                    return;
                }
                me.descobrir.giro = Some(std::time::Instant::now());
                let a = if d < 0.0 { D::Proxima } else { D::Anterior };
                me.executar(&Acao::Descobrir(a), w, cx);
            }));
        let rodape = div()
            .flex()
            .flex_wrap()
            .justify_between()
            .gap(px(t().esp("x4")))
            .child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(tr!(
                "↑ ↓ ou a roda do mouse trocam · S salva · Enter toca inteira · Espaço pausa"
            )))
            .when_some(seguinte, |d, s| {
                d.child(
                    tipo(div().min_w_0(), t().tipo.caption)
                        .text_color(v.fraco())
                        .truncate()
                        .child(s),
                )
            });
        div().size_full().image_cache(self.capas_lru.clone()).child(
            div()
                .id("desc_pagina")
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(Self::entrar(topo, 0, p))
                .child(palco)
                .child(rodape),
        )
    }
}
