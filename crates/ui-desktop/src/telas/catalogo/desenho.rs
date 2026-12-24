//! A aba Catálogo da busca, o cartão de um link e o que a pessoa guardou.

use engine::salvos::{Album, Artista};

use crate::render::playlists::Estilo;
use crate::render::*;
use crate::telas::catalogo::{AcaoCatalogo, acao as a};
use crate::telas::plugins::desenho::etiqueta;

pub(crate) fn quadrado(icone: &'static str, redondo: bool, v: &V) -> Div {
    let d = div()
        .size(px(44.0))
        .flex_none()
        .bg(v.ac_a(0.14))
        .flex()
        .items_center()
        .justify_center()
        .child(ico(icone, 20.0, v.ac()));
    if redondo {
        d.rounded_full()
    } else {
        d.rounded(px(t().raio.small))
    }
}

fn tipo_do_disco(t: &str) -> &str {
    match t {
        "Album" => tr!("Álbum"),
        "Other" => tr!("Outro"),
        outro => outro,
    }
}

/// De que lista é a linha: cada uma tem os seus identificadores.
#[derive(Clone, Copy, PartialEq)]
enum Lista {
    Achados,
    Novidades,
    Guardados,
}

impl Lista {
    /// Linha, guardar, pedir, dispensar.
    fn ids(self) -> [&'static str; 4] {
        match self {
            Lista::Achados => ["cat_al", "cat_al_g", "cat_al_p", "cat_al_x"],
            Lista::Novidades => ["cat_novo", "cat_novo_g", "cat_novo_p", "cat_novo_x"],
            Lista::Guardados => ["cat_dep", "cat_dep_g", "cat_dep_p", "cat_dep_x"],
        }
    }
}

impl Casca {
    /// Uma linha de catálogo, que acende sob o cursor.
    pub(crate) fn linha_de_fora(&mut self, id: (&'static str, usize), v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let hk = format!("h_{}{}", id.0, id.1);
        let h = self.v(&hk, 0.0);
        div()
            .id(id)
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.06 * h)))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .items_center()
            .gap(px(12.0))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
    }

    pub(crate) fn textos_catalogo(titulo: &str, sub: &str, v: &V) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .child(
                tipo(div(), t().tipo.body)
                    .font_weight(peso(600.0))
                    .truncate()
                    .child(titulo.to_owned()),
            )
            .child(
                tipo(div(), t().tipo.callout)
                    .text_color(v.fraco())
                    .truncate()
                    .child(sub.to_owned()),
            )
    }

    fn linha_disco(
        &mut self,
        onde: Lista,
        i: usize,
        (al, tem): (&Album, bool),
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let [id, id_guardar, id_pedir, id_dispensar] = onde.ids();
        let salvo = self.salvos().tem_album(&al.grupo);
        let mut sub = vec![al.artista.clone()];
        sub.extend(al.ano().map(|a| a.to_string()));
        if !al.tipo.is_empty() {
            sub.push(tipo_do_disco(&al.tipo).to_owned());
        }
        let guardar = self.mini_botao(
            (id_guardar, i),
            if salvo { "bookmark-check" } else { "bookmark" },
            if salvo {
                tr!("Tirar dos guardados")
            } else {
                tr!("Guardar para depois")
            },
            salvo,
            v,
            cx,
            a(AcaoCatalogo::Guardar(al.clone())),
        );
        let pedir = if tem {
            etiqueta(tr!("Já na coleção"), t().tom_ok).into_any_element()
        } else if self.catalogo_ui.pedidos.contains(&al.consulta()) {
            etiqueta(tr!("Pedido"), v.acento).into_any_element()
        } else {
            self.mini_botao(
                (id_pedir, i),
                "download",
                tr!("Pedir"),
                true,
                v,
                cx,
                a(AcaoCatalogo::Pedir(al.clone())),
            )
            .into_any_element()
        };
        let dispensar = (onde == Lista::Novidades).then(|| {
            self.mini_botao(
                (id_dispensar, i),
                "x",
                tr!("Dispensar"),
                false,
                v,
                cx,
                a(AcaoCatalogo::Dispensar(al.grupo.clone())),
            )
        });
        self.linha_de_fora((id, i), v, cx)
            .child(quadrado("disc-3", false, v))
            .child(Self::textos_catalogo(&al.titulo, &sub.join(" · "), v))
            .child(pedir)
            .child(guardar)
            .children(dispensar)
    }

    fn linha_artista_catalogo(
        &mut self,
        salvo: bool,
        i: usize,
        ar: &Artista,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let segue = self.salvos().tem_artista(&ar.mbid);
        let (id, id_discos, id_seguir) = if salvo {
            ("cat_seg", "cat_seg_d", "cat_seg_s")
        } else {
            ("cat_ar", "cat_ar_d", "cat_ar_s")
        };
        let discos = self.mini_botao(
            (id_discos, i),
            "disc-album",
            tr!("Álbuns que faltam"),
            false,
            v,
            cx,
            Acao::AlbunsQueFaltam(ar.nome.clone()),
        );
        let seguir = self.mini_botao(
            (id_seguir, i),
            if segue { "bell-ring" } else { "bell" },
            if segue {
                tr!("Parar de acompanhar")
            } else {
                tr!("Acompanhar: avisa quando sair disco novo")
            },
            segue,
            v,
            cx,
            a(AcaoCatalogo::Acompanhar(ar.clone())),
        );
        let sub = if ar.sobre.is_empty() {
            tr!("Artista")
        } else {
            ar.sobre.as_str()
        };
        self.linha_de_fora((id, i), v, cx)
            .child(quadrado("user-round", true, v))
            .child(Self::textos_catalogo(&ar.nome, sub, v))
            .child(discos)
            .child(seguir)
    }

    fn secao_catalogo(titulo: &str, linhas: Vec<Stateful<Div>>, util: f32, v: &V) -> Div {
        let cols = if util >= 900.0 { 2.0 } else { 1.0 };
        let w = (util - 12.0 * (cols - 1.0)) / cols;
        let grade = div()
            .flex()
            .flex_wrap()
            .gap(px(12.0))
            .children(linhas.into_iter().map(|l| l.w(px(w))));
        Self::prateleira(titulo, None, grade, v)
    }

    /// A aba Catálogo.
    pub(crate) fn aba_catalogo(&mut self, q: &str, p: f32, util: f32, v: &V, cx: &mut Context<Self>) -> Div {
        self.catalogo_procurar(q, cx);
        let achados = match self.catalogo_ui.achados.clone() {
            None => {
                return Self::vazio_slsk(
                    "loader-circle",
                    tr!("Procurando no catálogo"),
                    tr!("No MusicBrainz, a enciclopédia aberta da música."),
                    true,
                    None,
                    v,
                );
            }
            Some(Err(e)) => {
                let b = self.botao(
                    "cat_de_novo",
                    Some("rotate-ccw"),
                    tr!("Tentar de novo"),
                    true,
                    v,
                    cx,
                    a(AcaoCatalogo::TentarDeNovo),
                );
                return Self::vazio_slsk(
                    "circle-alert",
                    tr!("O catálogo não respondeu"),
                    &e,
                    false,
                    Some(b.into_any_element()),
                    v,
                );
            }
            Some(Ok(x)) => x,
        };
        if achados.artistas.is_empty() && achados.albuns.is_empty() {
            return Self::vazio_slsk(
                "search-x",
                tr!("Nada com esse nome no catálogo"),
                tr!("Confira a escrita, ou procure direto no Soulseek."),
                false,
                None,
                v,
            );
        }
        let mut corpo = div().flex().flex_col().gap(px(26.0));
        if !achados.artistas.is_empty() {
            let l = achados.artistas.iter().enumerate();
            let l = l
                .map(|(i, x)| self.linha_artista_catalogo(false, i, x, v, cx))
                .collect();
            corpo = corpo.child(Self::entrar(Self::secao_catalogo(tr!("Artistas"), l, util, v), 1, p));
        }
        if !achados.albuns.is_empty() {
            let l = achados.albuns.iter().enumerate();
            let l = l
                .map(|(i, (x, tem))| self.linha_disco(Lista::Achados, i, (x, *tem), v, cx))
                .collect();
            corpo = corpo.child(Self::entrar(Self::secao_catalogo(tr!("Álbuns"), l, util, v), 2, p));
        }
        corpo
    }

    /// O que a pessoa guardou, na busca vazia. `None`: nada ainda.
    pub(crate) fn guardados(&mut self, p: f32, util: f32, v: &V, cx: &mut Context<Self>) -> Option<Div> {
        let s = self.salvos();
        if s.artistas.is_empty() && s.albuns.is_empty() && s.novidades.is_empty() {
            return None;
        }
        let mut corpo = div().flex().flex_col().gap(px(30.0));
        for (onde, titulo, lista) in [
            (Lista::Novidades, tr!("Saiu de quem você acompanha"), &s.novidades),
            (Lista::Guardados, tr!("Guardados para depois"), &s.albuns),
        ] {
            if lista.is_empty() {
                continue;
            }
            let l = lista.iter().enumerate();
            let l = l.map(|(i, x)| self.linha_disco(onde, i, (x, false), v, cx)).collect();
            corpo = corpo.child(Self::entrar(Self::secao_catalogo(titulo, l, util, v), 1, p));
        }
        if !s.artistas.is_empty() {
            let l = s.artistas.iter().enumerate();
            let l = l.map(|(i, x)| self.linha_artista_catalogo(true, i, x, v, cx)).collect();
            corpo = corpo.child(Self::entrar(
                Self::secao_catalogo(tr!("Você acompanha"), l, util, v),
                2,
                p,
            ));
        }
        Some(corpo)
    }

    /// Colaram um link na busca.
    pub(crate) fn buscar_link(&mut self, link: &str, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let faixa = core_meta::links::e_de_faixa(link);
        let botao = self.botao_dialogo(
            "bus_link",
            tr!("Trazer"),
            Estilo::Primario,
            v,
            cx,
            a(AcaoCatalogo::Link(link.to_owned())),
        );
        let playlist = core_meta::links::e_playlist_legivel(link);
        let titulo = if faixa {
            tr!("Trazer a música deste link")
        } else if playlist {
            tr!("Trazer as músicas desta playlist")
        } else {
            tr!("Trazer o álbum deste link")
        };
        let sub = if playlist {
            tr!(
                "Cada música vira um pedido na Esteira. Pelo link vêm até 50 do Spotify ou 100 do YouTube; com mais, \
                 o app oferece trazer a playlist inteira."
            )
        } else if self.motor.traz_por_plugin() {
            tr!(
                "Vem do próprio site, se ele oferecer o arquivo. Senão, o app tenta os seus plugins e depois o Soulseek."
            )
        } else {
            tr!("Vem do próprio site, se ele oferecer o arquivo. Senão, o app procura no Soulseek.")
        };
        let cartao = div()
            .p(px(22.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(quadrado("link", true, v).size(px(52.0)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(tipo(div(), t().tipo.title2).child(titulo))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .truncate()
                            .child(link.to_owned()),
                    )
                    .child(
                        tipo(div(), t().tipo.callout)
                            .pt(px(6.0))
                            .text_color(v.fraco())
                            .child(sub),
                    ),
            )
            .child(botao);
        div().child(Self::entrar(cartao, 1, p))
    }
}
