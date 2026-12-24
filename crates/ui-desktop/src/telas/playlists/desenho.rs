//! Playlists (R2.5): a árvore de pastas e playlists à esquerda, a playlist aberta à direita; o editor de
//! listas inteligentes, os diálogos, o menu suspenso e as peças de avaliação (estrelas e "amei") usadas
//! também na tabela de faixas, no "Tocando agora" e na barra.

use std::rc::Rc;

use core_library::inteligente::{Campo, Medida, Ordem, Regras, TipoCampo};
use core_library::playlist_io::Formato;
use gpui_kit::{ClickEvent, uniform_list};

use crate::dialogos::{Dialogo, ItemSuspenso};
use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::colecao::desenho::{duracao_longa, plural};
use crate::telas::lateral::desenho::ArrastoBib;
use crate::telas::playlists::{AcaoLista, EdicaoRegra, ItemLista, NoArvore, erro_nas_regras};
use crate::telas::spotify::AcaoSpotify;

const LARGURA_ARVORE: f32 = 288.0;
/// Com menos que isto ao lado da árvore, a página mostra uma coisa por vez: a árvore ou a playlist (U5).
const DETALHE_MIN: f32 = 520.0;
/// O mínimo de altura da tabela de uma playlist.
const TABELA_MIN: f32 = 170.0;
const LINHA_ARVORE: f32 = 34.0;
const LINHA_ARVORE_PL: f32 = 52.0;
const MINI_ARVORE: f32 = 40.0;
pub(crate) const LINHA_PLAYLIST: f32 = 52.0;

/// O que se arrasta para reordenar a playlist (e a prévia que segue o mouse).
#[derive(Clone)]
pub struct ArrastoLista {
    pub de: usize,
    pub titulo: String,
    pub fundo: Hsla,
    pub texto: Hsla,
}

impl Render for ArrastoLista {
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

pub(crate) fn l(a: AcaoLista) -> Acao {
    Acao::Lista(a)
}

/// Resumo das regras numa linha ("Estrelas maior que 3 · Aleatória · até 100 faixas").
fn resumo_regras(r: &Regras) -> String {
    let mut partes: Vec<String> = r
        .regras
        .iter()
        .map(|x| match x.campo.tipo() {
            TipoCampo::SimNao => {
                if x.valor.trim().eq_ignore_ascii_case("sim") {
                    x.campo.nome().to_owned()
                } else {
                    trf!("sem {campo}", campo = x.campo.nome().to_lowercase())
                }
            }
            _ => format!("{} {} {}", x.campo.nome(), x.op.nome(), x.valor),
        })
        .collect();
    if partes.len() > 1 {
        let junta = format!(" {} ", if r.todas { tr!("e") } else { tr!("ou") });
        partes = vec![partes.join(&junta)];
    }
    if partes.is_empty() {
        partes.push(tr!("Todas as faixas").into());
    }
    partes.push(trf!(
        "ordem: {ordem}{desc}",
        ordem = r.ordem.nome().to_lowercase(),
        desc = if r.decrescente && r.ordem != Ordem::Aleatoria {
            format!(" ({})", tr!("decrescente"))
        } else {
            String::new()
        }
    ));
    if let Some(lim) = r.limite {
        partes.push(trf!("até {a0} {a1}", a0 = lim.quanto, a1 = nome_medida(lim.medida)));
    }
    partes.join(" · ")
}

fn nome_medida(m: Medida) -> &'static str {
    match m {
        Medida::Faixas => tr!("faixas"),
        Medida::Minutos => tr!("minutos"),
        Medida::Megabytes => tr!("MB"),
    }
}

impl Casca {
    /// Estrelas e "amei" de uma faixa pela coleção.
    pub(crate) fn avaliacao_de(&self, caminho: &str) -> (u32, bool) {
        match (&self.colecao, self.indice_do_caminho(caminho)) {
            (Some(c), Some(i)) => (c.faixas[i].nota, c.faixas[i].amada),
            _ => (0, false),
        }
    }

    // ------------------------------------------------------------------ peças de avaliação

    /// Cinco estrelas. Passar o mouse mostra a nota que um clique dá; clicar na nota atual apaga.
    /// `vazias`: opacidade das estrelas apagadas (na tabela só aparecem com o mouse na linha).
    #[allow(
        clippy::too_many_arguments,
        reason = "uma peça do design system; os parâmetros são o desenho"
    )]
    pub(crate) fn estrelas_el(
        &mut self,
        id: SharedString,
        caminhos: Rc<Vec<String>>,
        nota: u32,
        tamanho: f32,
        vazias: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if !self.motor.config().avaliacao.mostrar_estrelas {
            return div().id(id);
        }
        let sobre = self
            .listas
            .hover_estrela
            .as_ref()
            .filter(|(i, _)| *i == id)
            .map(|(_, k)| *k);
        let mostra = sobre.unwrap_or(nota);
        let pulso = self.v(&format!("est_{id}"), 1.0);
        let mut linha = div().id(id.clone()).flex().items_center().gap(px(1.0)).flex_none();
        for k in 1..=5u32 {
            let cheia = k <= mostra;
            let cor = if cheia {
                if sobre.is_some() { v.ac_a(0.75) } else { v.ac() }
            } else {
                v.tenue()
            };
            let escala = if cheia && k <= nota { pulso } else { 1.0 };
            let id2 = id.clone();
            let id3 = id.clone();
            let caminhos = caminhos.clone();
            linha = linha.child(
                div()
                    .id((id.clone(), k as usize))
                    .size(px(tamanho + 4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    // no menu da faixa há espaço para o alvo inteiro; nas linhas, não
                    .when(tamanho < 16.0, |d| {
                        d.alvo_livre("cinco estrelas numa linha; a nota também se dá pelo menu da faixa")
                    })
                    .aria_label(trf!("Nota {k} de 5", k = k))
                    .opacity(if cheia || sobre.is_some() { 1.0 } else { vazias })
                    .child(ico(if cheia { "star-fill" } else { "star" }, tamanho * escala, cor))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        if *e {
                            me.listas.hover_estrela = Some((id2.clone(), k));
                        } else if me
                            .listas
                            .hover_estrela
                            .as_ref()
                            .is_some_and(|(i, kk)| *i == id2 && *kk == k)
                        {
                            me.listas.hover_estrela = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        cx.stop_propagation();
                        let n = if k == nota { 0 } else { k };
                        let chave = format!("est_{id3}");
                        me.mola(&chave, || crate::mola::Mola::de("bouncy", 1.0))
                            .saltar_para(0.55);
                        me.alvo(&chave, "bouncy", 1.0);
                        me.executar(
                            &l(AcaoLista::Estrelas {
                                caminhos: caminhos.to_vec(),
                                n,
                            }),
                            w,
                            cx,
                        );
                    })),
            );
        }
        linha.tooltip(move |w, cx| {
            Tooltip::new(match nota {
                0 => tr!("Sem estrelas: clique para dar").to_owned(),
                1 => tr!("1 estrela (clique nela de novo para tirar)").to_owned(),
                n => trf!("{n} estrelas (clique na última de novo para tirar)", n = n),
            })
            .build(w, cx)
        })
    }

    /// O coração do "amei": bate (mola `bouncy`) ao ser marcado.
    pub(crate) fn coracao_el(
        &mut self,
        id: &'static str,
        caminhos: Vec<String>,
        amada: bool,
        tamanho: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if !self.motor.config().avaliacao.mostrar_amei {
            return div().id(id);
        }
        let h = self.v(&format!("h_{id}"), 0.0);
        let pulso = if amada { self.v("pulso_amei", 1.0) } else { 1.0 };
        let cor = if amada {
            v.ac()
        } else {
            hsla(cor::misturar(v.p.text_faint, v.p.text, h))
        };
        div()
            .id(id)
            .size(px(tamanho + 16.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(v.ac_a(0.08 * h))
            .cursor_pointer()
            .child(ico(if amada { "heart-fill" } else { "heart" }, tamanho * pulso, cor))
            .tooltip(move |w, cx| Tooltip::new(if amada { tr!("Tirar do “amei”") } else { tr!("Amei") }).build(w, cx))
            .botao_a11y(if amada { tr!("Tirar do “amei”") } else { tr!("Amei") })
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| {
                cx.stop_propagation();
                me.executar(
                    &l(AcaoLista::Amar {
                        caminhos: caminhos.clone(),
                        amada: !amada,
                    }),
                    w,
                    cx,
                );
            }))
    }

    // ------------------------------------------------------------------ tela

    pub(crate) fn tela_playlists(&mut self, p: f32, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        if self.colecao.is_none() {
            return self.esqueleto(Tela::Faixas, p, v, largura);
        }
        if self.listas.playlists.is_empty() && self.listas.pastas.is_empty() {
            return self.sem_playlists(p, v, cx);
        }
        let sel = self.listas.selecionada().cloned();
        if largura - LARGURA_ARVORE - 57.0 < DETALHE_MIN {
            return match sel.filter(|_| !self.listas.arvore_na_frente) {
                Some(pl) => div().size_full().child(self.detalhe_playlist(pl, true, p, v, cx)),
                None => Self::entrar(self.arvore_vista(p, v, cx).w_full(), 0, p).h_full(),
            };
        }
        let arvore = self.arvore_vista(p, v, cx);
        let detalhe = match sel {
            Some(pl) => self.detalhe_playlist(pl, false, p, v, cx).into_any_element(),
            None => self.nada_selecionado(v).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .gap(px(28.0))
            .child(Self::entrar(arvore, 0, p).h_full())
            .child(
                div()
                    .w(px(1.0))
                    .h_full()
                    .bg(hsla(com_alfa(v.p.outline, 0.5)))
                    .opacity(suave(0.0, 0.8, p)),
            )
            .child(div().flex_1().min_w_0().h_full().child(detalhe))
    }

    fn sem_playlists(&mut self, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let criar = self.botao(
            "pl_vazio_criar",
            Some("list-plus"),
            tr!("Criar playlist"),
            true,
            v,
            cx,
            l(AcaoLista::NovaPlaylist {
                pasta: None,
                caminhos: Vec::new(),
            }),
        );
        let intel = self.botao(
            "pl_vazio_intel",
            Some("sparkles"),
            tr!("Lista inteligente"),
            false,
            v,
            cx,
            l(AcaoLista::NovaInteligente {
                pasta: None,
                modelo: None,
            }),
        );
        let importar = self.botao(
            "pl_vazio_importar",
            Some("download"),
            tr!("Importar"),
            false,
            v,
            cx,
            l(AcaoLista::Importar),
        );
        let spotify = self.botao(
            "pl_vazio_spotify",
            Some("heart"),
            tr!("Trazer do Spotify"),
            false,
            v,
            cx,
            Acao::Spotify(AcaoSpotify::Abrir),
        );
        let youtube = self.botao(
            "pl_vazio_youtube",
            Some("link"),
            tr!("Trazer do YouTube"),
            false,
            v,
            cx,
            Acao::Spotify(AcaoSpotify::AbrirYouTube(None)),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(Self::entrar(Self::cabecalho(tr!("Playlists"), "", v), 0, p))
            .child(Self::entrar(
                div()
                    .mt(px(40.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(14.0))
                    .child(
                        div()
                            .size(px(72.0))
                            .rounded_full()
                            .bg(v.ac_a(0.12))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ico("library", 30.0, v.ac())),
                    )
                    .child(tipo(div(), t().tipo.headline).child(tr!("Nenhuma playlist ainda")))
                    .child(
                        tipo(div(), t().tipo.body)
                            .text_color(v.fraco())
                            .max_w(px(460.0))
                            .text_center()
                            .child(tr!(
                                "Monte uma à mão, deixe uma lista inteligente se montar sozinha pelas regras, \
                                 ou traga as que você já tem em M3U8, XSPF, CSV, JSON ou texto."
                            )),
                    )
                    .child(
                        div()
                            .mt(px(6.0))
                            .flex()
                            .gap(px(10.0))
                            .child(criar)
                            .child(intel)
                            .child(importar),
                    )
                    .child(div().flex().gap(px(10.0)).child(spotify).child(youtube)),
                1,
                p,
            ))
    }

    fn nada_selecionado(&self, v: &V) -> Div {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .child(ico("library", 28.0, v.tenue()))
            .child(
                tipo(div(), t().tipo.body)
                    .text_color(v.fraco())
                    .child(tr!("Escolha uma playlist à esquerda.")),
            )
    }

    /// Itens do "+": criar, importar e os modelos de lista inteligente.
    pub(crate) fn itens_mais(&self) -> Vec<ItemSuspenso> {
        let pasta = self.pasta_da_selecao();
        let mut v = vec![
            ItemSuspenso::novo(
                "list-plus",
                tr!("Nova playlist"),
                l(AcaoLista::NovaPlaylist {
                    pasta,
                    caminhos: Vec::new(),
                }),
            ),
            ItemSuspenso::novo(
                "sparkles",
                tr!("Nova lista inteligente"),
                l(AcaoLista::NovaInteligente { pasta, modelo: None }),
            ),
            ItemSuspenso::novo("folder-plus", tr!("Nova pasta"), l(AcaoLista::NovaPasta { pai: None })),
            ItemSuspenso::novo("download", tr!("Importar playlist…"), l(AcaoLista::Importar)).separado(),
            ItemSuspenso::novo("inbox", tr!("Trazer do Spotify"), Acao::Spotify(AcaoSpotify::Abrir)),
            ItemSuspenso::novo(
                "link",
                tr!("Trazer do YouTube"),
                Acao::Spotify(AcaoSpotify::AbrirYouTube(None)),
            ),
        ];
        if self.listas.repetidas > 0 {
            v.push(
                ItemSuspenso::novo(
                    "copy-minus",
                    trf!(
                        "Juntar {a0} repetidas",
                        a0 = plural(self.listas.repetidas, tr!("playlist"), tr!("playlists"))
                    ),
                    l(AcaoLista::JuntarRepetidas),
                )
                .separado(),
            );
        }
        for (i, (nome, _)) in Regras::modelos().into_iter().enumerate() {
            let mut it = ItemSuspenso::novo(
                "sparkles",
                nome,
                l(AcaoLista::NovaInteligente { pasta, modelo: Some(i) }),
            );
            if i == 0 {
                it = it.com_secao(tr!("MODELOS DE LISTA INTELIGENTE"));
            }
            v.push(it);
        }
        v
    }

    fn itens_da_playlist(&self, id: i64) -> Vec<ItemSuspenso> {
        let Some(p) = self.listas.playlist(id) else {
            return Vec::new();
        };
        let inteligente = !p.regras.is_empty();
        let mut v = vec![
            ItemSuspenso::novo(
                "play",
                tr!("Tocar"),
                l(AcaoLista::Tocar {
                    aleatorio: false,
                    inicio: 0,
                }),
            ),
            ItemSuspenso::novo("pencil", tr!("Renomear…"), l(AcaoLista::Renomear(id))).separado(),
        ];
        if inteligente {
            v.push(ItemSuspenso::novo(
                "sliders-horizontal",
                tr!("Editar regras…"),
                l(AcaoLista::EditarRegras(id)),
            ));
        }
        v.push(ItemSuspenso::novo("copy", tr!("Duplicar"), l(AcaoLista::Duplicar(id))));
        if !inteligente {
            v.push(ItemSuspenso::novo(
                "replace-all",
                tr!("Procurar substitutas para todas"),
                l(AcaoLista::ProcurarSubstitutas(id, None)),
            ));
        }
        // mover: a raiz e cada pasta (a atual marcada)
        let mut primeira = true;
        let mut mover = |icone, rotulo: String, pasta: Option<i64>, nivel: usize, v: &mut Vec<ItemSuspenso>| {
            let mut it = ItemSuspenso::novo(
                icone,
                format!("{}{rotulo}", "   ".repeat(nivel)),
                l(AcaoLista::MoverPara { id, pasta }),
            )
            .marcado(p.pasta == pasta);
            if primeira {
                it = it.separado();
                primeira = false;
            }
            v.push(it);
        };
        if !self.listas.pastas.is_empty() {
            mover("library", tr!("Mover para a raiz").into(), None, 0, &mut v);
            for (nivel, pasta) in self.listas.pastas_em_ordem() {
                mover(
                    "folder",
                    trf!("Mover para “{a0}”", a0 = pasta.nome),
                    Some(pasta.id),
                    nivel,
                    &mut v,
                );
            }
        }
        for (i, f) in Formato::TODOS.into_iter().enumerate() {
            let mut it = ItemSuspenso::novo(
                "upload",
                trf!("Exportar {a0}", a0 = f.nome()),
                l(AcaoLista::Exportar(id, f)),
            );
            if i == 0 {
                it = it.separado();
            }
            v.push(it);
        }
        v.push(
            ItemSuspenso::novo("trash-2", tr!("Apagar…"), l(AcaoLista::Apagar(id)))
                .perigo()
                .separado(),
        );
        v
    }

    fn itens_da_pasta(&self, id: i64) -> Vec<ItemSuspenso> {
        vec![
            ItemSuspenso::novo(
                "list-plus",
                tr!("Nova playlist aqui"),
                l(AcaoLista::NovaPlaylist {
                    pasta: Some(id),
                    caminhos: Vec::new(),
                }),
            ),
            ItemSuspenso::novo(
                "sparkles",
                tr!("Nova lista inteligente aqui"),
                l(AcaoLista::NovaInteligente {
                    pasta: Some(id),
                    modelo: None,
                }),
            ),
            ItemSuspenso::novo(
                "folder-plus",
                tr!("Nova pasta dentro"),
                l(AcaoLista::NovaPasta { pai: Some(id) }),
            ),
            ItemSuspenso::novo("pencil", tr!("Renomear…"), l(AcaoLista::RenomearPasta(id))).separado(),
            ItemSuspenso::novo("trash-2", tr!("Apagar pasta…"), l(AcaoLista::ApagarPasta(id))).perigo(),
        ]
    }

    fn arvore_vista(&mut self, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let h_mais = self.v("h_pl_mais", 0.0);
        let mais = div()
            .id("pl_mais")
            .size(px(30.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(v.ac_a(0.10 + 0.08 * h_mais))
            .cursor_pointer()
            .child(ico("list-plus", 16.0, v.ac()))
            .tooltip(|w, cx| Tooltip::new(tr!("Criar ou importar")).build(w, cx))
            .botao_a11y(tr!("Criar ou importar"))
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_pl_mais", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(|me, e: &gpui_kit::ClickEvent, _, cx| {
                cx.stop_propagation();
                let itens = me.itens_mais();
                me.abrir_suspenso(
                    itens,
                    f32::from(e.position().x) - 8.0,
                    f32::from(e.position().y) + 14.0,
                    300.0,
                );
                cx.notify();
            }));
        let realce = v.ac_a(0.12);
        let cabeca = div()
            .id("pl_cabeca_raiz")
            .flex()
            .items_center()
            .justify_between()
            .pb(px(14.0))
            .rounded(px(t().raio.medium))
            .drag_over::<ArrastoBib>(move |s, _, _, _| s.bg(realce))
            .on_drop(cx.listener(|me, a: &ArrastoBib, w, cx| {
                if let Some(id) = a.playlist {
                    me.executar(&l(AcaoLista::MoverPara { id, pasta: None }), w, cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(tipo(div(), t().tipo.title2).child(tr!("Playlists")))
                    .child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(plural(
                        self.listas.playlists.len(),
                        "playlist",
                        "playlists",
                    ))),
            )
            .child(mais);
        let mut lista = div()
            .id("arvore_playlists")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.0));
        for (i, (nivel, no)) in self.listas.arvore().into_iter().enumerate() {
            let linha = self.linha_arvore(nivel, no, v, cx);
            lista = lista.child(Self::entrar(linha, i + 1, p));
        }
        div()
            .w(px(LARGURA_ARVORE))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .child(cabeca)
            .child(lista)
    }

    fn linha_arvore(&mut self, nivel: usize, no: NoArvore, v: &V, cx: &mut Context<Self>) -> Div {
        let (chave, nome_ico, nome, conta, sel, aberta, id) = match no {
            NoArvore::Pasta(id) => {
                let Some(pa) = self.listas.pasta(id) else { return div() };
                let aberta = self.listas.abertas.contains(&id);
                (
                    format!("ha_p{id}"),
                    if aberta { "folder-open" } else { "folder" },
                    pa.nome.clone(),
                    None,
                    false,
                    Some(aberta),
                    id,
                )
            }
            NoArvore::Playlist(id) => {
                let Some(pl) = self.listas.playlist(id) else {
                    return div();
                };
                let n = self.listas.total(pl);
                (
                    format!("ha_l{id}"),
                    if pl.regras.is_empty() { "list-music" } else { "sparkles" },
                    pl.nome.clone(),
                    Some(n),
                    self.listas.sel == Some(id),
                    None,
                    id,
                )
            }
        };
        let nome_arrasto = nome.clone();
        let h = self.v(&chave, 0.0);
        let destaque = match self.listas.destaque {
            Some((d, _)) if d == id && matches!(no, NoArvore::Playlist(_)) => self.v("destaque", 0.0),
            _ => 0.0,
        };
        let cor_t = if sel {
            v.ac()
        } else {
            hsla(cor::misturar(v.p.text_muted, v.p.text, h))
        };
        let giro = aberta.map(|a| {
            let k = format!("giro_{id}");
            self.alvo(&k, "snappy", if a { 1.0 } else { 0.0 });
            self.v(&k, if a { 1.0 } else { 0.0 })
        });
        let seta: AnyElement = match giro {
            Some(g) => svg()
                .path(icone("chevron-right"))
                .size(px(14.0))
                .text_color(v.tenue())
                .with_transformation(gpui_kit::Transformation::rotate(gpui_kit::radians(
                    g * std::f32::consts::FRAC_PI_2,
                )))
                .into_any_element(),
            None => div().w(px(14.0)).into_any_element(),
        };
        let mut d = tipo(div(), t().tipo.callout)
            .id(SharedString::from(chave.clone()))
            .h(px(if conta.is_some() {
                LINHA_ARVORE_PL
            } else {
                alvo(LINHA_ARVORE)
            }))
            .pl(px(6.0 + nivel as f32 * 16.0))
            .pr(px(10.0))
            .rounded(px(t().raio.medium))
            .bg(if sel {
                v.ac_a(0.14 + 0.03 * h)
            } else {
                v.ac_a(0.07 * h + 0.22 * destaque)
            })
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .text_color(cor_t)
            .font_weight(peso(if sel { 600.0 } else { 500.0 }))
            .child(seta);
        match conta {
            // playlist: miniatura com as capas, nome e "N faixas" embaixo
            Some(n) => {
                let capas = self.listas.capas.get(&id).cloned().unwrap_or_default();
                let mini = self.mosaico_capas(capas, nome_ico == "sparkles", MINI_ARVORE, v, cx);
                let sub = if nome_ico == "sparkles" {
                    trf!("Inteligente · {a0}", a0 = plural(n, tr!("faixa"), tr!("faixas")))
                } else {
                    plural(n, tr!("faixa"), tr!("faixas"))
                };
                d = d.child(mini).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(nome))
                        .child(
                            tipo(div(), t().tipo.caption)
                                .truncate()
                                .font_weight(peso(400.0))
                                .font_features(tnum())
                                .text_color(if sel { v.fraco() } else { v.tenue() })
                                .child(sub),
                        ),
                );
            }
            None => {
                d = d
                    .child(ico(nome_ico, 16.0, if sel { v.ac() } else { v.fraco() }))
                    .child(div().flex_1().min_w_0().truncate().child(nome));
            }
        }
        let ch = chave.clone();
        d = d
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&ch, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| {
                let a = match no {
                    NoArvore::Pasta(id) => AcaoLista::AlternarPasta(id),
                    NoArvore::Playlist(id) => AcaoLista::Selecionar(id),
                };
                me.executar(&l(a), w, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |me, e: &MouseDownEvent, w, cx| {
                    let itens = match no {
                        NoArvore::Pasta(id) => me.itens_da_pasta(id),
                        NoArvore::Playlist(id) => {
                            me.executar(&l(AcaoLista::Selecionar(id)), w, cx);
                            me.itens_da_playlist(id)
                        }
                    };
                    me.abrir_suspenso(itens, f32::from(e.position.x), f32::from(e.position.y), 264.0);
                    cx.notify();
                }),
            );
        // R7.9: arrastar a playlist para uma pasta (ou para "Playlists", a raiz); a pasta recebe
        let realce = v.ac_a(0.18);
        match no {
            NoArvore::Playlist(pl) => {
                let arrasto = ArrastoBib {
                    playlist: Some(pl),
                    fixar: Some(format!("pl:{pl}")),
                    titulo: nome_arrasto,
                    fundo: hsla(self.acento()),
                    texto: V::h(cor::sobre_ui(self.acento())),
                };
                d = d.on_drag(arrasto, |a, _, _, cx| cx.new(|_| a.clone()));
            }
            NoArvore::Pasta(pasta) => {
                d = d
                    .drag_over::<ArrastoBib>(move |s, _, _, _| s.bg(realce))
                    .on_drop(cx.listener(move |me, a: &ArrastoBib, w, cx| {
                        if let Some(id) = a.playlist {
                            me.executar(&l(AcaoLista::MoverPara { id, pasta: Some(pasta) }), w, cx);
                        }
                    }));
            }
        }
        div().child(d)
    }

    /// Até quatro capas diferentes da playlist num mosaico 2×2 (uma só: inteira; nenhuma: o ícone).
    fn mosaico(
        &mut self,
        itens: &[ItemLista],
        inteligente: bool,
        lado: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut capas: Vec<String> = Vec::new();
        if let Some(c) = self.colecao.clone() {
            for it in itens {
                if let Some(h) = it.fi.and_then(|fi| c.faixas[fi].capa.clone())
                    && !capas.contains(&h)
                {
                    capas.push(h);
                    if capas.len() == 4 {
                        break;
                    }
                }
            }
        }
        self.mosaico_capas(capas, inteligente, lado, v, cx)
    }

    /// O mosaico a partir das capas já escolhidas (miniaturas da lista e cabeça da playlist).
    pub(crate) fn mosaico_capas(
        &mut self,
        capas: Vec<String>,
        inteligente: bool,
        lado: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let r = t().raio.card.min(lado * 0.14);
        let sombra_n = if lado > 64.0 { 3 } else { 1 };
        if capas.len() < 4 {
            if let Some(h) = capas.first().cloned() {
                return div()
                    .rounded(px(r))
                    .shadow(sombra(sombra_n, self.escuro()))
                    .child(self.capa_grade_el(Some(&h), lado, r, v, cx))
                    .into_any_element();
            }
            return div()
                .size(px(lado))
                .flex_none()
                .rounded(px(r))
                .bg(gpui_kit::linear_gradient(
                    135.0,
                    gpui_kit::linear_color_stop(v.ac_a(0.32), 0.0),
                    gpui_kit::linear_color_stop(v.ac_a(0.08), 1.0),
                ))
                .border_1()
                .border_color(v.ac_a(0.18))
                .flex()
                .items_center()
                .justify_center()
                .child(ico(
                    if inteligente { "sparkles" } else { "list-music" },
                    lado * 0.34,
                    v.ac(),
                ))
                .into_any_element();
        }
        let meio = lado / 2.0;
        let mut grade = div()
            .size(px(lado))
            .flex_none()
            .rounded(px(r))
            .overflow_hidden()
            .shadow(sombra(sombra_n, self.escuro()))
            .flex()
            .flex_wrap();
        for h in capas {
            grade = grade.child(self.capa_grade_el(Some(&h), meio, 0.0, v, cx));
        }
        grade.into_any_element()
    }

    /// `estreita`: sem a árvore ao lado; a capa encolhe e um botão volta à lista de playlists.
    fn detalhe_playlist(
        &mut self,
        pl: core_store::Playlist,
        estreita: bool,
        p: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let itens = self.listas.itens.clone();
        let regras = Regras::de_json(&pl.regras);
        let inteligente = regras.is_some();
        let c = self.colecao.clone();
        let dur: u64 = c.as_ref().map_or(0, |c| {
            itens
                .iter()
                .filter_map(|i| i.fi)
                .map(|fi| c.faixas[fi].duracao_ms)
                .sum()
        });
        let faltando = itens.iter().filter(|i| i.fi.is_none()).count();
        let troca = self.v("lista_troca", 1.0).clamp(0.0, 1.0);

        let alvo_lado = match self.motor.config().vista.capa_playlist.as_str() {
            _ if estreita => 104.0,
            "pequena" => 104.0,
            "grande" => 184.0,
            _ => 132.0,
        };
        self.alvo("pl_capa_lado", "smooth", alvo_lado);
        let lado = self.v("pl_capa_lado", alvo_lado);
        let capa = self.mosaico(&itens, inteligente, lado, v, cx);
        let mut sub = div().flex().items_center().flex_wrap().gap(px(6.0)).child(
            tipo(div(), t().tipo.body).text_color(v.fraco()).child(format!(
                "{} · {}",
                plural(itens.len(), tr!("faixa"), tr!("faixas")),
                duracao_longa(dur)
            )),
        );
        if faltando > 0 && !inteligente {
            let h = self.v("h_faltando", 0.0);
            sub = sub.child(
                tipo(div(), t().tipo.callout)
                    .id("pl_faltando")
                    .px(px(8.0))
                    .h(px(24.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .bg(hsla(com_alfa(t().tom_aviso, 0.12 + 0.08 * h)))
                    .text_color(crate::acesso_ui::tom(t().tom_aviso))
                    .cursor_pointer()
                    .max_w_full()
                    .min_w_0()
                    .child(ico("file-question", 13.0, crate::acesso_ui::tom(t().tom_aviso)))
                    .child(div().min_w_0().truncate().child(if faltando == 1 {
                        tr!("1 não encontrada · resolver").to_owned()
                    } else {
                        trf!("{a0} não encontradas · resolver", a0 = formatar_num(faltando as u64))
                    }))
                    .tooltip(|w, cx| {
                        Tooltip::new(tr!("Arquivos que saíram da coleção (movidos ou apagados)")).build(w, cx)
                    })
                    .botao_a11y(tr!("Arquivos que saíram da coleção (movidos ou apagados)"))
                    .on_hover(cx.listener(|me, e: &bool, _, cx| {
                        me.alvo("h_faltando", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(|me, _, w, cx| {
                        if let Some(id) = me.listas.sel {
                            me.executar(&l(AcaoLista::ProcurarSubstitutas(id, None)), w, cx);
                        }
                    })),
            );
        }
        if !inteligente {
            let selos = self.selos_substitutas(v, cx);
            sub = sub.children(selos);
        }
        let faltam = self.listas.faltam.clone();
        if !faltam.is_empty() {
            let selo = self.selo_que_faltam(faltam.len(), v, cx);
            sub = sub.child(selo);
        }
        let mut info = div()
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
                    .child(tipo(div(), t().tipo.micro).text_color(v.ac()).child(if inteligente {
                        tr!("LISTA INTELIGENTE")
                    } else {
                        tr!("PLAYLIST")
                    }))
                    .when(self.listas.tocando == Some(pl.id) && self.atual.is_some(), |d| {
                        d.child(
                            tipo(div(), t().tipo.micro)
                                .id("pl_tocando")
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .text_color(v.ac())
                                .child(ico("audio-lines", 12.0, v.ac()))
                                .child(tr!("TOCANDO DAQUI")),
                        )
                    }),
            )
            .child(
                tipo(div(), t().tipo.title1)
                    .line_clamp(3)
                    .text_ellipsis()
                    .child(pl.nome.clone()),
            )
            .child(sub);
        if let Some(r) = &regras {
            info = info.child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.tenue())
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(resumo_regras(r)),
            );
        }

        let id = pl.id;
        let tocar = self.botao(
            "pl_tocar",
            Some("play"),
            tr!("Tocar"),
            true,
            v,
            cx,
            l(AcaoLista::Tocar {
                aleatorio: false,
                inicio: 0,
            }),
        );
        let aleatorio = self.botao(
            "pl_aleatorio",
            Some("shuffle"),
            tr!("Aleatório"),
            false,
            v,
            cx,
            l(AcaoLista::Tocar {
                aleatorio: true,
                inicio: 0,
            }),
        );
        // nada que toque (vazia, ou só faixas que sumiram do disco): os dois botões esperam
        let tocaveis = itens.iter().any(|i| i.fi.is_some());
        let (tocar, aleatorio) = if tocaveis {
            (tocar.into_any_element(), aleatorio.into_any_element())
        } else {
            let dica = tr!("Nada para tocar nesta playlist ainda");
            (
                Self::desligado("pl_tocar_off", tocar, dica).into_any_element(),
                Self::desligado("pl_aleatorio_off", aleatorio, dica).into_any_element(),
            )
        };
        let mut botoes = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(10.0))
            .mt(px(10.0))
            .when(estreita, |d| {
                d.child(self.botao_icone(
                    "pl_voltar",
                    "arrow-left",
                    18.0,
                    false,
                    tr!("Ver as playlists"),
                    v,
                    cx,
                    l(AcaoLista::VerArvore),
                ))
            })
            .child(tocar)
            .child(aleatorio);
        if inteligente {
            botoes = botoes.child(self.botao(
                "pl_regras",
                Some("sliders-horizontal"),
                tr!("Editar regras"),
                false,
                v,
                cx,
                l(AcaoLista::EditarRegras(id)),
            ));
            if regras.as_ref().is_some_and(|r| r.ordem == Ordem::Aleatoria) {
                botoes = botoes.child(self.botao_icone(
                    "pl_sortear",
                    "shuffle",
                    16.0,
                    false,
                    tr!("Sortear outra ordem"),
                    v,
                    cx,
                    l(AcaoLista::Sortear),
                ));
            }
        }
        let h_exp = self.v("h_pl_exportar", 0.0);
        let exportar = tipo(div(), t().tipo.callout)
            .id("pl_exportar")
            .h(px(36.0))
            .px(px(14.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .gap(px(8.0))
            .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.08 * h_exp)))
            .border_1()
            .border_color(v.borda())
            .font_weight(peso(600.0))
            .cursor_pointer()
            .child(ico("upload", 16.0, v.texto()))
            .child(tr!("Exportar"))
            .child(ico("chevron-down", 14.0, v.tenue()))
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_pl_exportar", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, e: &gpui_kit::ClickEvent, _, cx| {
                cx.stop_propagation();
                let itens = Formato::TODOS
                    .into_iter()
                    .map(|f| ItemSuspenso::novo("upload", f.nome(), l(AcaoLista::Exportar(id, f))))
                    .collect();
                me.abrir_suspenso(
                    itens,
                    f32::from(e.position().x) - 20.0,
                    f32::from(e.position().y) + 16.0,
                    260.0,
                );
                cx.notify();
            }));
        botoes = botoes.child(exportar);
        let h_mais = self.v("h_pl_tres", 0.0);
        botoes = botoes.child(
            div()
                .id("pl_tres")
                .size(px(36.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(v.ac_a(0.08 * h_mais))
                .cursor_pointer()
                .child(ico("ellipsis", 18.0, v.fraco()))
                .tooltip(|w, cx| Tooltip::new(tr!("Mais")).build(w, cx))
                .botao_a11y(tr!("Mais"))
                .on_hover(cx.listener(|me, e: &bool, _, cx| {
                    me.alvo("h_pl_tres", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(cx.listener(move |me, e: &gpui_kit::ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let itens = me.itens_da_playlist(id);
                    me.abrir_suspenso(
                        itens,
                        f32::from(e.position().x) - 20.0,
                        f32::from(e.position().y) + 16.0,
                        264.0,
                    );
                    cx.notify();
                })),
        );
        let topo = div()
            .flex()
            .gap(px(24.0))
            .items_end()
            .pb(px(22.0))
            .child(capa)
            .child(info.child(botoes));

        let filtros = if inteligente { self.fichas_filtro(v, cx) } else { None };
        let cab = div()
            .h(px(32.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .border_b_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
            .text_color(v.tenue())
            .child(div().w(px(if inteligente { 28.0 } else { 56.0 })))
            .child(div().w(px(36.0)))
            .child(tipo(div(), t().tipo.micro).flex_1().child(tr!("TÍTULO")))
            .child(tipo(div(), t().tipo.micro).flex_1().child(tr!("ÁLBUM")))
            .child(tipo(div(), t().tipo.micro).w(px(98.0)).child(tr!("ESTRELAS")))
            .child(
                tipo(div(), t().tipo.micro)
                    .w(px(56.0))
                    .flex()
                    .justify_end()
                    .child(tr!("DURAÇÃO")),
            )
            .child(div().w(px(if inteligente { 0.0 } else { 28.0 })));

        let corpo = if itens.is_empty() && faltam.is_empty() {
            self.playlist_vazia(inteligente, id, v, cx).into_any_element()
        } else {
            let vv = *v;
            let itens2 = itens.clone();
            let cur = self.cursor_de(Tela::Playlists);
            let acc = v.ac();
            uniform_list(
                "tabela_playlist",
                itens.len() + faltam.len(),
                cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.map(|i| {
                        if i >= itens2.len() {
                            return me.linha_que_falta(i, &faltam[i - itens2.len()], &vv, cx);
                        }
                        me.linha_playlist(i, &itens2[i], inteligente, &vv, cx)
                            .border_1()
                            .border_color(if cur == Some(i) {
                                acc
                            } else {
                                gpui_kit::transparent_black()
                            })
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("playlist"))
            .size_full()
            .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .opacity(suave(0.0, 0.9, troca))
            .mt(px(8.0 * (1.0 - troca)))
            // janela baixa: a tabela fica com umas três linhas e a página rola (U5: ela chegava a 0 px)
            .id(SharedString::from(format!("pl_detalhe_{id}")))
            .overflow_y_scroll()
            .child(Self::entrar(topo, 1, p).flex_none())
            .children(filtros.map(|f| Self::entrar(f, 2, p).flex_none()))
            .child(Self::entrar(cab, 2, p).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_h(px(TABELA_MIN))
                    .pt(px(4.0))
                    .opacity(suave(0.15, 0.9, p))
                    .image_cache(self.capas_lru.clone())
                    .child(corpo),
            )
    }

    fn playlist_vazia(&mut self, inteligente: bool, id: i64, v: &V, cx: &mut Context<Self>) -> Div {
        let (icone, titulo, texto, botao) = if inteligente {
            (
                "sparkles",
                tr!("Nenhuma faixa casa com as regras"),
                tr!("Afrouxe uma regra ou troque “todas” por “qualquer uma”."),
                self.botao(
                    "pl_vazia_regras",
                    Some("sliders-horizontal"),
                    tr!("Editar regras"),
                    true,
                    v,
                    cx,
                    l(AcaoLista::EditarRegras(id)),
                ),
            )
        } else {
            (
                "list-plus",
                tr!("Esta playlist está vazia"),
                tr!("Clique com o botão direito numa faixa ou num álbum e escolha “Adicionar à playlist”."),
                self.botao(
                    "pl_vazia_faixas",
                    Some("list-music"),
                    tr!("Ir para Faixas"),
                    true,
                    v,
                    cx,
                    Acao::Ir(Tela::Faixas),
                ),
            )
        };
        div()
            .pt(px(56.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .size(px(64.0))
                    .rounded_full()
                    .bg(v.ac_a(0.10))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(icone, 26.0, v.ac())),
            )
            .child(tipo(div(), t().tipo.headline).child(titulo))
            .child(
                tipo(div(), t().tipo.body)
                    .text_color(v.fraco())
                    .max_w(px(440.0))
                    .text_center()
                    .child(texto),
            )
            .child(div().mt(px(4.0)).child(botao))
    }

    fn linha_playlist(
        &mut self,
        pos: usize,
        it: &ItemLista,
        inteligente: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = self.colecao.clone();
        let chave = format!("hpl{pos}");
        let h = self.v(&chave, 0.0);
        let faixa = it.fi.and_then(|fi| c.as_ref().map(|c| (fi, &c.faixas[fi])));
        let esta = faixa.is_some_and(|(_, f)| self.atual.as_ref().is_some_and(|a| a.id == f.id));
        let tocando = esta && self.inst.estado == Estado::Tocando;
        // aonde levam o artista e o álbum da linha (retorno R9, item 8)
        let mut ir_artista = faixa.and_then(|(_, f)| f.artistas.first().map(|a| Acao::AbrirArtistaDoNome(a.clone())));
        let mut ir_album = faixa.map(|(_, f)| Acao::AbrirAlbum(f.album_idx));
        // a que saiu da coleção: o artista e o álbum que o banco guardou, com link se ainda existem na coleção
        let saida = if faixa.is_none() {
            self.listas.saidas.get(&it.caminho).cloned()
        } else {
            None
        };
        if let (Some((_, art, alb)), Some(c)) = (&saida, c.as_ref()) {
            let (ka, kb) = (
                crate::telas::playlists::dobrar_busca(art),
                crate::telas::playlists::dobrar_busca(alb),
            );
            ir_artista = (!ka.is_empty()
                && c.artistas(core_library::colecao::TipoArtista::Faixa)
                    .iter()
                    .any(|a| crate::telas::playlists::dobrar_busca(&a.nome) == ka))
            .then(|| Acao::AbrirArtistaDoNome(art.clone()));
            ir_album = (!kb.is_empty())
                .then(|| {
                    c.albuns.iter().position(|a| {
                        crate::telas::playlists::dobrar_busca(&a.titulo) == kb
                            && a.faixas.first().is_some_and(|&fi| {
                                c.faixas[fi]
                                    .artistas
                                    .iter()
                                    .any(|x| crate::telas::playlists::dobrar_busca(x) == ka)
                            })
                    })
                })
                .flatten()
                .map(Acao::AbrirAlbum);
        }
        let (titulo, artista, album, capa_h, dur, nota) = match faixa {
            Some((_, f)) => (
                f.titulo_ou_arquivo().to_owned(),
                f.artistas_texto(),
                c.as_ref()
                    .map(|c| c.albuns[f.album_idx].titulo.clone())
                    .unwrap_or_default(),
                f.capa.clone(),
                f.duracao_ms,
                f.nota,
            ),
            None => (
                saida.as_ref().map(|(t, _, _)| t.clone()).unwrap_or_else(|| {
                    std::path::Path::new(&it.caminho)
                        .file_stem()
                        .map(|x| x.to_string_lossy().to_string())
                        .unwrap_or_else(|| it.caminho.clone())
                }),
                match &saida {
                    Some((_, a, _)) if !a.is_empty() => trf!("{a0} · não encontrada na coleção", a0 = a),
                    _ => tr!("Não encontrada na coleção").to_owned(),
                },
                saida
                    .as_ref()
                    .map(|(_, _, al)| al.clone())
                    .filter(|al| !al.is_empty())
                    .unwrap_or_else(|| it.caminho.clone()),
                None,
                0,
                0,
            ),
        };
        let presente = faixa.is_some();
        // entrou no lugar de uma que sumiu (dá para desfazer pelo menu)
        let trocada_de = self
            .listas
            .trocas
            .iter()
            .find(|t| t.para == it.caminho)
            .map(|t| t.de.rsplit(['/', '\\']).next().unwrap_or(&t.de).to_owned());
        let num: AnyElement = if tocando {
            ico("audio-lines", 15.0, v.ac()).into_any_element()
        } else if h > 0.5 && presente {
            ico("play", 14.0, v.texto()).into_any_element()
        } else if !presente {
            ico("file-question", 14.0, crate::acesso_ui::tom(t().tom_aviso)).into_any_element()
        } else {
            tipo(div(), t().tipo.caption)
                .font_features(tnum())
                .text_color(if esta { v.ac() } else { v.tenue() })
                .child(formatar_num(pos as u64 + 1))
                .into_any_element()
        };
        let capa = self.capa_grade_el(capa_h.as_deref(), 36.0, t().raio.small, v, cx);
        let estrelas: AnyElement = if presente {
            let caminhos = Rc::new(vec![it.caminho.clone()]);
            self.estrelas_el(
                SharedString::from(format!("pl_est{pos}")),
                caminhos,
                nota,
                13.0,
                0.35 * revelar(h),
                v,
                cx,
            )
            .w(px(98.0))
            .into_any_element()
        } else {
            div().w(px(98.0)).into_any_element()
        };
        let remover: AnyElement = if inteligente {
            div().into_any_element()
        } else {
            div()
                .id(("pl_x", pos))
                .size(px(28.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .opacity(revelar(h))
                .hover(|s| s.bg(hsla(com_alfa(v.p.text, 0.10))))
                .cursor_pointer()
                .child(ico("x", 14.0, v.fraco()))
                .tooltip(|w, cx| Tooltip::new(tr!("Tirar da playlist")).build(w, cx))
                .botao_a11y(tr!("Tirar da playlist"))
                .on_click(cx.listener(move |me, _, w, cx| {
                    cx.stop_propagation();
                    me.executar(&l(AcaoLista::RemoverPosicoes(vec![pos])), w, cx);
                }))
                .into_any_element()
        };
        let mut linha = div()
            .id(("pl_linha", pos))
            .w_full()
            .h(px(LINHA_PLAYLIST))
            .px(px(12.0))
            .rounded(px(t().raio.small + 2.0))
            .bg(if esta {
                v.ac_a(0.10 + 0.04 * h)
            } else {
                hsla(com_alfa(v.p.text, 0.05 * h))
            })
            .flex()
            .items_center()
            .gap(px(14.0))
            .cursor_pointer();
        if !inteligente {
            linha = linha.child(div().w(px(14.0)).opacity(0.25 + 0.75 * h).child(ico(
                "grip-vertical",
                14.0,
                v.tenue(),
            )));
        }
        linha = linha
            .child(
                // um clique no número (que vira ▶ no hover) toca dali, como na tabela de faixas
                div()
                    .id(("pl_num", pos))
                    .w(px(28.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .botao_a11y(tr!("Tocar"))
                    .child(num)
                    .on_click(cx.listener(move |me, _, w, cx| {
                        cx.stop_propagation();
                        if presente {
                            me.executar(
                                &l(AcaoLista::Tocar {
                                    aleatorio: false,
                                    inicio: pos,
                                }),
                                w,
                                cx,
                            );
                        }
                    })),
            )
            .child(div().opacity(if presente { 1.0 } else { 0.45 }).child(capa))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .opacity(if presente { 1.0 } else { 0.6 })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .truncate()
                                    .font_weight(peso(if esta { 600.0 } else { 500.0 }))
                                    .text_color(if esta { v.ac() } else { v.texto() })
                                    .child(titulo.clone()),
                            )
                            .when_some(trocada_de, |d, de| {
                                let dica = trf!("Substituta de “{a0}”", a0 = de);
                                d.child(
                                    div()
                                        .id(("pl_trocada", pos))
                                        .flex_none()
                                        .child(ico("arrow-right-left", 12.0, crate::acesso_ui::tom(t().tom_ok)))
                                        .tooltip(move |w, cx| Tooltip::new(dica.clone()).build(w, cx)),
                                )
                            }),
                    )
                    .child(
                        self.celula_link(
                            ("pl_art", pos),
                            artista,
                            if presente {
                                v.fraco()
                            } else {
                                crate::acesso_ui::tom(t().tom_aviso)
                            },
                            ir_artista,
                            v,
                            cx,
                        )
                        .text_size(px(t().tipo.caption.tamanho)),
                    ),
            )
            .child(
                self.celula_link(("pl_alb", pos), album, v.fraco(), ir_album, v, cx)
                    .opacity(if presente { 1.0 } else { 0.6 }),
            )
            .child(estrelas)
            .child(
                tipo(div(), t().tipo.callout)
                    .w(px(56.0))
                    .flex()
                    .justify_end()
                    .font_features(tnum())
                    .text_color(v.fraco())
                    .child(if dur > 0 {
                        tempo(dur as f64 / 1000.0)
                    } else {
                        String::new()
                    }),
            )
            .child(remover)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("hpl{pos}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, e: &ClickEvent, w, cx| {
                // dois cliques tocam a partir daqui (como na tabela de faixas)
                if e.click_count() >= 2 && presente {
                    me.executar(
                        &l(AcaoLista::Tocar {
                            aleatorio: false,
                            inicio: pos,
                        }),
                        w,
                        cx,
                    );
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let fi = it.fi;
                    let caminho = it.caminho.clone();
                    move |me, e: &MouseDownEvent, _, cx| {
                        let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
                        match fi {
                            Some(fi) => {
                                me.menu_da_faixa(fi, Vec::new(), x, y);
                                if let Some(m) = me.menu.as_mut() {
                                    m.posicoes = if inteligente { Vec::new() } else { vec![pos] };
                                }
                            }
                            None if !inteligente => {
                                let Some(id) = me.listas.sel else { return };
                                let itens = vec![
                                    ItemSuspenso::novo(
                                        "search",
                                        tr!("Procurar substituta"),
                                        l(AcaoLista::ProcurarSubstitutas(id, Some(vec![caminho.clone()]))),
                                    ),
                                    ItemSuspenso::novo(
                                        "replace-all",
                                        tr!("Procurar substitutas para todas"),
                                        l(AcaoLista::ProcurarSubstitutas(id, None)),
                                    ),
                                    ItemSuspenso::novo(
                                        "circle-minus",
                                        tr!("Tirar desta playlist"),
                                        l(AcaoLista::RemoverPosicoes(vec![pos])),
                                    )
                                    .separado(),
                                    ItemSuspenso::novo(
                                        "file-question",
                                        tr!("Tirar todas as não encontradas"),
                                        l(AcaoLista::TirarFaltando),
                                    ),
                                ];
                                me.abrir_suspenso(itens, x, y, 280.0);
                            }
                            None => {}
                        }
                        cx.notify();
                    }
                }),
            );
        if !inteligente {
            let arrasto = ArrastoLista {
                de: pos,
                titulo,
                fundo: hsla(v.acento),
                texto: V::h(v.sobre_ui),
            };
            let borda = v.ac();
            linha = linha
                .on_drag(arrasto, |d, _, _, cx| cx.new(|_| d.clone()))
                .drag_over::<ArrastoLista>(move |s, _, _, _| s.border_t_2().border_color(borda))
                .on_drop(cx.listener(move |me, d: &ArrastoLista, w, cx| {
                    me.executar(&l(AcaoLista::Mover { de: d.de, para: pos }), w, cx);
                }));
        }
        linha
    }

    // ------------------------------------------------------------------ menu suspenso

    // ------------------------------------------------------------------ diálogos

    /// Ficha que abre um seletor (campo, operador, ordem, medida).
    /// R7.9: as fichas de filtro da lista inteligente aberta (Todas, os artistas e gêneros que mais
    /// aparecem) e, com um filtro ligado, o botão que vira o filtro numa playlist dinâmica nova.
    fn fichas_filtro(&mut self, v: &V, cx: &mut Context<Self>) -> Option<Div> {
        if self.listas.facetas.is_empty() {
            return None;
        }
        let atual = self.listas.filtro.clone();
        type Opcao = (Option<(Campo, String)>, String, Option<&'static str>);
        let mut opcoes: Vec<Opcao> = vec![(None, tr!("Todas").into(), None)];
        for (campo, valor, _) in self.listas.facetas.clone() {
            let ic = if campo == Campo::Genero { "tag" } else { "mic-vocal" };
            opcoes.push((Some((campo, valor.clone())), valor, Some(ic)));
        }
        let mut linha = div().flex().items_center().flex_wrap().gap(px(8.0)).pb(px(14.0));
        for (i, (f, rotulo, ic)) in opcoes.into_iter().enumerate() {
            let sel = f == atual;
            let chave = format!("h_pl_filtro_{i}");
            let h = self.v(&chave, 0.0);
            let (fundo, texto) = if sel {
                (hsla(self.acento()), V::h(cor::sobre_ui(self.acento())))
            } else {
                (hsla(cor::misturar(v.p.surface_raised, v.acento, 0.10 * h)), v.texto())
            };
            let mut d = tipo(div(), t().tipo.callout)
                .id(("pl_filtro", i))
                .h(px(32.0))
                .px(px(14.0))
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(6.0))
                .bg(fundo)
                .text_color(texto)
                .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                .cursor_pointer();
            if let Some(ic) = ic {
                d = d.child(ico(ic, 13.0, texto));
            }
            linha = linha.child(
                d.child(div().max_w(px(180.0)).truncate().child(rotulo))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        // clicar na ficha ligada desliga
                        let novo = if me.listas.filtro == f { None } else { f.clone() };
                        me.executar(&l(AcaoLista::Filtrar(novo)), w, cx);
                    })),
            );
        }
        if atual.is_some() {
            linha = linha.child(div().w(px(6.0))).child(
                self.botao(
                    "pl_dinamica",
                    Some("list-plus"),
                    tr!("Nova lista inteligente"),
                    false,
                    v,
                    cx,
                    l(AcaoLista::Dinamica),
                )
                .tooltip(|w, cx| {
                    Tooltip::new(tr!("Uma lista inteligente nova: estas regras mais o filtro")).build(w, cx)
                })
                .botao_a11y(tr!("Uma lista inteligente nova: estas regras mais o filtro")),
            );
        }
        Some(linha)
    }

    fn ficha(
        &mut self,
        id: SharedString,
        texto: String,
        largura: f32,
        v: &V,
        cx: &mut Context<Self>,
        itens: impl Fn(&Casca) -> Vec<ItemSuspenso> + 'static,
    ) -> Stateful<Div> {
        let chave = format!("h_{id}");
        let h = self.v(&chave, 0.0);
        tipo(div(), t().tipo.callout)
            .id(id)
            .w(px(largura))
            .flex_none()
            .h(px(36.0))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.07 * h)))
            .border_1()
            .border_color(hsla(cor::misturar(v.p.outline, v.acento, 0.4 * h)))
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .child(div().flex_1().min_w_0().truncate().child(texto))
            .child(ico("chevron-down", 14.0, v.tenue()))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, e: &gpui_kit::ClickEvent, _, cx| {
                cx.stop_propagation();
                let v = itens(me);
                me.abrir_suspenso(
                    v,
                    f32::from(e.position().x) - 16.0,
                    f32::from(e.position().y) + 16.0,
                    largura.max(200.0),
                );
                cx.notify();
            }))
    }

    pub(crate) fn dialogo_nome(&mut self, titulo: &str, botao: &str, v: &V, cx: &mut Context<Self>) -> Div {
        let campo = self.campo(&self.playlists.nome.clone(), None, v);
        let rodape = self.rodape(botao, Estilo::Primario, false, v, cx);
        let mut d = div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).pb(px(14.0)).child(titulo.to_owned()))
            .child(div().flex().child(campo));
        if let Some(e) = self.linha_erro() {
            d = d.child(e);
        }
        d.child(rodape)
    }

    pub(crate) fn dialogo_faltando(
        &mut self,
        nome: &str,
        achadas: usize,
        faltando: &[String],
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let ok = self.botao_dialogo(
            "dlg_ok",
            tr!("Entendi"),
            Estilo::Primario,
            v,
            cx,
            l(AcaoLista::Confirmar),
        );
        let mut lista = div()
            .id("faltando_lista")
            .max_h(px(260.0))
            .overflow_y_scroll()
            .mt(px(14.0))
            .p(px(8.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .flex_col();
        for (i, f) in faltando.iter().enumerate() {
            lista = lista.child(
                tipo(div(), t().tipo.callout)
                    .id(("faltando", i))
                    .h(px(28.0))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_color(v.fraco())
                    .child(ico("file-question", 13.0, crate::acesso_ui::tom(t().tom_aviso)))
                    .child(div().flex_1().min_w_0().truncate().child(f.clone())),
            );
        }
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).child(trf!("“{nome}” importada", nome = nome)))
            .child(tipo(div(), t().tipo.body).pt(px(6.0)).text_color(v.fraco()).child(trf!(
                "{a0} {a1} na coleção. {a2} não: a playlist foi criada sem elas.",
                a0 = plural(achadas, tr!("faixa"), tr!("faixas")),
                a1 = if achadas == 1 { "achada" } else { "achadas" },
                a2 = plural(faltando.len(), tr!("faixa"), tr!("faixas"))
            )))
            .child(lista)
            .child(div().mt(px(20.0)).flex().justify_end().child(ok))
    }

    /// Selos do cabeçalho da playlist: procurando substitutas, as que pedem escolha e as trocas que dá para
    /// desfazer (o clique abre "Desfazer todas" e "Manter").
    fn selos_substitutas(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let sel = self.listas.sel;
        let selo = |id: &'static str, icone: &'static str, texto: String, cor: crate::cor::Cor, h: f32| {
            tipo(div(), t().tipo.callout)
                .id(id)
                .px(px(8.0))
                .h(px(24.0))
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(6.0))
                .max_w_full()
                .min_w_0()
                .bg(hsla(com_alfa(cor, 0.12 + 0.08 * h)))
                .text_color(crate::acesso_ui::tom(cor))
                .child(ico(icone, 13.0, crate::acesso_ui::tom(cor)))
                .child(div().min_w_0().truncate().child(texto))
        };
        if sel.is_some() && self.listas.procurando == sel {
            out.push(
                selo(
                    "pl_procurando",
                    "search",
                    tr!("Procurando substitutas…").to_owned(),
                    v.acento,
                    0.0,
                )
                .into_any_element(),
            );
        }
        let n = self.listas.escolher.len();
        if n > 0 {
            let h = self.v("h_escolher", 0.0);
            let texto = if n == 1 {
                tr!("1 substituta para escolher").to_owned()
            } else {
                trf!("{a0} substitutas para escolher", a0 = formatar_num(n as u64))
            };
            out.push(
                selo("pl_escolher", "list-checks", texto.clone(), t().tom_aviso, h)
                    .cursor_pointer()
                    .botao_a11y(texto)
                    .on_hover(cx.listener(|me, e: &bool, _, cx| {
                        me.alvo("h_escolher", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(|me, _, w, cx| me.executar(&l(AcaoLista::AbrirEscolhas), w, cx)))
                    .into_any_element(),
            );
        }
        let trocas = self.listas.trocas.clone();
        if !trocas.is_empty() {
            let h = self.v("h_trocas", 0.0);
            let texto = if trocas.len() == 1 {
                tr!("1 substituta · desfazer").to_owned()
            } else {
                trf!("{a0} substitutas · desfazer", a0 = formatar_num(trocas.len() as u64))
            };
            let ids: Vec<i64> = trocas.iter().map(|t| t.id).collect();
            out.push(
                selo("pl_trocas", "arrow-right-left", texto.clone(), t().tom_ok, h)
                    .cursor_pointer()
                    .tooltip(|w, cx| {
                        Tooltip::new(tr!("Faixas que sumiram e voltaram por outra cópia da mesma música")).build(w, cx)
                    })
                    .botao_a11y(texto)
                    .on_hover(cx.listener(|me, e: &bool, _, cx| {
                        me.alvo("h_trocas", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, e: &ClickEvent, _, cx| {
                        let p = e.position();
                        let itens = vec![
                            ItemSuspenso::novo(
                                "undo-2",
                                tr!("Desfazer todas as trocas"),
                                l(AcaoLista::DesfazerTrocas(ids.clone())),
                            ),
                            ItemSuspenso::novo("check", tr!("Manter as trocas"), l(AcaoLista::ManterTrocas)),
                        ];
                        me.abrir_suspenso(itens, f32::from(p.x), f32::from(p.y) + 8.0, 240.0);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        out
    }

    /// As faixas que sumiram e têm mais de uma cópia possível na coleção: a pessoa escolhe qual entra no
    /// lugar, ou deixa como está. Nenhum arquivo é copiado nem alterado.
    pub(crate) fn dialogo_substitutas(&mut self, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        use core_store::substitutas::Par;
        let Some(Dialogo::Substitutas(itens)) = self.dialogos.dialogo.as_ref() else {
            return div();
        };
        let itens = itens.clone();
        let escolhidas = itens.iter().filter(|(_, j)| j.is_some()).count();
        let mut lista = div()
            .id("substitutas_lista")
            .max_h(px((altura - 320.0).clamp(160.0, 460.0)))
            .overflow_y_scroll()
            .mt(px(14.0))
            .p(px(8.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .flex_col()
            .gap(px(10.0));
        for (i, (f, escolha)) in itens.iter().enumerate() {
            let Par::Varias(opcoes) = &f.par else { continue };
            let arquivo = f.de.rsplit(['/', '\\']).next().unwrap_or(&f.de).to_owned();
            let mut bloco =
                div().flex_none().flex().flex_col().gap(px(2.0)).child(
                    div()
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(ico("file-question", 14.0, crate::acesso_ui::tom(t().tom_aviso)))
                        .child(tipo(div(), t().tipo.callout).flex_1().min_w_0().truncate().child(
                            if f.artista.is_empty() {
                                f.titulo.clone()
                            } else {
                                format!("{} · {}", f.titulo, f.artista)
                            },
                        ))
                        .child(
                            tipo(div(), t().tipo.caption)
                                .flex_none()
                                .max_w(px(220.0))
                                .truncate()
                                .text_color(v.tenue())
                                .child(arquivo),
                        ),
                );
            let mut linhas: Vec<(Option<usize>, String, String)> = opcoes
                .iter()
                .enumerate()
                .map(|(j, o)| {
                    let qual =
                        core_library::colecao::qualidade(&o.formato, o.bits as u32, o.taxa as u32, o.kbps as u32);
                    (
                        Some(j),
                        format!(
                            "{} · {}",
                            o.artista,
                            if o.album.is_empty() { &o.titulo } else { &o.album }
                        ),
                        format!("{qual} · {}", tempo(o.duracao_ms as f64 / 1000.0)),
                    )
                })
                .collect();
            linhas.push((None, tr!("Deixar como está").to_owned(), String::new()));
            for (j, rotulo, detalhe) in linhas {
                let marcada = *escolha == j;
                let h_chave = format!("h_subst{i}_{}", j.map_or(-1, |j| j as i64));
                let h = self.v(&h_chave, 0.0);
                let cor = if marcada { v.ac() } else { v.tenue() };
                bloco =
                    bloco.child(
                        div()
                            .id(SharedString::from(format!("subst_{i}_{}", j.map_or(-1, |j| j as i64))))
                            .com_papel(Role::RadioButton, rotulo.clone())
                            .when(marcada, |d| d.aria_toggled(Toggled::True))
                            .flex_none()
                            .ml(px(14.0))
                            .px(px(8.0))
                            .py(px(5.0))
                            .rounded(px(t().raio.small))
                            .bg(v.ac_a(0.06 * h))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .cursor_pointer()
                            .child(ico(if marcada { "circle-dot" } else { "circle" }, 15.0, cor))
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(rotulo),
                            )
                            .when(!detalhe.is_empty(), |d| {
                                d.child(
                                    tipo(div(), t().tipo.caption)
                                        .flex_none()
                                        .font_features(tnum())
                                        .text_color(v.fraco())
                                        .child(detalhe),
                                )
                            })
                            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                                me.alvo(&h_chave, "snappy", if *e { 1.0 } else { 0.0 });
                                cx.notify();
                            }))
                            .on_click(cx.listener(move |me, _, w, cx| {
                                me.executar(&l(AcaoLista::EscolherSubstituta(i, j)), w, cx)
                            })),
                    );
            }
            lista = lista.child(bloco);
        }
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            v,
            cx,
            l(AcaoLista::Fechar),
        );
        let ok = self.botao_dialogo(
            "dlg_ok",
            &trf!("Trocar {n}", n = escolhidas),
            Estilo::Primario,
            v,
            cx,
            l(AcaoLista::Confirmar),
        );
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).child(tr!("Escolha as substitutas")))
            .child(tipo(div(), t().tipo.body).pt(px(6.0)).text_color(v.fraco()).child(tr!(
                "Há mais de uma cópia que pode ser a mesma música. Escolha a que entra no lugar; nenhum arquivo é copiado nem alterado, e cada troca pode ser desfeita."
            )))
            .child(lista)
            .child(
                div()
                    .mt(px(20.0))
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(10.0))
                    .child(cancelar)
                    .child(ok),
            )
    }

    /// "Álbuns que faltam de X": a discografia de estúdio (MusicBrainz) sem o que a coleção tem; cada
    /// linha pede o álbum à esteira.
    pub(crate) fn dialogo_faltam(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let Some(Dialogo::Faltam {
            artista,
            lista,
            pedidos,
        }) = self.dialogos.dialogo.as_ref()
        else {
            return div();
        };
        let (artista, lista, pedidos) = (artista.clone(), lista.clone(), pedidos.clone());
        let fechar = self.botao_dialogo(
            "dlg_ok",
            tr!("Fechar"),
            Estilo::Secundario,
            v,
            cx,
            l(AcaoLista::Confirmar),
        );
        let pronta = self.motor.esteira_ligada() && self.slsk.conectado();
        let (texto, corpo): (String, AnyElement) = match lista {
            None => (
                tr!("Consultando o MusicBrainz…").into(),
                div()
                    .mt(px(14.0))
                    .h(px(120.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico("disc-3", 28.0, v.tenue()))
                    .into_any_element(),
            ),
            Some(Err(e)) => (
                trf!("O MusicBrainz não respondeu: {e}", e = e),
                div().into_any_element(),
            ),
            Some(Ok(albuns)) if albuns.is_empty() => (
                trf!(
                    "A coleção já tem todos os álbuns de estúdio de {artista} (pelo MusicBrainz).",
                    artista = artista
                ),
                div().into_any_element(),
            ),
            Some(Ok(albuns)) => {
                let mut caixa = div()
                    .id("faltam_lista")
                    .max_h(px(320.0))
                    .overflow_y_scroll()
                    .mt(px(14.0))
                    .p(px(6.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(v.p.surface_raised))
                    .border_1()
                    .border_color(v.borda())
                    .flex()
                    .flex_col()
                    .gap(px(2.0));
                for (i, a) in albuns.iter().enumerate() {
                    let pedido = pedidos.contains(&i);
                    let chave = format!("h_faltam{i}");
                    let h = self.v(&chave, 0.0);
                    let (icone, rotulo) = if pedido {
                        ("check", tr!("Pedido"))
                    } else if pronta {
                        ("download", tr!("Pedir"))
                    } else {
                        ("search", tr!("Buscar"))
                    };
                    let botao = tipo(div(), t().tipo.caption)
                        .px(px(10.0))
                        .h(px(26.0))
                        .rounded(px(t().raio.small))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .font_weight(peso(600.0))
                        .text_color(if pedido { v.tenue() } else { v.ac() })
                        .bg(v.ac_a(if pedido { 0.0 } else { 0.08 + 0.10 * h }))
                        .child(ico(icone, 13.0, if pedido { v.tenue() } else { v.ac() }))
                        .child(rotulo);
                    caixa = caixa.child(
                        tipo(div(), t().tipo.callout)
                            .id(("faltam", i))
                            .h(px(36.0))
                            .px(px(8.0))
                            .rounded(px(t().raio.small))
                            .bg(v.ac_a(0.05 * h))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .when(!pedido, |d| d.cursor_pointer())
                            .child(
                                div()
                                    .w(px(40.0))
                                    .text_color(v.tenue())
                                    .child(a.ano.map(|x| x.to_string()).unwrap_or_default()),
                            )
                            .child(div().flex_1().min_w_0().truncate().child(a.titulo.clone()))
                            .child(botao)
                            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                                me.alvo(&format!("h_faltam{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                                cx.notify();
                            }))
                            .when(!pedido, |d| {
                                d.on_click(cx.listener(move |me, _, w, cx| {
                                    me.executar(&l(AcaoLista::PedirQueFalta(i)), w, cx);
                                }))
                            }),
                    );
                }
                let n = albuns.len();
                (
                    format!(
                        "{} de estúdio que a coleção não tem. {}",
                        plural(n, tr!("álbum"), tr!("álbuns")),
                        if pronta {
                            tr!(
                                "Pedir manda à Esteira: ela procura nos seus plugins e no Soulseek, baixa e põe na coleção."
                            )
                        } else {
                            tr!("A esteira está desligada ou o Soulseek desconectado: Buscar abre a busca do Soulseek.")
                        }
                    ),
                    caixa.into_any_element(),
                )
            }
        };
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).child(trf!("Álbuns que faltam de {artista}", artista = artista)))
            .child(
                tipo(div(), t().tipo.body)
                    .pt(px(6.0))
                    .text_color(v.fraco())
                    .child(texto),
            )
            .child(corpo)
            .child(div().mt(px(20.0)).flex().justify_end().child(fechar))
    }

    pub(crate) fn dialogo_regras(&mut self, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        let Some(Dialogo::Regras(ed)) = self.dialogos.dialogo.as_ref() else {
            return div();
        };
        let regras = Self::regras_do_editor(ed, cx);
        let editando = ed.id.is_some();
        let valores = ed.valores.clone();
        let limite_ent = ed.limite.clone();
        // prévia ao vivo: quantas faixas e quanto tempo, refeita só quando as regras mudam
        let json = regras.para_json();
        let previa = match &ed.previa {
            Some((j, n, d)) if *j == json => Some((*n, *d)),
            _ => None,
        };
        let previa = previa.unwrap_or_else(|| {
            let (n, d) = self.colecao.as_ref().map_or((0, 0), |c| {
                let ix = core_library::inteligente::avaliar(
                    &regras,
                    &c.faixas,
                    crate::telas::playlists::agora_s(),
                    self.listas.semente,
                );
                (ix.len(), ix.iter().map(|&i| c.faixas[i].duracao_ms).sum())
            });
            if let Some(Dialogo::Regras(ed)) = self.dialogos.dialogo.as_mut() {
                ed.previa = Some((json.clone(), n, d));
            }
            (n, d)
        });

        let nome = self.campo(&self.playlists.nome.clone(), None, v);
        let todas = regras.todas;
        let seg = {
            let mut s = div()
                .flex()
                .p(px(3.0))
                .rounded(px(t().raio.medium))
                .bg(hsla(v.p.surface_raised))
                .border_1()
                .border_color(v.borda());
            for (i, (val, rot)) in [(true, "todas"), (false, tr!("qualquer uma"))].into_iter().enumerate() {
                let sel = val == todas;
                s = s.child(
                    tipo(div(), t().tipo.callout)
                        .id(("rg_todas", i))
                        .h(px(28.0))
                        .px(px(12.0))
                        .rounded(px(t().raio.small + 1.0))
                        .flex()
                        .items_center()
                        .bg(if sel { v.sup() } else { gpui_kit::transparent_black() })
                        .when(sel, |d| d.shadow(sombra(2, self.escuro())))
                        .text_color(if sel { v.texto() } else { v.fraco() })
                        .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                        .cursor_pointer()
                        .child(rot)
                        .on_click(cx.listener(move |me, _, w, cx| {
                            me.executar(&l(AcaoLista::Regra(EdicaoRegra::Todas(val))), w, cx)
                        })),
                );
            }
            s
        };
        let mut linhas = div().flex().flex_col().gap(px(8.0));
        for (i, r) in regras.regras.iter().enumerate() {
            let campo_atual = r.campo;
            let op_atual = r.op;
            let ficha_campo = self.ficha(
                SharedString::from(format!("rg_campo{i}")),
                r.campo.nome().to_owned(),
                190.0,
                v,
                cx,
                move |_| {
                    Campo::TODOS
                        .into_iter()
                        .map(|c| {
                            ItemSuspenso::novo("list-filter", c.nome(), l(AcaoLista::Regra(EdicaoRegra::Campo(i, c))))
                                .marcado(c == campo_atual)
                        })
                        .collect()
                },
            );
            let ficha_op = self.ficha(
                SharedString::from(format!("rg_op{i}")),
                r.op.nome().to_owned(),
                170.0,
                v,
                cx,
                move |_| {
                    campo_atual
                        .operadores()
                        .iter()
                        .map(|o| {
                            ItemSuspenso::novo("chevron-right", o.nome(), l(AcaoLista::Regra(EdicaoRegra::Op(i, *o))))
                                .marcado(*o == op_atual)
                        })
                        .collect()
                },
            );
            let valor: AnyElement = if r.campo.tipo() == TipoCampo::SimNao {
                let sim = r.valor.trim().eq_ignore_ascii_case("sim");
                let mut s = div().flex_1().flex().gap(px(6.0));
                for (j, (val, rot)) in [(true, tr!("Sim")), (false, tr!("Não"))].into_iter().enumerate() {
                    let sel = val == sim;
                    s = s.child(
                        tipo(div(), t().tipo.callout)
                            .id(SharedString::from(format!("rg_sn{i}_{j}")))
                            .h(px(36.0))
                            .px(px(16.0))
                            .rounded(px(t().raio.medium))
                            .flex()
                            .items_center()
                            .bg(if sel { v.ac_a(0.16) } else { hsla(v.p.surface_raised) })
                            .border_1()
                            .border_color(if sel { v.ac_a(0.5) } else { v.borda() })
                            .text_color(if sel { v.ac() } else { v.fraco() })
                            .font_weight(peso(600.0))
                            .cursor_pointer()
                            .child(rot)
                            .on_click(cx.listener(move |me, _, w, cx| {
                                me.executar(
                                    &l(AcaoLista::Regra(EdicaoRegra::Valor(
                                        i,
                                        if val { "sim" } else { tr!("não") }.into(),
                                    ))),
                                    w,
                                    cx,
                                )
                            })),
                    );
                }
                s.into_any_element()
            } else {
                match valores.get(i) {
                    Some(e) => self.campo(e, None, v).into_any_element(),
                    None => div().flex_1().into_any_element(),
                }
            };
            let sufixo = match r.campo {
                Campo::TocadaEm | Campo::AdicionadaEm => Some("dias"),
                Campo::Duracao => Some("s"),
                Campo::Taxa => Some("kHz"),
                _ => None,
            };
            let h = self.v(&format!("h_rgx{i}"), 0.0);
            let remover = div()
                .id(("rg_x", i))
                .size(px(32.0))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(com_alfa(t().tom_erro, 0.12 * h)))
                .cursor_pointer()
                .child(ico(
                    "x",
                    15.0,
                    if h > 0.5 {
                        crate::acesso_ui::tom(t().tom_erro)
                    } else {
                        v.tenue()
                    },
                ))
                .tooltip(|w, cx| Tooltip::new(tr!("Tirar esta regra")).build(w, cx))
                .botao_a11y(tr!("Tirar esta regra"))
                .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                    me.alvo(&format!("h_rgx{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(
                    cx.listener(move |me, _, w, cx| me.executar(&l(AcaoLista::Regra(EdicaoRegra::Remover(i))), w, cx)),
                );
            let mut linha = div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(ficha_campo)
                .child(ficha_op)
                .child(valor);
            // a unidade tem lugar fixo, para os campos de todas as linhas alinharem
            linha = linha.child(
                tipo(div(), t().tipo.caption)
                    .w(px(30.0))
                    .flex_none()
                    .text_color(v.tenue())
                    .child(sufixo.unwrap_or("")),
            );
            linhas = linhas.child(linha.child(remover));
        }
        let h_add = self.v("h_rg_add", 0.0);
        let adicionar = tipo(div(), t().tipo.callout)
            .id("rg_add")
            .h(px(32.0))
            .px(px(10.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .gap(px(6.0))
            .bg(v.ac_a(0.08 * h_add))
            .text_color(v.ac())
            .font_weight(peso(600.0))
            .cursor_pointer()
            .child(ico("funnel", 15.0, v.ac()))
            .child(tr!("Adicionar regra"))
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_rg_add", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(|me, _, w, cx| me.executar(&l(AcaoLista::Regra(EdicaoRegra::Adicionar)), w, cx)));

        // limite e ordem
        let limitado = regras.limite.is_some();
        let medida = regras.limite.map_or(Medida::Faixas, |x| x.medida);
        let caixa = div()
            .id("rg_limitar")
            .com_papel(Role::CheckBox, tr!("Limitar a"))
            .aria_toggled(if limitado {
                gpui_kit::Toggled::True
            } else {
                gpui_kit::Toggled::False
            })
            .focavel()
            .size(px(20.0))
            .flex_none()
            .rounded(px(5.0))
            .border_1()
            .border_color(if limitado { v.ac() } else { v.borda() })
            .bg(if limitado { v.ac() } else { hsla(v.p.surface_raised) })
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(limitado, |d| d.child(ico("check", 13.0, V::h(v.sobre_ui))))
            .on_click(cx.listener(move |me, _, w, cx| {
                me.executar(&l(AcaoLista::Regra(EdicaoRegra::Limitar(!limitado))), w, cx)
            }));
        let ficha_medida = self.ficha(
            SharedString::from("rg_medida"),
            nome_medida(medida).to_owned(),
            120.0,
            v,
            cx,
            move |_| {
                [Medida::Faixas, Medida::Minutos, Medida::Megabytes]
                    .into_iter()
                    .map(|m| {
                        ItemSuspenso::novo(
                            "chevron-right",
                            nome_medida(m),
                            l(AcaoLista::Regra(EdicaoRegra::Medida(m))),
                        )
                        .marcado(m == medida)
                    })
                    .collect()
            },
        );
        let ordem = regras.ordem;
        let ficha_ordem = self.ficha(
            SharedString::from("rg_ordem"),
            ordem.nome().to_owned(),
            200.0,
            v,
            cx,
            move |_| {
                Ordem::TODAS
                    .into_iter()
                    .map(|o| {
                        ItemSuspenso::novo("arrow-up-down", o.nome(), l(AcaoLista::Regra(EdicaoRegra::Ordem(o))))
                            .marcado(o == ordem)
                    })
                    .collect()
            },
        );
        let desc = regras.decrescente;
        let direcao = self.botao_icone(
            "rg_direcao",
            if desc { "arrow-down" } else { "arrow-up" },
            16.0,
            false,
            if desc { tr!("Decrescente") } else { tr!("Crescente") },
            v,
            cx,
            l(AcaoLista::Regra(EdicaoRegra::Decrescente(!desc))),
        );
        let rotulo = |s: &'static str| tipo(div(), t().tipo.callout).text_color(v.fraco()).child(s);
        let limite = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(caixa)
            .child(rotulo(tr!("Limitar a")))
            .child(
                div()
                    .opacity(if limitado { 1.0 } else { 0.45 })
                    .child(self.campo(&limite_ent, Some(84.0), v)),
            )
            .child(div().opacity(if limitado { 1.0 } else { 0.45 }).child(ficha_medida));
        let mut ordem_l = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(rotulo(tr!("Ordenar por")))
            .child(ficha_ordem);
        if ordem != Ordem::Aleatoria {
            ordem_l = ordem_l.child(direcao);
        }

        // modelos
        let mut modelos = div().flex().flex_wrap().gap(px(6.0));
        for (i, (nome, _)) in Regras::modelos().into_iter().enumerate() {
            let chave = format!("h_rgm{i}");
            let h = self.v(&chave, 0.0);
            modelos = modelos.child(
                tipo(div(), t().tipo.caption)
                    .id(("rg_modelo", i))
                    .h(px(26.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .bg(v.ac_a(0.06 + 0.10 * h))
                    .text_color(if h > 0.5 { v.ac() } else { v.fraco() })
                    .cursor_pointer()
                    .child(ico("sparkles", 12.0, v.ac()))
                    .child(nome)
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&l(AcaoLista::Regra(EdicaoRegra::Modelo(i))), w, cx)
                    })),
            );
        }

        let problema = erro_nas_regras(&regras);
        let previa_el = tipo(div(), t().tipo.callout)
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .h(px(36.0))
            .rounded(px(t().raio.medium))
            .bg(v.ac_a(0.08))
            .text_color(v.ac())
            .font_weight(peso(600.0))
            .child(ico("sparkles", 14.0, v.ac()))
            .child(if problema.is_some() {
                tr!("Complete as regras para ver a prévia").to_owned()
            } else {
                trf!(
                    "Agora: {a0} · {a1}",
                    a0 = plural(previa.0, tr!("faixa"), tr!("faixas")),
                    a1 = duracao_longa(previa.1)
                )
            });

        let rodape = self.rodape(
            if editando { tr!("Salvar") } else { tr!("Criar") },
            Estilo::Primario,
            true,
            v,
            cx,
        );
        let mut corpo = div()
            .id("rg_corpo")
            .max_h(px((altura - 260.0).max(220.0)))
            .min_h_0()
            .flex_shrink(1.0)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(rotulo(tr!("Faixas que casam com")))
                    .child(seg)
                    .child(rotulo(tr!("das regras:"))),
            )
            .child(linhas)
            .child(div().child(adicionar))
            .child(div().h(px(1.0)).bg(hsla(com_alfa(v.p.outline, 0.6))))
            .child(limite)
            .child(ordem_l);
        if !editando {
            corpo = corpo.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        tipo(div(), t().tipo.micro)
                            .text_color(v.tenue())
                            .child(tr!("COMEÇAR DE UM MODELO")),
                    )
                    .child(modelos),
            );
        }
        let mut d = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .pb(px(16.0))
                    .child(ico("sparkles", 20.0, v.ac()))
                    .child(tipo(div(), t().tipo.headline).child(if editando {
                        tr!("Editar lista inteligente")
                    } else {
                        tr!("Nova lista inteligente")
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .pb(px(16.0))
                    .child(rotulo(tr!("Nome")))
                    .child(nome),
            )
            .child(corpo)
            .child(div().pt(px(16.0)).child(previa_el));
        if let Some(e) = self.linha_erro() {
            d = d.child(e);
        }
        d.child(rodape)
    }
}
