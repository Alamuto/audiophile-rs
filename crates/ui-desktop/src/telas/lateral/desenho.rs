//! A lateral só com a Biblioteca (R7.2, o dicionário de design): lista com seções que recolhem
//! (Fixados, Playlists, Álbuns, Artistas, Gêneros), a linha "Amei" no topo e o botão de abrir a
//! Biblioteca em tela cheia. As telas que moravam aqui foram para as abas e para a barra de cima.

use crate::registro_ui::Ouvir as _;
use std::rc::Rc;
use std::sync::Arc;

use core_library::colecao::TipoArtista;
use gpui_kit::{ClickEvent, uniform_list};

use crate::abas::Lugar;
use crate::app::{AcaoAba, Detalhe};
use crate::dialogos::ItemSuspenso;
use crate::render::*;
use crate::telas::colecao::desenho::{cor_do_nome, cor_do_nome_girada};
use crate::telas::playlists::{AcaoLista, NoArvore};

/// R7.9: o que se arrasta na Biblioteca (e a prévia que segue o mouse).
#[derive(Clone)]
pub struct ArrastoBib {
    /// a playlist, se for uma (para soltar numa pasta)
    pub playlist: Option<i64>,
    /// a chave de fixar ("pl:3", "al:…", "ar:…", "ge:…")
    pub fixar: Option<String>,
    pub titulo: String,
    pub fundo: Hsla,
    pub texto: Hsla,
}

impl Render for ArrastoBib {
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
            .child(ico(
                if self.playlist.is_some() { "list-music" } else { "pin" },
                14.0,
                self.texto,
            ))
            .child(self.titulo.clone())
    }
}

/// Todas as linhas têm a mesma altura (a lista é virtual: `uniform_list`).
const LINHA: f32 = 48.0;

/// As seções, na ordem: chave (a mesma das configurações), título, ícone.
pub const SECOES: [(&str, &str, &str); 5] = [
    ("fixados", tr_chave!("Fixados"), "pin"),
    ("playlists", tr_chave!("Playlists"), "library"),
    ("albuns", tr_chave!("Álbuns"), "disc-3"),
    ("artistas", tr_chave!("Artistas"), "mic-vocal"),
    ("generos", tr_chave!("Gêneros"), "tags"),
];

#[derive(Debug, Clone, PartialEq)]
enum Linha {
    Amei,
    /// a seção e quantos itens tem (`None`: ainda não se sabe)
    Secao(usize, Option<usize>),
    Pasta(i64, usize),
    Playlist(i64, usize, bool),
    Album(usize, bool),
    Artista(usize, bool),
    Genero(usize, bool),
    Vazio(&'static str),
    /// R7.9: os Fixados vazios viram um lugar para soltar
    SoltarFixados,
    /// o lugar de um item enquanto a coleção é montada
    Vindo,
}

/// O que a lateral mostra da coleção, já em ordem. Feito uma vez por coleção (fora da linha da interface): ordenar
/// a cada quadro custava 20 ms com 500 mil faixas.
pub struct OrdensLateral {
    tipo: TipoArtista,
    albuns: Vec<usize>,
    artistas: Vec<usize>,
    generos: Vec<usize>,
}

impl OrdensLateral {
    pub fn novas(c: &core_library::colecao::Colecao, tipo: TipoArtista) -> Self {
        let mut albuns: Vec<usize> = (0..c.albuns.len()).collect();
        c.ordenar_albuns(&mut albuns, core_library::colecao::OrdemAlbum::TocadosAgora);
        let lista = c.artistas(tipo);
        let mut artistas: Vec<usize> = (0..lista.len()).collect();
        artistas.sort_by_cached_key(|&i| crate::app::dobrar(&lista[i].nome));
        let mut generos: Vec<usize> = (0..c.generos.len()).collect();
        generos.sort_by_key(|&i| std::cmp::Reverse(c.generos[i].faixas.len()));
        Self {
            tipo,
            albuns,
            artistas,
            generos,
        }
    }
}

/// Um trecho da lista: linhas prontas, ou uma seção inteira que se lê da ordem guardada.
enum Parte {
    Prontas(Vec<Linha>),
    DaOrdem(usize, Arc<OrdensLateral>),
}

impl Parte {
    fn len(&self) -> usize {
        match self {
            Parte::Prontas(v) => v.len(),
            Parte::DaOrdem(si, o) => match SECOES[*si].0 {
                "albuns" => o.albuns.len(),
                "artistas" => o.artistas.len(),
                _ => o.generos.len(),
            },
        }
    }

    fn linha(&self, i: usize) -> Option<Linha> {
        match self {
            Parte::Prontas(v) => v.get(i).cloned(),
            Parte::DaOrdem(si, o) => match SECOES[*si].0 {
                "albuns" => o.albuns.get(i).map(|&x| Linha::Album(x, false)),
                "artistas" => o.artistas.get(i).map(|&x| Linha::Artista(x, false)),
                _ => o.generos.get(i).map(|&x| Linha::Genero(x, false)),
            },
        }
    }
}

/// As linhas da lateral; a lista é virtual, e só as que aparecem são lidas.
#[derive(Default)]
struct Linhas {
    partes: Vec<Parte>,
    n: usize,
}

impl Linhas {
    fn por(&mut self, l: Linha) {
        self.n += 1;
        if let Some(Parte::Prontas(v)) = self.partes.last_mut() {
            v.push(l);
        } else {
            self.partes.push(Parte::Prontas(vec![l]));
        }
    }

    fn junta(&mut self, p: Parte) {
        self.n += p.len();
        self.partes.push(p);
    }

    fn linha(&self, mut i: usize) -> Option<Linha> {
        for p in &self.partes {
            if i < p.len() {
                return p.linha(i);
            }
            i -= p.len();
        }
        None
    }
}

impl Linha {
    fn chave_fixar(&self, me: &Casca) -> Option<String> {
        if let Linha::Playlist(id, ..) = self {
            return Some(format!("pl:{id}"));
        }
        let c = me.colecao.as_ref()?;
        Some(match self {
            Linha::Album(i, _) => format!("al:{}", c.albuns.get(*i)?.chave),
            Linha::Artista(i, _) => format!("ar:{}", c.artistas(me.colecao_ui.tipo_artista).get(*i)?.nome),
            Linha::Genero(i, _) => format!("ge:{}", c.generos.get(*i)?.nome),
            _ => return None,
        })
    }

    /// Para onde a linha leva (o mesmo lugar do Ctrl+clique e do "Abrir em nova aba").
    fn lugar(&self, me: &Casca) -> Option<Lugar> {
        Some(match self {
            Linha::Playlist(id, ..) => Lugar {
                tela: Tela::Playlists,
                detalhe: None,
                playlist: Some(*id),
            },
            Linha::Album(i, _) => Lugar {
                tela: Tela::Albuns,
                detalhe: Some(Detalhe::Album(*i)),
                playlist: None,
            },
            Linha::Artista(i, _) => Lugar {
                tela: Tela::Artistas,
                detalhe: Some(Detalhe::Artista(me.colecao_ui.tipo_artista, *i)),
                playlist: None,
            },
            Linha::Genero(i, _) => Lugar {
                tela: Tela::Generos,
                detalhe: Some(Detalhe::Genero(*i)),
                playlist: None,
            },
            _ => return None,
        })
    }
}

impl Casca {
    /// As ordens da lateral: de `carregar_colecao`, ou refeitas aqui se o tipo de artista mudou.
    fn ordens_lateral(&mut self, c: &core_library::colecao::Colecao) -> Arc<OrdensLateral> {
        if let Some(o) = &self.lateral.ordens
            && o.tipo == self.colecao_ui.tipo_artista
        {
            return o.clone();
        }
        let o = Arc::new(OrdensLateral::novas(c, self.colecao_ui.tipo_artista));
        self.lateral.ordens = Some(o.clone());
        o
    }

    /// Os fixados que existem, na ordem da pessoa. Achar cada um percorre a coleção: só quando a lista muda.
    fn linhas_fixadas(&mut self, c: Option<&core_library::colecao::Colecao>, fixados: &[String]) -> Vec<Linha> {
        let vale = c.is_none()
            || self
                .lateral
                .fixados
                .as_ref()
                .is_some_and(|(t, f, _)| *t == self.colecao_ui.tipo_artista && f == fixados);
        if !vale && let Some(c) = c {
            let artistas = c.artistas(self.colecao_ui.tipo_artista);
            let onde = fixados
                .iter()
                .map(|f| {
                    let (tp, resto) = f.split_once(':')?;
                    match tp {
                        "al" => c.albuns.iter().position(|a| a.chave == resto),
                        "ar" => artistas.iter().position(|a| a.nome == resto),
                        "ge" => c.generos.iter().position(|g| g.nome == resto),
                        _ => None,
                    }
                })
                .collect();
            self.lateral.fixados = Some((self.colecao_ui.tipo_artista, fixados.to_vec(), onde));
        }
        let onde = c.and(self.lateral.fixados.as_ref()).map(|(_, _, o)| o.as_slice());
        fixados
            .iter()
            .enumerate()
            .filter_map(|(n, f)| {
                let (tp, resto) = f.split_once(':')?;
                if tp == "pl" {
                    let id = resto.parse().ok()?;
                    return self.listas.playlist(id).map(|_| Linha::Playlist(id, 0, true));
                }
                let i = onde?.get(n).copied().flatten()?;
                Some(match tp {
                    "al" => Linha::Album(i, true),
                    "ar" => Linha::Artista(i, true),
                    _ => Linha::Genero(i, true),
                })
            })
            .collect()
    }

    /// As linhas da lateral na ordem de desenho. Roda a cada quadro: o que é proporcional à coleção (as ordens,
    /// achar os fixados) vem guardado.
    fn linhas_biblioteca(&mut self) -> Linhas {
        let cfg = self.motor.config();
        let cfg = &cfg.interface;
        let ocultas = &cfg.telas_ocultas;
        let recolhida = |k: &str| cfg.secoes_recolhidas.iter().any(|x| x == k);
        let mut v = Linhas::default();
        if !ocultas.iter().any(|o| o == "amei") {
            v.por(Linha::Amei);
        }
        let colecao = self.colecao.clone();
        let c = colecao.as_deref();
        // antes da coleção: as playlists já se sabe quais são; o resto diz que está vindo
        if c.is_none() && !self.carregando {
            return v;
        }
        let ordens = c.map(|c| self.ordens_lateral(c));
        for (si, (k, _, _)) in SECOES.iter().enumerate() {
            if ocultas.iter().any(|o| o == k) {
                continue;
            }
            // retorno R9, item 19: na tela Playlists a lista já está no meio; a mesma lista aqui era repetida
            if *k == "playlists" && self.tela == Tela::Playlists && self.detalhe.is_none() {
                continue;
            }
            let parte = match (*k, &ordens) {
                ("fixados", _) => Parte::Prontas(self.linhas_fixadas(c, &cfg.fixados)),
                ("playlists", _) => Parte::Prontas(
                    self.listas
                        .arvore()
                        .into_iter()
                        .map(|(nivel, no)| match no {
                            NoArvore::Pasta(id) => Linha::Pasta(id, nivel),
                            NoArvore::Playlist(id) => Linha::Playlist(id, nivel, false),
                        })
                        .collect(),
                ),
                (_, Some(o)) => Parte::DaOrdem(si, o.clone()),
                (_, None) => {
                    v.por(Linha::Secao(si, None));
                    if !recolhida(k) {
                        v.junta(Parte::Prontas(vec![Linha::Vindo; 3]));
                    }
                    continue;
                }
            };
            let n = parte.len();
            if *k == "fixados" && n == 0 {
                if c.is_none() && !cfg.fixados.is_empty() {
                    v.por(Linha::Secao(si, None));
                    if !recolhida(k) {
                        v.junta(Parte::Prontas(vec![Linha::Vindo; cfg.fixados.len()]));
                    }
                    continue;
                }
                // vazios, os Fixados ficam como um lugar para soltar (R7.9)
                v.por(Linha::Secao(si, Some(0)));
                if !recolhida(k) {
                    v.por(Linha::SoltarFixados);
                }
                continue;
            }
            v.por(Linha::Secao(si, Some(n)));
            if recolhida(k) {
                continue;
            }
            if n == 0 {
                v.por(Linha::Vazio(match *k {
                    "playlists" => tr!("Nenhuma playlist ainda"),
                    _ => tr!("Nada aqui ainda"),
                }));
            }
            v.junta(parte);
        }
        v
    }

    pub(crate) fn lateral_biblioteca(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let linhas = Rc::new(self.linhas_biblioteca());
        let n = linhas.n;
        let vv = *v;
        let l2 = linhas.clone();
        // o título leva ao Início: hover do acento, foco pelo teclado (Tab) com anel, Enter ou Espaço
        let h_tit = self.v("h_lat_titulo", 0.0);
        let p_tit = self.v("p_lat_titulo", 1.0);
        let anel = v.ac();
        let titulo = div()
            .id("lat_titulo")
            .track_focus(&self.lateral.foco_biblioteca)
            .tab_index(0)
            .botao_a11y(tr!("Sua biblioteca: ir para o Início"))
            .flex_1()
            .min_w_0()
            .h(px(32.0))
            .px(px(6.0))
            .rounded(px(t().raio.medium))
            .border_2()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(move |s| s.border_color(anel))
            .bg(v.ac_a(0.08 * h_tit + 0.06 * (1.0 - p_tit) / 0.02))
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .child(ico("library", 18.0, if h_tit > 0.5 { v.texto() } else { v.fraco() }))
            .child(
                tipo(div(), t().tipo.headline)
                    .truncate()
                    .text_color(v.texto())
                    .child(tr!("Sua biblioteca")),
            )
            .tooltip(|w, cx| Tooltip::new(tr!("Ir para o Início")).build(w, cx))
            .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                me.alvo("h_lat_titulo", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                ds.cx.ouvir(|me, _, _, cx| {
                    me.alvo("p_lat_titulo", "snappy", 0.98);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                ds.cx.ouvir(|me, _, _, cx| {
                    me.alvo("p_lat_titulo", "snappy", 1.0);
                    cx.notify();
                }),
            )
            .on_click(ds.cx.ouvir(|me, e: &ClickEvent, w, cx| {
                me.executar(&Acao::Ir(Tela::Inicio), w, cx);
                // com o mouse, o teclado volta para os atalhos do app
                if !e.is_keyboard() {
                    w.focus(&me.foco, cx);
                }
                cx.notify();
            }))
            .on_key_down(ds.cx.ouvir(|me, ev: &KeyDownEvent, w, cx| {
                if matches!(ev.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    me.executar(&Acao::Ir(Tela::Inicio), w, cx);
                    cx.notify();
                }
            }));
        let cabeca = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(2.0))
            .pb(px(8.0))
            .child(titulo)
            .child(self.botao_icone(
                "lat_nova",
                Icone("list-plus", 16.0),
                false,
                tr!("Nova playlist"),
                ds,
                Acao::Lista(AcaoLista::NovaPlaylist {
                    pasta: None,
                    caminhos: Vec::new(),
                }),
            ))
            .child(self.botao_icone(
                "lat_cheia",
                Icone("maximize-2", 16.0),
                self.tela.e_biblioteca(),
                tr!("Abrir a Biblioteca em tela cheia"),
                ds,
                Acao::Ir(Tela::Albuns),
            ));
        let h_rol = self.rolagem("lateral");
        div()
            .w(px(self.lateral_w()))
            .flex_none()
            .h_full()
            .when(crate::layout::atual().barra_em_cima, |d| d.mt(px(8.0)))
            // o vão do lado do conteúdo é a alça de arrasto (render.rs), não margem
            .when(crate::layout::atual().lateral != crate::layout::Lado::Direita, |d| {
                d.ml(px(8.0))
            })
            .when(crate::layout::atual().lateral == crate::layout::Lado::Direita, |d| {
                d.mr(px(8.0))
            })
            .mb(px(8.0))
            .pt(px(12.0))
            .px(px(6.0))
            .rounded(px(t().raio.large))
            .bg(v.sup())
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .flex_col()
            .child(cabeca)
            .child(
                div().relative().flex_1().min_h_0().child(
                    uniform_list(
                        "lateral_bib",
                        n,
                        ds.cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                            r.filter_map(|i| Some((i, l2.linha(i)?)))
                                .map(|(i, l)| me.linha_lateral(i, &l, &mut Desenho { v: &vv, cx }).into_any_element())
                                .collect()
                        }),
                    )
                    .track_scroll(&h_rol)
                    .size_full(),
                ),
            )
    }

    fn linha_lateral(&mut self, i: usize, l: &Linha, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let h = self.v(&format!("h_lat{i}"), 0.0);
        let base = div()
            .id(("lat", i))
            .h(px(LINHA))
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(8.0))
            .rounded(px(t().raio.medium))
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_lat{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }));
        let c = self.colecao.clone();
        let c = c.as_deref();
        let texto = |titulo: String, sub: String, sel: bool| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    tipo(div(), t().tipo.callout)
                        .truncate()
                        .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                        .text_color(if sel { v.ac() } else { v.texto() })
                        .child(titulo),
                )
                .child(
                    tipo(div(), t().tipo.caption)
                        .truncate()
                        // na linha escolhida o fundo é tingido: o texto miúdo sobe um tom
                        .text_color(if sel { v.fraco() } else { v.tenue() })
                        .child(sub),
                )
        };
        let pino = |fixado: bool| {
            div()
                .when(fixado, |d| d.child(ico("pin", 12.0, v.ac())))
                .into_any_element()
        };
        let lugar_agora = self.lugar_atual();
        let marcada = |lugar: Option<Lugar>| lugar.is_some_and(|l| l == lugar_agora);
        match l {
            Linha::Amei => {
                let sel =
                    self.tela == Tela::Playlists && self.listas.sel.is_some() && self.listas.sel == self.id_amei();
                let n = self
                    .id_amei()
                    .map(|id| self.listas.contagens.get(&id).copied().unwrap_or(0));
                base.cursor_pointer()
                    .com_papel(Role::TreeItem, tr!("Amei"))
                    .aria_selected(sel)
                    .bg(v.ac_a(if sel { 0.14 } else { 0.07 * h }))
                    .child(capa_amei(36.0, v))
                    .child(texto(
                        tr!("Amei").into(),
                        match n {
                            Some(n) => trf!(
                                "Playlist · {a0}",
                                a0 = crate::telas::colecao::desenho::plural(n, tr!("faixa"), tr!("faixas"))
                            ),
                            None => tr!("As faixas que você amou").into(),
                        },
                        sel,
                    ))
                    .on_click(ds.cx.ouvir(|me, _, w, cx| {
                        me.executar(&Acao::AbrirAmei, w, cx);
                        cx.notify();
                    }))
            }
            Linha::Secao(si, total) => {
                let (k, titulo, _) = SECOES[*si];
                let titulo = i18n::tr(titulo);
                let aberta = !self.motor.config().interface.secoes_recolhidas.iter().any(|x| x == k);
                let giro = self.v(&format!("sec_{k}"), if aberta { 1.0 } else { 0.0 });
                self.alvo(&format!("sec_{k}"), "snappy", if aberta { 1.0 } else { 0.0 });
                base.cursor_pointer()
                    .com_papel(Role::TreeItem, titulo)
                    .aria_expanded(aberta)
                    .bg(v.ac_a(0.05 * h))
                    .child(div().size(px(16.0)).flex().items_center().justify_center().child(ico(
                        if giro > 0.5 { "chevron-down" } else { "chevron-right" },
                        14.0,
                        v.fraco(),
                    )))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .flex_1()
                            .font_weight(peso(600.0))
                            .text_color(v.fraco())
                            .child(titulo),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .font_features(tnum())
                            .children(total.map(|n| n.to_string())),
                    )
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        me.executar(&Acao::Secao(k), w, cx);
                        cx.notify();
                    }))
                    // soltar em "Fixados" fixa; em "Playlists", leva a playlist para a raiz
                    .when(k == "fixados" || k == "playlists", |d| {
                        let realce = v.ac_a(0.18);
                        d.drag_over::<ArrastoBib>(move |s, _, _, _| s.bg(realce))
                            .on_drop(ds.cx.ouvir(move |me, a: &ArrastoBib, w, cx| {
                                if k == "fixados" {
                                    if let Some(c) = a.fixar.clone() {
                                        me.executar(&Acao::FixarEm { chave: c, antes: None }, w, cx);
                                    }
                                } else if let Some(id) = a.playlist {
                                    me.executar(&Acao::Lista(AcaoLista::MoverPara { id, pasta: None }), w, cx);
                                }
                                cx.notify();
                            }))
                    })
            }
            Linha::SoltarFixados => {
                let realce = v.ac_a(0.18);
                base.pl(px(34.0))
                    .border_1()
                    .border_dashed()
                    .border_color(hsla(com_alfa(v.p.outline, 0.8)))
                    .child(ico("pin", 12.0, v.tenue()))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .min_w_0()
                            .truncate()
                            .text_color(v.tenue())
                            .child(tr!("Arraste para cá para fixar")),
                    )
                    .drag_over::<ArrastoBib>(move |s, _, _, _| s.bg(realce))
                    .on_drop(ds.cx.ouvir(move |me, a: &ArrastoBib, w, cx| {
                        if let Some(c) = a.fixar.clone() {
                            me.executar(&Acao::FixarEm { chave: c, antes: None }, w, cx);
                        }
                        cx.notify();
                    }))
            }
            Linha::Vindo => {
                let cor = hsla(com_alfa(v.p.text, 0.07));
                let barra = |w: f32, h: f32| div().w(px(w)).max_w_full().h(px(h)).rounded(px(4.0)).bg(cor);
                base.child(div().size(px(36.0)).flex_none().rounded(px(t().raio.small)).bg(cor))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(barra(120.0, 11.0))
                            .child(barra(72.0, 9.0)),
                    )
            }
            Linha::Vazio(msg) => base.pl(px(34.0)).child(
                tipo(div(), t().tipo.caption)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(v.tenue())
                    .child(*msg),
            ),
            Linha::Pasta(id, nivel) => {
                let aberta = self.listas.abertas.contains(id);
                let nome = self.listas.pasta(*id).map(|p| p.nome.clone()).unwrap_or_default();
                let id = *id;
                base.pl(px(8.0 + 14.0 * *nivel as f32))
                    .cursor_pointer()
                    .com_papel(Role::TreeItem, trf!("Pasta {nome}", nome = nome))
                    .aria_expanded(aberta)
                    .bg(v.ac_a(0.07 * h))
                    .child(ico(if aberta { "folder-open" } else { "folder" }, 16.0, v.fraco()))
                    .child(tipo(div(), t().tipo.callout).flex_1().truncate().child(nome))
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        me.executar(&Acao::Lista(AcaoLista::AlternarPasta(id)), w, cx);
                        cx.notify();
                    }))
                    .drag_over::<ArrastoBib>({
                        let realce = v.ac_a(0.18);
                        move |s, _, _, _| s.bg(realce)
                    })
                    .on_drop(ds.cx.ouvir(move |me, a: &ArrastoBib, w, cx| {
                        if let Some(pl) = a.playlist {
                            me.executar(
                                &Acao::Lista(AcaoLista::MoverPara {
                                    id: pl,
                                    pasta: Some(id),
                                }),
                                w,
                                cx,
                            );
                        }
                        cx.notify();
                    }))
            }
            Linha::Playlist(id, nivel, fixado) => {
                let Some(p) = self.listas.playlist(*id).cloned() else {
                    return base;
                };
                let sel = marcada(l.lugar(self));
                let capa = self.listas.capas.get(id).and_then(|v| v.first().cloned());
                let n = self.listas.total(&p);
                let inteligente = !p.regras.is_empty();
                let capa_el = self.capa_pilha(
                    capa.as_deref(),
                    36.0,
                    if inteligente { "list-filter" } else { "list-music" },
                    v,
                );
                // a fila que toca veio desta playlist: título no acento, "Tocando" e o ícone (não só a cor)
                let tocando = self.listas.tocando == Some(*id) && self.atual.is_some();
                let tipo_lista = if inteligente {
                    tr!("Lista inteligente")
                } else {
                    tr!("Playlist")
                };
                // a conta de uma lista inteligente só sai com a coleção
                let sub = if inteligente && c.is_none() {
                    "…".into()
                } else {
                    crate::telas::colecao::desenho::plural(n, tr!("faixa"), tr!("faixas"))
                };
                self.linha_navegavel(base, l.clone(), i, sel, h, ds.cx)
                    .pl(px(8.0 + 14.0 * *nivel as f32))
                    .child(capa_el)
                    .child(texto(
                        p.nome.clone(),
                        if tocando {
                            format!("{} · {sub}", tr!("Tocando"))
                        } else {
                            format!("{tipo_lista} · {sub}")
                        },
                        sel || tocando,
                    ))
                    .when(tocando, |d| {
                        let ativo = self.inst.estado == Estado::Tocando;
                        d.child(ico(if ativo { "audio-lines" } else { "pause" }, 14.0, v.ac()))
                    })
                    .child(pino(*fixado))
            }
            Linha::Album(ai, fixado) => {
                let Some(a) = c.and_then(|c| c.albuns.get(*ai)) else {
                    return base;
                };
                let sel = marcada(l.lugar(self));
                let capa = self.capa(a.capa.as_deref(), 36.0, t().raio.small, v);
                self.linha_navegavel(base, l.clone(), i, sel, h, ds.cx)
                    .child(capa)
                    .child(texto(a.titulo.clone(), trf!("Álbum · {a0}", a0 = a.artista), sel))
                    .child(pino(*fixado))
            }
            Linha::Artista(ai, fixado) => {
                let Some(a) = c.and_then(|c| c.artistas(self.colecao_ui.tipo_artista).get(*ai)) else {
                    return base;
                };
                let nome = a.nome.clone();
                let sel = marcada(l.lugar(self));
                let foto = self.avatar_de(&nome, 36.0);
                self.linha_navegavel(base, l.clone(), i, sel, h, ds.cx)
                    .child(foto)
                    .child(texto(nome, tr!("Artista").into(), sel))
                    .child(pino(*fixado))
            }
            Linha::Genero(gi, fixado) => {
                let Some(g) = c.and_then(|c| c.generos.get(*gi)) else {
                    return base;
                };
                let sel = marcada(l.lugar(self));
                let n = g.faixas.len();
                self.linha_navegavel(base, l.clone(), i, sel, h, ds.cx)
                    .child(capa_genero(&g.nome, 36.0, v))
                    .child(texto(
                        g.nome.clone(),
                        trf!(
                            "Gênero · {a0}",
                            a0 = crate::telas::colecao::desenho::plural(n, tr!("faixa"), tr!("faixas"))
                        ),
                        sel,
                    ))
                    .child(pino(*fixado))
            }
        }
    }

    /// Clique leva para lá (com Ctrl, numa aba nova); botão direito: nova aba e fixar.
    fn linha_navegavel(
        &mut self,
        base: Stateful<Div>,
        l: Linha,
        _i: usize,
        sel: bool,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        // R7.9: arrastar a linha (para uma pasta, para os Fixados, ou entre os fixados)
        let chave = l.chave_fixar(self);
        let playlist = match l {
            Linha::Playlist(id, ..) => Some(id),
            _ => None,
        };
        let fixado = matches!(
            l,
            Linha::Playlist(_, _, true) | Linha::Album(_, true) | Linha::Artista(_, true) | Linha::Genero(_, true)
        );
        let titulo = self
            .rotulo_da_aba(&crate::abas::Aba {
                lugar: l.lugar(self).unwrap_or_else(|| self.lugar_atual()),
                fixa: None,
                atras: Vec::new(),
            })
            .0;
        let titulo_a11y = titulo.clone();
        let arrasto = ArrastoBib {
            playlist,
            fixar: chave.clone(),
            titulo,
            fundo: hsla(self.acento()),
            texto: V::h(cor::sobre_ui(self.acento())),
        };
        let realce = hsla(com_alfa(self.acento(), 0.18));
        let base = base
            .on_drag(arrasto, |d, _, _, cx| cx.new(|_| d.clone()))
            .when(fixado, |d| {
                d.drag_over::<ArrastoBib>(move |s, _, _, _| s.bg(realce))
                    .on_drop(cx.ouvir(move |me, a: &ArrastoBib, w, cx| {
                        if let Some(c) = a.fixar.clone() {
                            me.executar(
                                &Acao::FixarEm {
                                    chave: c,
                                    antes: chave.clone(),
                                },
                                w,
                                cx,
                            );
                        }
                        cx.notify();
                    }))
            });
        let (l1, l2) = (l.clone(), l);
        base.cursor_pointer()
            .com_papel(Role::TreeItem, titulo_a11y)
            .aria_selected(sel)
            .bg(hsla(com_alfa(self.acento(), if sel { 0.14 } else { 0.07 * h })))
            .on_click(cx.ouvir(move |me, ev: &ClickEvent, w, cx| {
                let Some(lugar) = l1.lugar(me) else {
                    return;
                };
                if ev.modifiers().control {
                    me.executar(&Acao::Aba(AcaoAba::Nova(lugar)), w, cx);
                } else {
                    me.executar(&Acao::AbrirLugar(lugar), w, cx);
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.ouvir(move |me, ev: &MouseDownEvent, _, cx| {
                    let Some(lugar) = l2.lugar(me) else {
                        return;
                    };
                    let mut itens = vec![ItemSuspenso::novo(
                        "app-window",
                        tr!("Abrir em nova aba"),
                        Acao::Aba(AcaoAba::Nova(lugar)),
                    )];
                    if let Some(k) = l2.chave_fixar(me) {
                        let fixado = me.motor.config().interface.fixados.contains(&k);
                        itens.push(ItemSuspenso::novo(
                            if fixado { "pin-off" } else { "pin" },
                            if fixado {
                                tr!("Desafixar")
                            } else {
                                tr!("Fixar na Biblioteca")
                            },
                            Acao::Fixar(k),
                        ));
                    }
                    me.abrir_suspenso(itens, f32::from(ev.position.x), f32::from(ev.position.y), 220.0);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    /// A Biblioteca em tela cheia: as fichas no topo trocam entre as telas dela.
    pub(crate) fn com_fichas(&mut self, atual: Tela, pagina: Div, ds: &mut Desenho) -> Div {
        let v = ds.v;
        // sem espaço, as fichas quebram linha em vez de passar da borda do painel
        let mut fichas = div().flex().flex_wrap().items_center().gap(px(8.0));
        if self.pagina_baixa {
            fichas = fichas.pb(px(10.0));
        } else {
            fichas = fichas.pb(px(18.0)).child(
                tipo(div(), t().tipo.headline)
                    .mr(px(8.0))
                    .text_color(v.fraco())
                    .child(tr!("Sua biblioteca")),
            );
        }
        for tl in [
            Tela::Playlists,
            Tela::Albuns,
            Tela::Artistas,
            Tela::Faixas,
            Tela::Generos,
        ] {
            let ativa = tl == atual;
            let chave = format!("h_ficha_{}", tl.chave());
            let h = self.v(&chave, 0.0);
            fichas = fichas.child(
                tipo(div(), t().tipo.callout)
                    .id(SharedString::from(format!("ficha_{}", tl.chave())))
                    .h(px(32.0))
                    .flex_none()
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
                    .child(ico(tl.icone(), 14.0, if ativa { V::h(v.sobre) } else { v.fraco() }))
                    .child(tl.nome())
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        me.executar(&Acao::Ir(tl), w, cx);
                        cx.notify();
                    })),
            );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(fichas)
            .child(div().flex_1().min_h_0().child(pagina))
    }

    /// A capa de playlist (dicionário: "quadrado com aba/pilha no topo"): duas abas finas empilhadas
    /// acima da capa, que dizem "playlist" mesmo sem ler o texto.
    pub(crate) fn capa_pilha(&self, hash: Option<&str>, lado: f32, icone: &'static str, v: &V) -> Div {
        let aba = (lado * 0.07).max(2.0);
        let raio = if lado < 60.0 { t().raio.small } else { t().raio.medium };
        let topo = |frac: f32, alfa: f32| {
            div()
                .w(px(lado * frac))
                .h(px(aba))
                .rounded_tl(px(raio * 0.6))
                .rounded_tr(px(raio * 0.6))
                .bg(hsla(com_alfa(v.p.text, alfa)))
        };
        let corpo = match hash {
            Some(_) => self.capa(hash, lado - 2.0 * aba - 2.0, raio, v),
            None => div()
                .size(px(lado - 2.0 * aba - 2.0))
                .rounded(px(raio))
                .bg(hsla(v.p.surface_overlay))
                .flex()
                .items_center()
                .justify_center()
                .child(ico(icone, lado * 0.36, v.fraco()))
                .into_any_element(),
        };
        div()
            .size(px(lado))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(1.0))
            .child(topo(0.70, 0.16))
            .child(topo(0.84, 0.30))
            .child(corpo)
    }
}

/// O coração em gradiente do acento (a capa da lista Amei).
fn capa_amei(lado: f32, v: &V) -> Div {
    div()
        .size(px(lado))
        .flex_none()
        .rounded(px(t().raio.small))
        .bg(gpui_kit::linear_gradient(
            135.0,
            gpui_kit::linear_color_stop(hsla(v.acento), 0.0),
            gpui_kit::linear_color_stop(hsla(cor::misturar(v.acento, v.p.bg, 0.55)), 1.0),
        ))
        .flex()
        .items_center()
        .justify_center()
        .child(ico("heart-fill", lado * 0.42, gpui_kit::white()))
}

/// O gênero (dicionário: o tipo se vê pelo formato): quadrado na cor do gênero com a etiqueta.
pub(crate) fn capa_genero(nome: &str, lado: f32, v: &V) -> Div {
    let _ = v;
    let fundo = cor_do_nome_girada(nome, 0.55, 0.12, 40.0);
    let topo = cor_do_nome(nome, 0.68, 0.13);
    div()
        .size(px(lado))
        .flex_none()
        .rounded(px(t().raio.small))
        .bg(gpui_kit::linear_gradient(
            135.0,
            gpui_kit::linear_color_stop(hsla(topo), 0.0),
            gpui_kit::linear_color_stop(hsla(fundo), 1.0),
        ))
        .flex()
        .items_center()
        .justify_center()
        .child(ico("tags", lado * 0.42, hsla(cor::sobre(fundo))))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cada_linha_sai_do_seu_trecho() {
        let ordem = Arc::new(OrdensLateral {
            tipo: TipoArtista::Faixa,
            albuns: vec![7, 3],
            artistas: vec![1],
            generos: Vec::new(),
        });
        let mut l = Linhas::default();
        l.por(Linha::Amei);
        l.por(Linha::Secao(2, Some(2)));
        l.junta(Parte::DaOrdem(2, ordem.clone()));
        l.por(Linha::Secao(3, Some(1)));
        l.junta(Parte::DaOrdem(3, ordem.clone()));
        l.junta(Parte::DaOrdem(4, ordem));
        let todas: Vec<Linha> = (0..l.n).filter_map(|i| l.linha(i)).collect();
        assert_eq!(
            todas,
            [
                Linha::Amei,
                Linha::Secao(2, Some(2)),
                Linha::Album(7, false),
                Linha::Album(3, false),
                Linha::Secao(3, Some(1)),
                Linha::Artista(1, false),
            ]
        );
        assert_eq!(l.linha(l.n), None);
    }
}
