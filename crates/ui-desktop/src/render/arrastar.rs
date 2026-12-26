//! Arrastar faixas para uma playlist (R2.7d). Faixas, álbuns e a seleção da lista de faixas se
//! arrastam; enquanto o arrasto dura, um painel desliza da direita com as playlists, e soltar numa
//! delas adiciona (ou, em "Nova playlist", cria uma com o que foi solto).

use super::*;
use std::rc::Rc;

use crate::telas::playlists::AcaoLista;

/// O que vai na mão durante o arrasto.
#[derive(Clone)]
pub struct ArrastoFaixas {
    pub caminhos: Rc<Vec<String>>,
    pub rotulo: String,
    pub fundo: Hsla,
    pub texto: Hsla,
    /// avisa a casca que há faixas na mão (o GPUI não diz o tipo do arrasto ativo)
    pub ativo: Rc<std::cell::Cell<bool>>,
}

impl Render for ArrastoFaixas {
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
            .child(ico("list-music", 14.0, self.texto))
            .child(self.rotulo.clone())
    }
}

impl Casca {
    /// Deixa o elemento arrastável levando estas faixas.
    pub(crate) fn arrastavel(&self, el: Stateful<Div>, caminhos: Vec<String>, rotulo: String, v: &V) -> Stateful<Div> {
        if caminhos.is_empty() {
            return el;
        }
        let d = ArrastoFaixas {
            caminhos: Rc::new(caminhos),
            rotulo,
            fundo: hsla(v.acento),
            texto: V::h(v.sobre_ui),
            ativo: self.arrasto_faixas.clone(),
        };
        // registro-direto: só desenha o que vai no ponteiro; o soltar é que age, e registra
        el.on_drag(d, |d, _, _, cx| {
            d.ativo.set(true);
            cx.new(|_| d.clone())
        })
    }

    /// O painel de soltar, à direita, enquanto há faixas na mão.
    pub(crate) fn painel_soltar(&mut self, ds: &mut Desenho) -> Option<AnyElement> {
        let v = ds.v;
        if !ds.cx.has_active_drag() {
            self.arrasto_faixas.set(false);
        }
        let ativo = self.arrasto_faixas.get();
        self.alvo("solta_pl", "snappy", if ativo { 1.0 } else { 0.0 });
        let k = self.v("solta_pl", 0.0).clamp(0.0, 1.0);
        if k < 0.01 {
            return None;
        }
        if ativo {
            // a mola anda mesmo sem o mouse mexer
            self.agendar_tique(std::time::Duration::from_millis(16), ds.cx);
        }
        let playlists: Vec<(i64, String, usize)> = self
            .listas
            .playlists
            .iter()
            .filter(|p| p.regras.trim().is_empty())
            .map(|p| (p.id, p.nome.clone(), p.faixas))
            .collect();
        let realce = hsla(com_alfa(v.acento, 0.18));
        let borda = v.ac();
        let mut lista = div()
            .id("solta_lista")
            .flex()
            .flex_col()
            .gap(px(4.0))
            .max_h(px(420.0))
            .overflow_y_scroll();
        for (i, (id, nome, n)) in playlists.into_iter().enumerate() {
            lista = lista.child(
                tipo(div(), t().tipo.callout)
                    .id(("solta", i))
                    .h(px(44.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(t().raio.medium))
                    .border_1()
                    .border_color(hsla(com_alfa(v.p.outline, 0.0)))
                    .drag_over::<ArrastoFaixas>(move |s, _, _, _| s.bg(realce).border_color(borda))
                    .child(ico("list-music", 16.0, v.ac()))
                    .child(div().flex_1().min_w_0().truncate().child(nome))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .font_features(tnum())
                            .text_color(v.tenue())
                            .child(n.to_string()),
                    )
                    .on_drop(ds.cx.ouvir(move |me, d: &ArrastoFaixas, w, cx| {
                        me.arrasto_faixas.set(false);
                        me.executar(
                            &crate::telas::playlists::desenho::l(AcaoLista::AdicionarA {
                                id,
                                caminhos: d.caminhos.to_vec(),
                            }),
                            w,
                            cx,
                        );
                        cx.notify();
                    })),
            );
        }
        let nova = tipo(div(), t().tipo.callout)
            .id("solta_nova")
            .h(px(44.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .rounded(px(t().raio.medium))
            .border_1()
            .border_dashed()
            .border_color(hsla(com_alfa(v.p.outline, 0.9)))
            .text_color(v.fraco())
            .drag_over::<ArrastoFaixas>(move |s, _, _, _| s.bg(realce).border_color(borda))
            .child(ico("list-plus", 16.0, v.fraco()))
            .child(tr!("Nova playlist"))
            .on_drop(ds.cx.ouvir(|me, d: &ArrastoFaixas, w, cx| {
                me.arrasto_faixas.set(false);
                me.executar(
                    &crate::telas::playlists::desenho::l(AcaoLista::NovaPlaylist {
                        pasta: None,
                        caminhos: d.caminhos.to_vec(),
                    }),
                    w,
                    cx,
                );
                cx.notify();
            }));
        Some(
            div()
                .absolute()
                .top(gpui_kit::component::TITLE_BAR_HEIGHT + px(12.0))
                .right(px(16.0 - 28.0 * (1.0 - k)))
                .w(px(292.0))
                .opacity(k)
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .rounded(px(t().raio.large))
                .bg(hsla(v.p.surface_overlay))
                .border_1()
                .border_color(hsla(com_alfa(v.p.outline, 0.8)))
                .shadow(sombra(4, self.escuro()))
                .child(
                    div()
                        .px(px(4.0))
                        .flex()
                        .flex_col()
                        .child(
                            tipo(div(), t().tipo.headline)
                                .font_weight(peso(650.0))
                                .child(tr!("Soltar numa playlist")),
                        )
                        .child(
                            tipo(div(), t().tipo.caption)
                                .text_color(v.tenue())
                                .child(tr!("Faixas repetidas não entram duas vezes")),
                        ),
                )
                .child(lista)
                .child(nova)
                .into_any_element(),
        )
    }
}
