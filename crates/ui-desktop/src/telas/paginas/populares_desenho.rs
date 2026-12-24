//! A seção "Mais tocadas" da página do artista (aba Início): as mais ouvidas dele (ListenBrainz) junto com as
//! suas reproduções. As da coleção tocam; as que faltam aparecem como "Não baixada", com "Baixar" (que pede
//! à esteira, depois de confirmar) e "Baixar todas as que faltam", com progresso e "Cancelar".

use std::rc::Rc;

use crate::render::*;
use crate::telas::paginas::AcaoPagina;
use crate::telas::paginas::populares::{self, ItemPopular};

impl Casca {
    /// A seção, ou `None` quando não há nada a mostrar (nem popularidade nem faixa tocada).
    pub(crate) fn secao_mais_tocadas(
        &mut self,
        nome: &str,
        faixas: &[usize],
        v: &V,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let c = self.colecao.clone()?;
        let pop = self.populares_de(nome, cx);
        let carregando = pop.is_none();
        let pop = pop.unwrap_or_default();
        let itens = populares::juntar(&pop, faixas, &c, populares::MOSTRAR);
        if itens.is_empty() && !carregando {
            return None;
        }
        let faltam: Vec<(String, String)> = itens
            .iter()
            .filter_map(|i| match i {
                ItemPopular::Falta(p) => Some((populares::consulta(nome, p), p.titulo.clone())),
                ItemPopular::Tem { .. } => None,
            })
            .filter(|(q, _)| !self.paginas.populares.pedidas.contains(q))
            .collect();
        let ids: Rc<Vec<i64>> = Rc::new(
            itens
                .iter()
                .filter_map(|i| match i {
                    ItemPopular::Tem { fi, .. } => Some(c.faixas[*fi].id),
                    ItemPopular::Falta(_) => None,
                })
                .collect(),
        );

        // o topo: título, de onde vem e "Baixar todas as que faltam" (ou o progresso)
        let lote = self.paginas.populares.lote.as_ref().map(|l| (l.feitas, l.total));
        let acoes: AnyElement = match lote {
            Some((feitas, total)) => {
                let frac = if total == 0 { 0.0 } else { feitas as f32 / total as f32 };
                let cancelar = self.botao(
                    "pop_cancelar",
                    Some("x"),
                    tr!("Cancelar"),
                    false,
                    v,
                    cx,
                    Acao::Pagina(AcaoPagina::CancelarPopulares),
                );
                div()
                    .id("pop_lote")
                    .w(px(280.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_features(tnum())
                                    .child(trf!(
                                        "Pedindo {a0} de {a1}",
                                        a0 = formatar_num(feitas as u64),
                                        a1 = formatar_num(total as u64)
                                    )),
                            )
                            .child(cancelar),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded_full()
                            .bg(hsla(com_alfa(v.p.text, 0.10)))
                            .child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac())),
                    )
                    .into_any_element()
            }
            None if faltam.len() > 1 => self
                .botao(
                    "pop_baixar_todas",
                    Some("download"),
                    trf!(
                        "Baixar todas as que faltam ({a0})",
                        a0 = formatar_num(faltam.len() as u64)
                    ),
                    false,
                    v,
                    cx,
                    Acao::Pagina(AcaoPagina::BaixarFaltando(faltam.clone())),
                )
                .into_any_element(),
            None => div().into_any_element(),
        };
        let topo = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(tipo(div(), t().tipo.title2).child(tr!("Mais tocadas")))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .truncate()
                            .text_color(v.tenue())
                            .child(if carregando {
                                tr!("Procurando as mais ouvidas…")
                            } else if pop.is_empty() {
                                tr!("Pelas suas reproduções")
                            } else {
                                tr!("Pelo ListenBrainz e pelas suas reproduções")
                            }),
                    ),
            )
            .child(acoes);

        let mut lista = div().id("pop_lista").flex().flex_col();
        let mut n_tem = 0;
        for (pos, it) in itens.iter().enumerate() {
            let linha = match it {
                ItemPopular::Tem { fi, escutas } => {
                    let inicio = n_tem;
                    n_tem += 1;
                    self.linha_popular_tem(pos, *fi, *escutas, ids.clone(), inicio, v, cx)
                }
                ItemPopular::Falta(p) => {
                    let q = populares::consulta(nome, p);
                    let pedida = self.paginas.populares.pedidas.contains(&q);
                    self.linha_popular_falta(pos, p, q, pedida, v, cx)
                }
            };
            lista = lista.child(linha);
        }
        Some(
            div()
                .id("mais_tocadas")
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(topo)
                .child(lista),
        )
    }

    fn numero_popular(pos: usize, h: f32, v: &V) -> AnyElement {
        if h > 0.5 {
            ico("play", 14.0, v.texto()).into_any_element()
        } else {
            tipo(div(), t().tipo.callout)
                .font_features(tnum())
                .text_color(v.tenue())
                .child((pos + 1).to_string())
                .into_any_element()
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "uma linha da seção: a faixa, a fila que ela toca e onde começa"
    )]
    fn linha_popular_tem(
        &mut self,
        pos: usize,
        fi: usize,
        escutas: u64,
        ids: Rc<Vec<i64>>,
        inicio: usize,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Some(c) = self.colecao.clone() else {
            return div().id(("pop", pos));
        };
        let f = &c.faixas[fi];
        let chave = format!("h_pop{pos}");
        let h = self.v(&chave, 0.0);
        let esta = self.atual.as_ref().is_some_and(|a| a.id == f.id);
        let capa = self.capa_grade_el(f.capa.as_deref(), 40.0, t().raio.small, v, cx);
        // suas reproduções; a popular que você nunca tocou fica sem número (o lugar na lista já diz)
        let direita = if f.tocada_vezes > 0 {
            crate::telas::colecao::desenho::plural(f.tocada_vezes as usize, tr!("vez"), tr!("vezes"))
        } else {
            String::new()
        };
        let _ = escutas;
        div()
            .id(("pop", pos))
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
            .child(
                div()
                    .w(px(20.0))
                    .flex()
                    .justify_center()
                    .child(Self::numero_popular(pos, h, v)),
            )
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
                    .child(direita),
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
                        inicio,
                        aleatorio: false,
                    },
                    w,
                    cx,
                );
            }))
    }

    fn linha_popular_falta(
        &mut self,
        pos: usize,
        p: &core_store::populares::Popular,
        consulta: String,
        pedida: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chave = format!("h_pop{pos}");
        let h = self.v(&chave, 0.0);
        let hb = self.v(&format!("h_popb{pos}"), 0.0);
        let capa = self.capa_grade_el(None, 40.0, t().raio.small, v, cx);
        let titulo = p.titulo.clone();
        let selo = tipo(div(), t().tipo.micro)
            .px(px(6.0))
            .py(px(2.0))
            .rounded_full()
            .bg(hsla(com_alfa(t().tom_aviso, 0.14)))
            .text_color(crate::acesso_ui::tom(t().tom_aviso))
            .child(if pedida { tr!("PEDIDA") } else { tr!("NÃO BAIXADA") });
        let botao: AnyElement = if pedida {
            div()
                .w(px(28.0))
                .flex()
                .justify_center()
                .child(ico("check", 15.0, crate::acesso_ui::tom(t().tom_ok)))
                .into_any_element()
        } else {
            let anel = v.ac();
            let rotulo = tr!("Baixar");
            div()
                .id(("pop_baixar", pos))
                .tab_index(0)
                .h(px(30.0))
                .px(px(12.0))
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(6.0))
                .border_1()
                .border_color(hsla(com_alfa(v.p.outline, 0.6 + 0.4 * hb)))
                .bg(hsla(com_alfa(v.p.text, 0.04 + 0.06 * hb)))
                .focus_visible(move |s| s.border_color(anel))
                .cursor_pointer()
                .child(ico("download", 14.0, v.texto()))
                .child(tipo(div(), t().tipo.callout).child(rotulo))
                .botao_a11y(trf!("Baixar “{titulo}”", titulo = titulo.clone()))
                .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                    me.alvo(&format!("h_popb{pos}"), "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(cx.listener(move |me, _, w, cx| {
                    cx.stop_propagation();
                    me.executar(
                        &Acao::Pagina(AcaoPagina::BaixarPopular {
                            consulta: consulta.clone(),
                            titulo: titulo.clone(),
                        }),
                        w,
                        cx,
                    );
                }))
                .into_any_element()
        };
        div()
            .id(("pop", pos))
            .h(px(54.0))
            .px(px(10.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, 0.05 * h)))
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(
                div().w(px(20.0)).flex().justify_center().child(
                    tipo(div(), t().tipo.callout)
                        .font_features(tnum())
                        .text_color(v.tenue())
                        .child((pos + 1).to_string()),
                ),
            )
            .child(div().opacity(0.45).child(capa))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .min_w_0()
                            .child(
                                tipo(div(), t().tipo.body)
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(peso(550.0))
                                    .text_color(v.fraco())
                                    .child(p.titulo.clone()),
                            )
                            .child(div().flex_none().child(selo)),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .truncate()
                            .text_color(v.tenue())
                            .child(p.album.clone()),
                    ),
            )
            .child(botao)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
    }
}
