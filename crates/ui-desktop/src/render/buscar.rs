//! A aba Buscar (R7.2; completa na R7.6): o campo mora na própria aba, lá em cima. Vazia, a página
//! explora a coleção por gêneros; com texto, mostra faixas, álbuns e artistas que casam.

use super::colecao::VAO;
use super::colecao::{cor_do_nome, cor_do_nome_girada};
use super::*;
use core_library::colecao::{ColunaFaixa, OrdemAlbum};

impl Casca {
    pub(super) fn tela_buscar(&mut self, p: f32, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let util = (largura - 72.0 - 16.0).max(320.0);
        let q = self.busca.read(cx).value().trim().to_string();
        let Some(c) = self.colecao.clone() else {
            return div();
        };
        let cols = ((util + VAO) / (self.cartao_min() + VAO)).floor().max(3.0) as usize;
        let w = (util - VAO * (cols as f32 - 1.0)) / cols as f32;
        let mut corpo = div().flex().flex_col().gap(px(30.0)).pb(px(40.0));
        if q.is_empty() {
            corpo = corpo.child(Self::entrar(
                Self::cabecalho("Buscar", "Digite lá em cima, na aba, ou explore a sua coleção por gênero.", v),
                0,
                p,
            ));
            let mut gs: Vec<usize> = (0..c.generos.len()).collect();
            gs.sort_by_key(|&i| std::cmp::Reverse(c.generos[i].faixas.len()));
            let gcols = ((util + 16.0) / (200.0 + 16.0)).floor().max(2.0) as usize;
            let gw = (util - 16.0 * (gcols as f32 - 1.0)) / gcols as f32;
            let mut grade = div().flex().flex_wrap().gap(px(16.0));
            for (k, &gi) in gs.iter().filter(|&&i| !c.generos[i].nome.trim().is_empty()).take(gcols * 4).enumerate() {
                let nome = c.generos[gi].nome.clone();
                let h = self.v(&format!("h_bus_g{k}"), 0.0);
                grade = grade.child(cartao_genero(&nome, gw, h).id(("bus_g", k))
                        .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                            me.alvo(&format!("h_bus_g{k}"), "snappy", if *e { 1.0 } else { 0.0 });
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |me, _, w, cx| {
                            me.executar(
                                &Acao::AbrirLugar(crate::abas::Lugar {
                                    tela: Tela::Generos,
                                    detalhe: Some(crate::app::Detalhe::Genero(gi)),
                                    playlist: None,
                                }),
                                w,
                                cx,
                            );
                            cx.notify();
                        })),
                );
            }
            corpo = corpo.child(Self::entrar(Self::prateleira("Seus gêneros", None, grade, v), 1, p));
        } else {
            let faixas = c.faixas_em(ColunaFaixa::Tocadas, true, &q);
            let albuns = c.albuns_em(OrdemAlbum::MaisTocados, &q);
            let artistas: Vec<String> = c
                .artistas_em(self.tipo_artista, &q)
                .into_iter()
                .map(|i| c.artistas(self.tipo_artista)[i].nome.clone())
                .collect();
            corpo = corpo.child(Self::entrar(
                Self::cabecalho(
                    &format!("Resultados para “{q}”"),
                    &format!(
                        "{} · {} · {}",
                        super::colecao::plural(faixas.len(), "faixa", "faixas"),
                        super::colecao::plural(albuns.len(), "álbum", "álbuns"),
                        super::colecao::plural(artistas.len(), "artista", "artistas")
                    ),
                    v,
                ),
                0,
                p,
            ));
            if !faixas.is_empty() {
                let el = self.faixas_recentes(&faixas, util, v, cx);
                corpo = corpo.child(Self::entrar(Self::prateleira("Faixas", None, el, v), 1, p));
            }
            if !albuns.is_empty() {
                let l: Vec<usize> = albuns.into_iter().take(cols).collect();
                let el = self.linha_albuns(&l, w, v, cx);
                corpo = corpo.child(Self::entrar(Self::prateleira("Álbuns", None, el, v), 2, p));
            }
            if !artistas.is_empty() {
                let el = self.linha_artistas(&artistas, cols, w, v, cx);
                corpo = corpo.child(Self::entrar(Self::prateleira("Artistas", None, el, v), 3, p));
            }
        }
        div().size_full().image_cache(self.capas_lru.clone()).child(
            div()
                .id("buscar_rolagem")
                .size_full()
                .overflow_y_scroll()
                .child(corpo),
        )
    }

    /// A aba Descobrir (R7.2; o feed de prévias chega na R7.5).
    pub(super) fn tela_descobrir(&mut self, p: f32, v: &V, largura: f32, altura: f32, cx: &mut Context<Self>) -> Div {
        let _ = (largura, altura, cx);
        div().child(Self::entrar(
            Self::cabecalho("Descobrir", "Prévias do que você nunca ou pouco ouviu na sua coleção.", v),
            0,
            p,
        ))
    }
}

/// O cartão de gênero (dicionário: o formato diz o tipo): o gradiente do gênero, o nome no alto e a
/// etiqueta inclinada no canto de baixo, que é o sinal de "gênero" em todo o app.
pub(super) fn cartao_genero(nome: &str, largura: f32, h: f32) -> Div {
    let fundo = cor_do_nome_girada(nome, 0.52, 0.12, 40.0);
    let topo = cor_do_nome(nome, 0.64, 0.13);
    let texto = cor::sobre(fundo);
    div()
        .w(px(largura))
        .h(px(104.0))
        .relative()
        .overflow_hidden()
        .rounded(px(t().raio.card))
        .bg(gpui_kit::linear_gradient(
            135.0,
            gpui_kit::linear_color_stop(hsla(cor::misturar(topo, texto, 0.06 * h)), 0.0),
            gpui_kit::linear_color_stop(hsla(fundo), 1.0),
        ))
        .cursor_pointer()
        .child(
            tipo(div(), t().tipo.title2)
                .absolute()
                .top(px(14.0))
                .left(px(16.0))
                .right(px(64.0))
                .line_clamp(2)
                .text_color(hsla(texto))
                .child(nome.to_owned()),
        )
        .child(
            div()
                .absolute()
                .bottom(px(10.0 + 4.0 * h))
                .right(px(12.0))
                .size(px(40.0))
                .rounded_full()
                .bg(hsla(com_alfa(texto, 0.16)))
                .flex()
                .items_center()
                .justify_center()
                .child(ico("tag", 20.0, hsla(texto))),
        )
}
