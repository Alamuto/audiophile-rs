//! A tela Repetidas: cada música com as versões lado a lado.

use super::colecao::plural;
use super::plugins::etiqueta;
use super::*;
use crate::repetidas_ui::{AcaoRepetidas, PAGINA};

fn a(x: AcaoRepetidas) -> Acao {
    Acao::Repetidas(x)
}

impl Casca {
    pub(super) fn tela_repetidas(&mut self, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let grupos = self.repetidas();
        let filtro = self.repetidas_ui.filtro;
        let seg = self.segmentos(
            "rep_filtro",
            &[
                ("copy", tr!("Todas")),
                ("disc-3", tr!("No mesmo álbum")),
                ("library", tr!("Em álbuns diferentes")),
            ],
            filtro,
            172.0,
            (0..3).map(|i| a(AcaoRepetidas::Filtro(i))).collect(),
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
                tr!("A mesma música guardada mais de uma vez. O que você tirar vai para a lixeira do app."),
                v,
            ))
            .child(seg);
        let mut corpo = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .pb(px(48.0))
            .child(Self::entrar(topo, 0, p));
        match grupos {
            None => {
                corpo = corpo.child(Self::vazio_slsk(
                    "loader-circle",
                    tr!("Lendo a coleção…"),
                    tr!("Um instante."),
                    true,
                    None,
                    v,
                ));
            }
            Some(g) if g.is_empty() => {
                let texto = match filtro {
                    1 => tr!("Nenhum álbum tem a mesma faixa duas vezes."),
                    2 => tr!("Nenhuma faixa aparece em mais de um álbum."),
                    _ => tr!("Cada música da coleção está guardada uma vez só."),
                };
                corpo = corpo.child(Self::entrar(
                    div().child(Self::vazio_slsk(
                        "copy-check",
                        tr!("Nada repetido"),
                        texto,
                        false,
                        None,
                        v,
                    )),
                    1,
                    p,
                ));
            }
            Some(g) => {
                let total = g.len();
                let sobram: usize = g.iter().map(|x| x.len() - 1).sum();
                let mostrar = self.repetidas_ui.mostrando.max(PAGINA);
                corpo = corpo.child(Self::entrar(
                    tipo(div(), t().tipo.callout).text_color(v.fraco()).child(trf!(
                        "{a0} · {a1} a mais",
                        a0 = plural(total, tr!("música repetida"), tr!("músicas repetidas")),
                        a1 = plural(sobram, tr!("arquivo"), tr!("arquivos"))
                    )),
                    1,
                    p,
                ));
                for (n, x) in g.iter().take(mostrar).enumerate() {
                    let cartao = self.repetidas_grupo(x, v, cx);
                    corpo = corpo.child(Self::entrar(cartao, 2 + n.min(6), p));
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
        div().size_full().child(
            div()
                .id("rep_rola")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.repetidas_ui.rolagem)
                .child(corpo),
        )
    }

    fn repetidas_grupo(&mut self, g: &[usize], v: &V, cx: &mut Context<Self>) -> Div {
        let Some(c) = self.colecao.clone() else { return div() };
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
        let ocupado = self
            .repetidas_ui
            .fazendo
            .is_some_and(|id| g.iter().any(|&i| c.faixas[i].id == id));
        let mut cartao = div()
            .w_full()
            .p(px(16.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .opacity(if ocupado { 0.6 } else { 1.0 })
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
                    .child(if ocupado {
                        Self::girando(18.0, v).into_any_element()
                    } else {
                        comparar.into_any_element()
                    }),
            );
        let nota = |i: usize| (c.faixas[i].bits, c.faixas[i].taxa, c.faixas[i].kbps);
        // só há "melhor" quando a qualidade difere
        let difere = g.iter().any(|&i| nota(i) != nota(g[0]));
        for &i in g {
            let f = &c.faixas[i];
            let (id, caminho) = (f.id, f.caminho.clone());
            let capa = self.capa_grade_el(f.capa.as_deref(), 40.0, t().raio.small, v, cx);
            let tocar = self.mini_botao(
                ("rep_tocar", id as usize),
                "play",
                tr!("Tocar"),
                false,
                v,
                cx,
                Acao::TocarEmSeguida(vec![id]),
            );
            let pasta = self.mini_botao(
                ("rep_pasta", id as usize),
                "folder-search",
                tr!("Mostrar na pasta"),
                false,
                v,
                cx,
                Acao::MostrarNaPasta(caminho.clone()),
            );
            let ficar = self.mini_botao(
                ("rep_ficar", id as usize),
                "check",
                tr!("Ficar com esta"),
                true,
                v,
                cx,
                a(AcaoRepetidas::Ficar(id)),
            );
            let hk = format!("h_rep{id}");
            let h = self.v(&hk, 0.0);
            cartao = cartao.child(
                div()
                    .id(("rep_linha", id as usize))
                    .p(px(8.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(com_alfa(v.p.text, 0.045 * h)))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .child(capa)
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
                    )
                    .when(difere && nota(i) == nota(g[0]), |d| {
                        d.child(etiqueta(tr!("Melhor qualidade"), t().tom_ok))
                    })
                    .child(etiqueta(&f.qualidade(), v.p.text_muted))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .flex_none()
                            .text_color(v.tenue())
                            .child(tempo(f.duracao_ms as f64 / 1000.0)),
                    )
                    .child(tocar)
                    .child(pasta)
                    .when(!ocupado, |d| d.child(ficar)),
            );
        }
        cartao
    }
}
