//! O desenho da paleta de comandos.

use crate::registro_ui::Ouvir as _;
use crate::render::*;

impl Casca {
    pub(crate) fn paleta_vista(&mut self, ds: &mut Desenho) -> Option<AnyElement> {
        let v = ds.v;
        let pv = self.v("paleta", 0.0);
        if pv <= 0.001 && !self.paleta.aberta {
            return None;
        }
        let pvc = pv.clamp(0.0, 1.0);
        const LINHA: f32 = 44.0;
        const CAB: f32 = 26.0;
        let mut ys = Vec::new();
        let mut y = 4.0;
        let mut secao = "";
        let mut lista = div().relative().w_full();
        let mut linhas: Vec<AnyElement> = Vec::new();
        for (i, it) in self.paleta.itens.iter().enumerate() {
            if it.secao != secao {
                secao = it.secao;
                linhas.push(
                    tipo(div(), t().tipo.micro)
                        .absolute()
                        .top(px(y + 8.0))
                        .left(px(16.0))
                        .text_color(v.tenue())
                        .child(it.secao)
                        .into_any_element(),
                );
                y += CAB;
            }
            ys.push(y);
            let sel = i == self.paleta.sel;
            linhas.push(
                div()
                    .id(("pal", i))
                    .absolute()
                    .top(px(y))
                    .left(px(8.0))
                    .right(px(8.0))
                    .h(px(LINHA))
                    .px(px(10.0))
                    .rounded(px(t().raio.medium))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .cursor_pointer()
                    .child(
                        div()
                            .size(px(28.0))
                            .flex_none()
                            .rounded(px(t().raio.small))
                            .bg(if sel { v.ac_a(0.18) } else { hsla(v.p.surface_raised) })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ico(it.icone, 15.0, if sel { v.ac() } else { v.fraco() })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_baseline()
                            .gap(px(10.0))
                            .child(
                                tipo(div(), t().tipo.body)
                                    .flex_none()
                                    .max_w(relative(0.7))
                                    .truncate()
                                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                                    .child(it.titulo.clone()),
                            )
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .min_w_0()
                                    .truncate()
                                    .text_color(v.tenue())
                                    .child(it.detalhe.clone()),
                            ),
                    )
                    .children(it.atalho.map(|a| Self::kbd(a, v)))
                    .on_mouse_move(ds.cx.ouvir(move |me, _: &MouseMoveEvent, _, cx| {
                        if me.paleta.sel != i {
                            me.paleta.sel = i;
                            me.alvo("paleta_sel", "snappy", i as f32);
                            cx.notify();
                        }
                    }))
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        me.paleta.sel = i;
                        me.confirmar_paleta(w, cx);
                    }))
                    .into_any_element(),
            );
            y += LINHA;
        }
        let altura_lista = (y + 4.0).min(420.0).max(if ys.is_empty() { 96.0 } else { 0.0 });
        if !ys.is_empty() {
            let s = self
                .v("paleta_sel", self.paleta.sel as f32)
                .clamp(0.0, (ys.len() - 1) as f32);
            let (a, b) = (s.floor() as usize, s.ceil() as usize);
            let ysel = ys[a] + (ys[b] - ys[a]) * (s - a as f32);
            // a rolagem acompanha a seleção
            let rolar = (ysel + LINHA + 8.0 - altura_lista).max(0.0);
            lista = lista.child(
                div()
                    .absolute()
                    .top(px(ysel - rolar))
                    .left(px(8.0))
                    .right(px(8.0))
                    .h(px(LINHA))
                    .rounded(px(t().raio.medium))
                    .bg(v.ac_a(0.10)),
            );
            lista = lista.child(div().absolute().top(px(-rolar)).size_full().children(linhas));
        } else {
            let q = self.paleta.campo.read(ds.cx).value().to_string();
            lista = lista.child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .child(tipo(div(), t().tipo.body).child(trf!("Nada encontrado para “{q}”", q = q)))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .child(tr!("Tente parte do título, do artista ou do álbum.")),
                    ),
            );
        }
        let painel = div()
            .key_context("Paleta")
            .on_action(ds.cx.ouvir(|me, _: &PaletaAcima, _, cx| {
                me.mover_sel(-1);
                cx.notify();
            }))
            .on_action(ds.cx.ouvir(|me, _: &PaletaAbaixo, _, cx| {
                me.mover_sel(1);
                cx.notify();
            }))
            .on_action(ds.cx.ouvir(|me, _: &PaletaFechar, w, cx| {
                me.fechar_paleta_com(w, cx);
                cx.notify();
            }))
            .w(px(640.0))
            .mt(px(12.0 * (1.0 - pvc)))
            .opacity(pvc)
            .rounded(px(t().raio.large))
            .bg(hsla(v.p.surface_overlay))
            .border_1()
            .border_color(v.borda())
            .shadow(sombra(4, self.escuro()))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(56.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .border_b_1()
                    .border_color(v.borda())
                    .child(ico("search", 18.0, v.fraco()))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(t().tipo.headline.tamanho))
                            .child(Entrada::nova(&self.paleta.campo, v)),
                    )
                    .child(Self::kbd(tr!("Esc"), v)),
            )
            .child(lista.h(px(altura_lista)).overflow_hidden())
            .child(
                tipo(div(), t().tipo.caption)
                    .h(px(36.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .border_t_1()
                    .border_color(v.borda())
                    .text_color(v.tenue())
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .items_center()
                            .child(Self::kbd("↑↓", v))
                            .child(tr!("navegar")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .items_center()
                            .child(Self::kbd(tr!("Enter"), v))
                            .child(tr!("abrir")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .items_center()
                            .child(Self::kbd(tr!("Esc"), v))
                            .child(tr!("fechar")),
                    ),
            );
        Some(
            div()
                .absolute()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .pt(relative(0.12))
                .child(
                    div()
                        .id("veu")
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .bg(hsla(com_alfa(v.p.scrim, pvc)))
                        // só do mouse: pelo teclado quem fecha é o Esc
                        .on_mouse_up(
                            MouseButton::Left,
                            ds.cx.ouvir(|me, _, w, cx| {
                                me.fechar_paleta_com(w, cx);
                                cx.notify();
                            }),
                        ),
                )
                .child(painel)
                .into_any_element(),
        )
    }
}
