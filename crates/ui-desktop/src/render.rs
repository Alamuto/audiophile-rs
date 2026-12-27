//! O desenho da casca. Tudo que se mexe anda por molas (design system, seção 5); cores e medidas vêm
//! dos tokens.

use crate::registro_ui::Ouvir as _;
pub(crate) use std::sync::Arc;
pub(crate) use std::time::Instant;

pub(crate) use core_audio::fila::Repetir;
pub(crate) use core_audio::player::Estado;
pub(crate) use core_audio::saida::TipoAmostra;
pub(crate) use core_model::trava::Trava as _;
pub(crate) use gpui_kit::component::input::Input;
pub(crate) use gpui_kit::component::tooltip::Tooltip;
pub(crate) use gpui_kit::component::{Theme, TitleBar};
pub(crate) use gpui_kit::prelude::*;
pub(crate) use gpui_kit::{
    AnyElement, BoxShadow, Context, Div, FontFeatures, FontWeight, Hsla, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Role, SharedString, Stateful, Toggled, Window, canvas, div, img,
    point, px, relative, svg,
};

pub(crate) use crate::acesso_ui::{alvo, revelar};
pub(crate) use crate::aparencia::ModoTema;
pub(crate) use crate::app::{Acao, Casca, Tela, tempo};
pub(crate) use crate::assets::icone;
pub(crate) use crate::cor::{self, Cor, com_alfa, hsla};
pub(crate) use crate::tokens::{Degrau, Papeis, t};

pub(crate) mod arrastar;
pub(crate) mod atalhos;
pub(crate) mod demo;
pub(crate) mod dialogos;
pub(crate) mod menu_ctx;
pub use crate::telas::colecao::desenho::COLUNAS;
pub(crate) use crate::telas::colecao::filtros::AcaoFacetas;
pub(crate) use crate::telas::servicos::letras_massa::AcaoLetras;
pub(crate) mod topo;
pub use crate::telas::inicio::desenho::Prateleiras;

gpui_kit::actions!(audiophile, [PaletaAcima, PaletaAbaixo, PaletaFechar]);

pub fn atalhos(cx: &mut gpui_kit::App) {
    cx.bind_keys([
        gpui_kit::KeyBinding::new("up", PaletaAcima, Some("Paleta > Input")),
        gpui_kit::KeyBinding::new("down", PaletaAbaixo, Some("Paleta > Input")),
        gpui_kit::KeyBinding::new("escape", PaletaFechar, Some("Paleta > Input")),
    ]);
}

pub(crate) const ALTURA_BARRA: f32 = 88.0;

/// A barra de reprodução cresce com os alvos: os botões e a linha do tempo ficam um em cima do outro.
pub(crate) fn altura_barra() -> f32 {
    ALTURA_BARRA.max(alvo(0.0) * 2.0 + 16.0)
}

/// A faixa de cima (abas e botões da janela), com folga em volta dos alvos.
pub(crate) fn altura_titulo() -> f32 {
    f32::from(gpui_kit::component::TITLE_BAR_HEIGHT).max(alvo(0.0) + 2.0)
}

/// Cores do quadro, já misturadas (tema em transição e acento em mola).
#[derive(Clone, Copy)]
pub struct V {
    pub p: Papeis,
    pub acento: Cor,
    pub sobre: Cor,
    /// para ícones e peças gráficas sobre o acento (3:1)
    pub sobre_ui: Cor,
}

/// O que toda função de desenho precisa: as cores do quadro e o contexto da janela.
///
/// Vai num parâmetro só, o `ds`. As cores se copiam (`let v = ds.v;`) e o resto pede `ds.cx`.
pub(crate) struct Desenho<'a, 'b> {
    pub v: &'a V,
    pub cx: &'a mut Context<'b, Casca>,
}

/// O que uma linha de opção mostra: ícone, título e a explicação embaixo.
pub(crate) struct Rotulo<'a> {
    pub id: &'static str,
    pub icone: &'static str,
    pub titulo: &'a str,
    pub sub: &'a str,
}

impl<'a> Rotulo<'a> {
    pub fn novo(id: &'static str, icone: &'static str, titulo: &'a str, sub: &'a str) -> Self {
        Self { id, icone, titulo, sub }
    }
}

/// O nome de um ícone e o lado dele, em px.
pub(crate) struct Icone<'a>(pub &'a str, pub f32);

/// A grade de cartões de uma página: a largura que ela tem, quantos cabem por linha e a largura de cada um.
#[derive(Clone, Copy)]
pub(crate) struct Grade {
    pub util: f32,
    pub cols: usize,
    pub w: f32,
}

impl V {
    pub(crate) fn h(c: Cor) -> Hsla {
        hsla(c)
    }
    pub(crate) fn bg(&self) -> Hsla {
        hsla(self.p.bg)
    }
    pub(crate) fn sup(&self) -> Hsla {
        hsla(self.p.surface)
    }
    pub(crate) fn texto(&self) -> Hsla {
        hsla(self.p.text)
    }
    pub(crate) fn fraco(&self) -> Hsla {
        hsla(self.p.text_muted)
    }
    pub(crate) fn tenue(&self) -> Hsla {
        hsla(self.p.text_faint)
    }
    pub(crate) fn borda(&self) -> Hsla {
        hsla(self.p.outline)
    }
    pub(crate) fn ac(&self) -> Hsla {
        hsla(self.acento)
    }
    pub(crate) fn ac_a(&self, a: f32) -> Hsla {
        hsla(com_alfa(self.acento, a))
    }
    /// O acento como texto sobre um fundo tingido dele mesmo (`ac_a(a)`): o fundo mais claro come o contraste.
    pub(crate) fn ac_no_tom(&self, a: f32) -> Hsla {
        let c = com_alfa(self.acento, a);
        let sobre = |f: Cor| std::array::from_fn(|i| if i == 3 { 1.0 } else { c[i] * a + f[i] * (1.0 - a) });
        let mut t = self.acento;
        for f in [self.p.surface, self.p.surface_raised, self.p.surface_overlay] {
            t = cor::legivel(t, sobre(f), 4.6);
        }
        hsla(t)
    }
    /// O texto de uma ficha que liga e desliga: do apagado ao acento, legível no fundo dela.
    pub(crate) fn tinta_ficha(&self, fundo: Cor, k: f32) -> Hsla {
        hsla(cor::legivel(
            cor::misturar(self.p.text_muted, self.acento, k),
            fundo,
            4.6,
        ))
    }
}

/// Peso dos tokens no peso que existe: a Figtree vai embutida em 400, 500, 600 e 700.
pub(crate) fn peso(w: f32) -> FontWeight {
    FontWeight(match w {
        w if w < 450.0 => 400.0,
        w if w < 550.0 => 500.0,
        w if w < 650.0 => 600.0,
        _ => 700.0,
    })
}

pub(crate) fn tipo(d: Div, g: Degrau) -> Div {
    d.text_size(px(g.tamanho))
        .line_height(px(g.linha))
        .font_weight(peso(g.peso))
}

/// Algum campo de texto tem o foco? Aí as teclas soltas, como Espaço, são texto, não atalho.
/// Um campo de texto tem o foco (o contexto "Input" está no caminho do foco). Um botão com o foco do
/// Tab não conta: as teclas do app continuam valendo, e Espaço ou Enter ficam com o botão.
pub(crate) fn digitando_agora(me: &Casca, w: &Window, _cx: &gpui_kit::App) -> bool {
    w.focused(_cx).is_some_and(|f| f != me.foco) && w.context_stack().iter().any(|c| c.contains("Input"))
}

/// Um botão (não a raiz nem um campo) tem o foco, levado pelo Tab.
pub(crate) fn botao_com_foco(me: &Casca, w: &Window, cx: &gpui_kit::App) -> bool {
    w.focused(cx).is_some_and(|f| f != me.foco) && !digitando_agora(me, w, cx)
}

/// O contexto de teclado dos links das linhas (artista, álbum): com um deles em foco não se está digitando.
pub(crate) const CONTEXTO_LINK: &str = "Link";

pub(crate) fn tnum() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// Segundos desde que a interface abriu (animações contínuas: carregando).
pub(crate) fn segundos_desde_inicio() -> f32 {
    use std::sync::OnceLock;
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f32()
}

/// Respiração lenta, de 0 a 1.
pub(crate) fn pulso_lento() -> f32 {
    0.5 + 0.5 * (segundos_desde_inicio() * 2.2).sin()
}

pub(crate) fn ico(nome: &str, tamanho: f32, cor: Hsla) -> gpui_kit::Svg {
    svg().path(icone(nome)).size(px(tamanho)).flex_none().text_color(cor)
}

/// Sombra em camadas do token `e1`..`e4` (curta e nítida + longa e difusa).
pub(crate) fn sombra(nivel: usize, escuro: bool) -> Vec<BoxShadow> {
    let camadas: &[(f32, f32, f32)] = match nivel {
        1 => &[(0.0, 1.0, 0.10), (0.0, 1.0, 0.06)],
        2 => &[(0.0, 2.0, 0.10), (0.0, 6.0, 0.08)],
        3 => &[(0.0, 4.0, 0.12), (0.0, 16.0, 0.10)],
        _ => &[(0.0, 8.0, 0.14), (0.0, 32.0, 0.14)],
    };
    let k = if escuro { 2.2 } else { 1.0 };
    camadas
        .iter()
        .map(|(_, b, a)| {
            BoxShadow::new(px(0.0), px(b / 2.0), hsla([0.0, 0.0, 0.0, (a * k).min(0.6)])).blur_radius(px(*b))
        })
        .collect()
}

pub(crate) fn suave(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Casca {
    pub(crate) fn v_quadro(&self) -> V {
        let p = self.papeis();
        let acento = self.acento();
        V {
            p,
            acento,
            sobre: cor::sobre(acento),
            sobre_ui: cor::sobre_ui(acento),
        }
    }

    pub(crate) fn escuro(&self) -> bool {
        cor::luminancia(self.papeis().bg) < 0.2
    }

    /// Os componentes do `gpui-component` (campo de texto, dica) seguem as nossas cores.
    pub(crate) fn tema_dos_componentes(&self, ds: &mut Desenho) {
        let v = ds.v;
        let th = Theme::global_mut(ds.cx);
        let c = &mut th.colors;
        c.background = v.sup();
        c.foreground = v.texto();
        c.border = v.borda();
        c.input = v.borda();
        c.ring = v.ac();
        c.caret = v.ac();
        c.selection = v.ac_a(0.30);
        c.primary = v.ac();
        c.primary_foreground = V::h(v.sobre);
        c.popover = hsla(v.p.surface_overlay);
        c.popover_foreground = v.texto();
        c.muted = hsla(v.p.surface_raised);
        c.muted_foreground = v.fraco();
        c.accent = v.ac_a(0.10);
        c.accent_foreground = v.texto();
        c.title_bar = v.bg();
        c.title_bar_border = hsla(com_alfa(v.p.outline, 0.0));
        c.scrollbar_thumb = hsla(com_alfa(v.p.text_faint, 0.5));
        c.scrollbar_thumb_hover = v.tenue();
        // os componentes desenham pelos tokens (dica, campo, realce de lista): sem isto ficavam com as
        // cores do tema claro de fábrica, e o texto claro sobre fundo claro não se lia
        th.tokens = th.colors.into();
        th.font_family = t().tipo.familia.clone().into();
    }

    // ------------------------------------------------------------------ peças reutilizáveis

    /// Botão redondo com ícone: camada de hover 8%, pressão 14% e escala 0,92 (molas `snappy`).
    pub(crate) fn botao_icone(
        &mut self,
        id: &'static str,
        Icone(nome, tamanho): Icone,
        ativo: bool,
        dica: &'static str,
        ds: &mut Desenho,
        acao: Acao,
    ) -> Stateful<Div> {
        let v = ds.v;
        let h = self.v(&format!("h_{id}"), 0.0);
        let pr = self.v(&format!("p_{id}"), 1.0);
        let cor_ico = if ativo { v.ac() } else { v.fraco() };
        let lado = tamanho + 16.0;
        div()
            .id(id)
            .size(px(lado))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(v.ac_a(0.08 * h + 0.06 * (1.0 - pr) / 0.08))
            .cursor_pointer()
            .child(ico(nome, tamanho * pr, cor_ico))
            .when(ativo, |d| {
                d.relative().child(
                    div()
                        .absolute()
                        .bottom(px(2.0))
                        .left(px(lado / 2.0 - 2.0))
                        .size(px(4.0))
                        .rounded_full()
                        .bg(v.ac()),
                )
            })
            .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
            .botao_a11y(dica)
            .when(ativo, |d| d.aria_toggled(Toggled::True))
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                ds.cx.ouvir(move |me, _, _, cx| {
                    me.alvo(&format!("p_{id}"), "snappy", 0.92);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                ds.cx.ouvir(move |me, _, _, cx| {
                    me.alvo(&format!("p_{id}"), "snappy", 1.0);
                    cx.notify();
                }),
            )
            .on_click(ds.cx.ouvir(move |me, e, w, cx| {
                me.anotar_clique(e);
                me.executar(&acao, w, cx);
            }))
    }

    /// R7.11: o botão direito sobre a capa ou o nome abre o menu curto da esteira (completar,
    /// discografia, versão melhor). No celular é o dedo segurado.
    pub(crate) fn com_esteira(
        d: Stateful<Div>,
        alvo: Option<crate::telas::esteira::AlvoEsteira>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        match alvo {
            None => d,
            Some(a) => d.on_mouse_down(
                MouseButton::Right,
                cx.ouvir(move |me, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    me.menu_esteira(a.clone(), f32::from(e.position.x), f32::from(e.position.y));
                    cx.notify();
                }),
            ),
        }
    }

    /// Texto de célula que leva a algum lugar (artista, álbum). Só o texto é clicável (o resto da
    /// célula continua sendo a linha) e o clique não chega à linha (retorno R9, item 8).
    pub(crate) fn celula_link(
        &mut self,
        id: (&'static str, usize),
        s: String,
        cor: Hsla,
        acao: Option<Acao>,
        ds: &mut Desenho,
    ) -> Div {
        let v = ds.v;
        let caixa = tipo(div(), t().tipo.callout).flex_1().min_w_0().flex().text_color(cor);
        let Some(acao) = acao else {
            return caixa.child(div().min_w_0().truncate().child(s));
        };
        let realce = v.texto();
        let anel = v.ac();
        // um link: hover (cor e sublinhado), mão, foco pelo Tab com anel e Enter/Espaço para abrir
        caixa.child(
            div()
                .id(id)
                .key_context(CONTEXTO_LINK)
                .tab_index(0)
                .min_w_0()
                .truncate()
                .rounded(px(t().raio.small))
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .cursor_pointer()
                .alvo_livre("link no texto; a linha inteira é o alvo")
                .hover(move |st| st.text_color(realce).underline())
                .focus_visible(move |st| st.border_color(anel).text_color(realce))
                .botao_a11y(s.clone())
                .child(s)
                .on_click(ds.cx.ouvir(move |me, e: &gpui_kit::ClickEvent, w, cx| {
                    cx.stop_propagation();
                    // pelo mouse o foco volta à janela (os atalhos seguem valendo); pelo teclado fica
                    if !e.is_keyboard() {
                        w.focus(&me.foco, cx);
                    }
                    me.executar(&acao, w, cx);
                })),
        )
    }

    /// Botão de texto. `primario`: fundo no acento.
    pub(crate) fn botao(
        &mut self,
        id: &'static str,
        nome_icone: Option<&'static str>,
        rotulo: impl Into<SharedString>,
        primario: bool,
        ds: &mut Desenho,
        acao: Acao,
    ) -> Stateful<Div> {
        let v = ds.v;
        let h = self.v(&format!("h_{id}"), 0.0);
        let pr = self.v(&format!("p_{id}"), 1.0);
        let (fundo, frente) = if primario {
            (
                hsla(cor::misturar(v.acento, v.sobre, 0.10 * h + (1.0 - pr) * 1.2)),
                V::h(v.sobre),
            )
        } else {
            (
                hsla(cor::misturar(v.p.surface_raised, v.acento, 0.08 * h + (1.0 - pr) * 1.5)),
                v.texto(),
            )
        };
        let r = t().raio.medium;
        let mut d = tipo(div(), t().tipo.callout)
            .id(id)
            .h(px(alvo(36.0)))
            .px(px(16.0 * pr + 2.0 * (1.0 - pr) / 0.08))
            .rounded(px(r))
            .flex()
            .flex_none()
            .max_w_full()
            .items_center()
            .gap(px(8.0))
            .bg(fundo)
            .text_color(frente)
            .font_weight(peso(600.0))
            .cursor_pointer();
        if primario {
            d = d.shadow(vec![
                BoxShadow::new(px(0.0), px(4.0 + 4.0 * h), v.ac_a(0.28 + 0.12 * h)).blur_radius(px(14.0 + 8.0 * h)),
            ]);
        } else {
            d = d.border_1().border_color(v.borda());
        }
        if self.guia_destaca(id) {
            let anel = self.guia_anel(ds);
            d = d.relative().shadow(anel).child(self.guia_medir());
        }
        if let Some(n) = nome_icone {
            d = d.child(ico(n, 16.0, frente));
        }
        let rotulo: SharedString = rotulo.into();
        d.botao_a11y(rotulo.clone())
            .child(div().min_w_0().truncate().child(rotulo))
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                ds.cx.ouvir(move |me, _, _, cx| {
                    me.alvo(&format!("p_{id}"), "snappy", 0.96);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                ds.cx.ouvir(move |me, _, _, cx| {
                    me.alvo(&format!("p_{id}"), "snappy", 1.0);
                    if me.guia_destaca(id) {
                        me.guia_apagar_destaque();
                    }
                    cx.notify();
                }),
            )
            .on_click(ds.cx.ouvir(move |me, e, w, cx| {
                me.anotar_clique(e);
                me.executar(&acao, w, cx);
            }))
    }

    /// Um botão que não age agora: esmaecido, com o cursor de "não pode" e uma dica do porquê.
    /// Uma película por cima segura o clique e o hover do botão de baixo.
    pub(crate) fn desligado(id: &'static str, b: impl IntoElement, dica: &'static str) -> Stateful<Div> {
        div()
            .id(id)
            .relative()
            .flex_none()
            .max_w_full()
            .opacity(0.42)
            .child(b)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor(gpui_kit::CursorStyle::OperationNotAllowed),
            )
            .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
            .botao_a11y(dica)
    }

    pub(crate) fn kbd(texto: &str, v: &V) -> Div {
        tipo(div(), t().tipo.micro)
            .px(px(6.0))
            .h(px(20.0))
            .flex()
            .items_center()
            .rounded(px(t().raio.small))
            .border_1()
            .border_color(v.borda())
            .bg(hsla(v.p.surface_raised))
            .text_color(v.fraco())
            .child(texto.to_owned())
    }

    pub(crate) fn capa(&self, hash: Option<&str>, lado: f32, raio: f32, v: &V) -> AnyElement {
        let base = div()
            .size(px(lado))
            .flex_none()
            .rounded(px(raio))
            .overflow_hidden()
            .bg(hsla(v.p.surface_raised));
        match hash {
            Some(h) => {
                let cor = v.tenue();
                base.child(
                    img(crate::capa::miniatura(&self.dir_capas, h))
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .rounded(px(raio))
                        // arquivo da capa sumido (cache apagado): o disco, como sem capa
                        .with_fallback(move || {
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(ico("disc-3", lado * 0.42, cor))
                                .into_any_element()
                        }),
                )
                .into_any_element()
            }
            None => base
                .flex()
                .items_center()
                .justify_center()
                .child(ico("disc-3", lado * 0.42, v.tenue()))
                .into_any_element(),
        }
    }

    // ------------------------------------------------------------------ lateral

    // ------------------------------------------------------------------ telas

    pub(crate) fn cabecalho(titulo: &str, sub: &str, v: &V) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(tipo(div(), t().tipo.title1).child(titulo.to_owned()))
            .when(!sub.is_empty(), |d| {
                d.child(tipo(div(), t().tipo.body).text_color(v.fraco()).child(sub.to_owned()))
            })
    }

    /// O cabeçalho ao lado de ações (numa linha com `flex_wrap`): o título encolhe e quebra linha até
    /// `layout.header-min`; abaixo disso as ações descem para baixo dele, em vez de serem cortadas.
    pub(crate) fn cabecalho_flex(titulo: &str, sub: &str, v: &V) -> Div {
        div()
            .flex_1()
            .min_w(px(t().medida("header-min")))
            .child(Self::cabecalho(titulo, sub, v))
    }

    pub(crate) fn entrar(d: Div, i: usize, p: f32) -> Div {
        // cascata de 30 ms, no máximo 8 itens; sobe 10 px enquanto aparece
        let e = suave(i.min(8) as f32 * 0.06, 0.55 + i.min(8) as f32 * 0.06, p);
        d.opacity(e).mt(px(10.0 * (1.0 - e)))
    }

    pub(crate) fn pagina(&mut self, tl: Tela, p: f32, ds: &mut Desenho, largura: f32, altura: f32) -> Div {
        self.pagina_baixa = altura < 520.0;
        match tl {
            Tela::Inicio => self.tela_inicio(p, ds, largura),
            Tela::Buscar => self.tela_buscar(p, ds, largura),
            Tela::Descobrir => self.tela_descobrir(p, ds, largura, altura),
            // nada carregado: o "Tocando agora" vira a página de início
            Tela::Tocando if self.atual.is_none() => self.tela_inicio(p, ds, largura),
            Tela::Tocando => self.tela_tocando(p, ds, largura, altura),
            Tela::Config => self.tela_config(p, ds),
            Tela::Playlists => {
                let pg = self.tela_playlists(p, ds, largura);
                self.com_fichas(tl, pg, ds)
            }
            Tela::Soulseek => self.tela_soulseek(p, ds, largura),
            Tela::Comunidade => self.tela_comunidade(p, ds, largura),
            Tela::Esteira => self.tela_esteira(p, ds, largura),
            Tela::Aparelhos => self.tela_aparelhos(p, ds, largura),
            Tela::Estatisticas => self.tela_estatisticas(p, ds, largura),
            Tela::Feedback => self.tela_feedback(p, ds, largura),
            Tela::Spotify => self.tela_spotify(p, ds),
            Tela::Verificador => self.tela_verificador(p, ds, altura),
            Tela::Plugins => self.tela_plugins(p, ds),
            Tela::Repetidas => self.tela_repetidas(p, ds),
            Tela::Verificacoes => self.tela_verificacoes(p, ds),
            Tela::Notificacoes => self.tela_notificacoes(p, ds),
            Tela::Guia => self.tela_guia(p, ds),
            Tela::Albuns | Tela::Artistas | Tela::Generos | Tela::Faixas | Tela::Pastas => {
                let pg = self.tela_colecao(tl, p, ds, largura, altura);
                if self.detalhe.is_none() && tl != Tela::Pastas {
                    self.com_fichas(tl, pg, ds)
                } else {
                    pg
                }
            }
        }
    }

    // ------------------------------------------------------------------ barra de reprodução

    // ------------------------------------------------------------------ paleta

    pub(crate) fn aviso_vista(&mut self, ds: &mut Desenho) -> Option<AnyElement> {
        let v = ds.v;
        // um erro se relata dali mesmo, com o texto já no formulário
        let relatar = self
            .aviso
            .as_ref()
            .filter(|a| a.erro && self.tela != Tela::Feedback)
            .map(|a| match &a.detalhe {
                Some(d) => format!("{}\n{d}", a.texto),
                None => a.texto.clone(),
            })
            .map(|e| {
                let h = self.v("h_aviso_relatar", 0.0);
                tipo(div(), t().tipo.caption)
                    .id("aviso_relatar")
                    .mt(px(6.0))
                    .cursor_pointer()
                    .font_weight(peso(600.0))
                    .text_color(hsla(cor::misturar(v.acento, v.p.text, 0.35 * h)))
                    .child(tr!("Relatar isso"))
                    .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                        me.alvo("h_aviso_relatar", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        let a = crate::telas::feedback::AcaoFeedback::Relatar(e.clone());
                        me.executar(&Acao::Feedback(a), w, cx);
                    }))
            });
        // o que foi feito na hora volta com um clique (no lugar de perguntar "tem certeza?" antes)
        let desfazer = self.aviso.as_ref().and_then(|a| a.desfazer.clone()).map(|acao| {
            let h = self.v("h_aviso_desfazer", 0.0);
            tipo(div(), t().tipo.caption)
                .id("aviso_desfazer")
                .mt(px(6.0))
                .cursor_pointer()
                .font_weight(peso(600.0))
                .text_color(hsla(cor::misturar(v.acento, v.p.text, 0.35 * h)))
                .child(tr!("Desfazer"))
                .botao_a11y(tr!("Desfazer"))
                .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                    me.alvo("h_aviso_desfazer", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                    if let Some(a) = me.aviso.as_mut() {
                        a.desfazer = None;
                        a.mola.ir(0.0);
                    }
                    me.executar(&acao, w, cx);
                }))
        });
        let a = self.aviso.as_ref()?;
        let p = a.mola.pos.clamp(0.0, 1.0);
        if p <= 0.001 && a.mola.alvo == 0.0 {
            return None;
        }
        let cor_a = if a.erro { t().tom_erro } else { v.acento };
        let h_x = self.v("h_aviso_x", 0.0);
        let fechar = div()
            .id("aviso_fechar")
            .size(px(t().alvo_min))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(v.ac_a(0.12 * h_x))
            .child(ico("x", 14.0, v.tenue()))
            .tooltip(|w, cx| Tooltip::new(tr!("Fechar")).build(w, cx))
            .botao_a11y(tr!("Fechar"))
            .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                me.alvo("h_aviso_x", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(ds.cx.ouvir(|me, _, _, cx| {
                if let Some(a) = me.aviso.as_mut() {
                    a.mola.ir(0.0);
                }
                cx.notify();
            }));
        // numa faixa própria entre o conteúdo e a barra (não por cima): o conteúdo sobe um pouco enquanto ele
        // está na tela, e o aviso nunca cobre ação nenhuma
        Some(
            div()
                .id("aviso")
                .com_papel(if a.erro { Role::Alert } else { Role::Status }, a.texto.clone())
                .relative()
                .top(px(12.0 * (1.0 - p)))
                .opacity(p)
                .max_w(px(t().medida("toast-max")))
                .p(px(14.0))
                .rounded(px(t().raio.card))
                .bg(hsla(v.p.surface_overlay))
                .border_1()
                .border_color(v.borda())
                .shadow(sombra(3, self.escuro()))
                .flex()
                .items_start()
                .gap(px(10.0))
                .child(ico(if a.erro { "circle-alert" } else { "check" }, 18.0, hsla(cor_a)))
                // min_w_0: sem ele o texto não quebra e vaza do aviso
                .child(
                    tipo(div().flex_1().min_w_0(), t().tipo.callout)
                        .child(a.texto.clone())
                        .children(desfazer)
                        .children(relatar),
                )
                .child(fechar)
                .into_any_element(),
        )
    }

    // ------------------------------------------------------------------ demo (medida dos quadros)
}

/// Fração de um deslizador de configuração: as bandas do equalizador são verticais (cima = mais).
pub(crate) fn fracao_ajuste(
    aj: crate::telas::config::Ajuste,
    b: &gpui_kit::Bounds<gpui_kit::Pixels>,
    p: gpui_kit::Point<gpui_kit::Pixels>,
) -> f32 {
    if matches!(aj, crate::telas::config::Ajuste::Banda(_)) {
        let h = f32::from(b.size.height).max(1.0);
        1.0 - ((f32::from(p.y) - f32::from(b.origin.y)) / h).clamp(0.0, 1.0)
    } else {
        fracao(b, p.x)
    }
}

pub(crate) fn fracao(b: &gpui_kit::Bounds<gpui_kit::Pixels>, x: gpui_kit::Pixels) -> f32 {
    let w = f32::from(b.size.width).max(1.0);
    ((f32::from(x) - f32::from(b.origin.x)) / w).clamp(0.0, 1.0)
}

pub(crate) fn artistas(s: &str) -> String {
    let mut v = core_library::delimitado::de_delimitado(s);
    v.retain(|n| core_model::texto::visivel(n));
    if v.is_empty() {
        tr!("Artista desconhecido").into()
    } else {
        v.join(", ")
    }
}

/// Um inteiro com o separador de milhar do idioma da interface.
pub(crate) fn formatar_num(n: u64) -> String {
    i18n::milhar(n)
}

pub(crate) fn chrono_hora() -> u32 {
    // hora local sem dependência: o Windows dá o fuso pela API de tempo do sistema
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTime {
            ano: u16,
            mes: u16,
            dia_semana: u16,
            dia: u16,
            hora: u16,
            minuto: u16,
            segundo: u16,
            ms: u16,
        }
        unsafe extern "system" {
            fn GetLocalTime(t: *mut SystemTime);
        }
        let mut st = SystemTime::default();
        // SAFETY: GetLocalTime só escreve na estrutura que recebe, do tamanho certo.
        unsafe { GetLocalTime(&mut st) };
        u32::from(st.hora)
    }
    #[cfg(not(windows))]
    {
        let s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        ((s / 3600) % 24) as u32
    }
}

impl Render for Casca {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // relógio e molas
        let agora = Instant::now();
        let dt = self.ultimo_quadro.map_or(0.0, |u| (agora - u).as_secs_f32());
        if self.animando && dt > 0.0 {
            self.demo.quadros.push(dt * 1000.0);
            if let Some((t0, passo)) = self.demo.inicio
                && dt > 0.0167
            {
                println!(
                    "lento: passo {passo} em {:.2} s: {:.1} ms",
                    t0.elapsed().as_secs_f32(),
                    dt * 1000.0
                );
            }
            if self.demo.quadros.len() > 4000 {
                self.demo.quadros.drain(..1000);
            }
        }
        self.ultimo_quadro = Some(agora);
        self.observar(window);
        demo::contar_quadro(self.animando);
        self.passo_demo(window, cx);
        self.seguir_abas(window, cx);
        self.seguir_trecho();
        self.seguir_descobrir(cx);
        if self.tela == Tela::Inicio && self.guia.boas_vindas.is_none() {
            self.guia_reler(cx);
            self.guia_lembrete(window.is_window_active());
        }
        if self.colecao_ui.pular_pendente && self.colecao.is_some() {
            self.colecao_ui.pular_pendente = false;
            self.pular_para_tocando();
        }
        if self.aparencia.pacote_pendente {
            self.aparencia.pacote_pendente = false;
            self.recarregar_visual(window, cx);
        }
        if self.colecao.is_some()
            && let Some(s) = self.config.secao_inicial.take()
        {
            self.abrir_config_na(s, window, cx);
        }
        #[cfg(feature = "bancada")]
        if self.colecao.is_some()
            && let Some(a) = self.abrir_inicial.take()
        {
            self.abrir_para_captura(&a, window, cx);
        }
        self.quadro_acesso(window, cx);
        let dt = dt.min(0.05);
        let mut movendo = self.avancar(dt);
        if let Some(a) = &mut self.aviso {
            // trocar de tela tira o aviso (ele falava da tela de antes)
            if a.tela != self.tela && a.mola.alvo > 0.0 {
                a.mola.ir(0.0);
            }
            a.mola.avancar(dt);
            movendo |= !a.mola.repousou();
        }
        if self.titulo_anterior.is_some() && self.v("titulo", 1.0) >= 1.0 {
            self.titulo_anterior = None;
        }
        if self.tela_anterior.is_some() && self.v("tela", 1.0) >= 0.999 {
            self.tela_anterior = None;
        }
        if self.tocando.voo.is_some() && self.v("voo", 1.0) >= 0.999 {
            self.tocando.voo = None;
        }
        movendo |= self.demo.inicio.is_some();
        // carregando num diálogo de serviço: o ícone gira
        movendo |= matches!(self.dialogos.dialogo, Some(crate::dialogos::Dialogo::LastfmEspera))
            || matches!(self.dialogos.recado, Some(crate::dialogos::Recado::Andamento(_)))
            // procurando a letra: o ícone gira (até a resposta, no máximo 25 s)
            || self.letra.pedida.as_ref().is_some_and(|(c, t)| {
                t.elapsed().as_secs() < 25 && self.atual.as_ref().is_some_and(|a| &a.caminho == c)
            });
        movendo |= self.slsk_anima() || self.social_anima();
        self.animando = movendo;
        if movendo {
            window.request_animation_frame();
        } else {
            // o resto do desenho ainda pode mudar o alvo de uma mola (o indicador dos segmentos, um item de
            // lista), e a conta acima já passou: sem isto ela só andava quando outra coisa pedisse um quadro.
            // Confere depois de tudo desenhado; com as molas em repouso não pede quadro nenhum.
            cx.on_next_frame(window, |me, _, cx| {
                if me.molas_andando() {
                    cx.notify();
                }
            });
        }

        self.quadro_foco(window, cx);
        self.quadro_teclado(digitando_agora(self, window, cx), window, cx);
        let v = self.v_quadro();
        self.tema_dos_componentes(&mut Desenho { v: &v, cx });
        CORES_FOCO.with(|c| c.set((v.ac(), hsla(v.p.bg))));

        let vp = window.viewport_size();
        // o teclado na tela cobre o pé da janela: o app inteiro fica na parte que se vê
        let coberto = self.acesso.coberto.min(f32::from(vp.height) * 0.7);
        let (largura, altura) = (f32::from(vp.width), f32::from(vp.height) - coberto);
        // R7.13: o pacote de layout diz de que lado fica a lateral (ou se some) e onde vai a barra
        let lay = crate::layout::atual();
        let com_lateral = lay.lateral != crate::layout::Lado::Oculta;
        let area_l = largura - if com_lateral { self.lateral_w() + 24.0 } else { 16.0 };
        // a faixa do aviso (quando há) fica entre o conteúdo e a barra e tira altura da página
        // a faixa abre e fecha com a mola do aviso (a altura natural é a do quadro anterior), e a página
        // encolhe junto, sem pulo
        let p_aviso = self.aviso.as_ref().map_or(0.0, |a| a.mola.pos.clamp(0.0, 1.0));
        let alt_aviso = self.aviso_altura.get() * p_aviso;
        let area_a = altura - altura_barra() - (altura_titulo() + 6.0) - alt_aviso;

        // conteúdo: a tela nova entra 24 px na direção da navegação; a anterior some mais depressa
        let p = self.v("tela", 1.0).clamp(0.0, 1.0);
        let mut conteudo = div()
            .id("conteudo")
            .relative()
            .flex_1()
            .h_full()
            .when(lay.lateral != crate::layout::Lado::Esquerda, |d| d.ml(px(8.0)))
            .when(lay.lateral != crate::layout::Lado::Direita, |d| d.mr(px(8.0)))
            .when(lay.barra_em_cima, |d| d.mt(px(8.0)))
            .mb(px(8.0))
            .rounded(px(t().raio.large))
            .bg(v.sup())
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .overflow_hidden();

        if self.tela == Tela::Tocando {
            // fundo de capa desfocado e escurecido, em crossfade quando a capa troca
            let pf = self.v("fundo", 1.0).clamp(0.0, 1.0);
            let opacidade = 0.55 * p;
            if let Some(f) = self.aparencia.fundo_anterior.clone()
                && pf < 1.0
            {
                conteudo = conteudo.child(
                    img(f)
                        .absolute()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(opacidade * (1.0 - pf)),
                );
            }
            if let Some(f) = self.aparencia.fundo_atual.clone() {
                conteudo = conteudo.child(
                    img(f)
                        .absolute()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(opacidade * pf),
                );
            }
            conteudo = conteudo.child(div().absolute().size_full().bg(gpui_kit::linear_gradient(
                90.0,
                gpui_kit::linear_color_stop(hsla(com_alfa(v.p.surface, 0.35)), 0.0),
                gpui_kit::linear_color_stop(hsla(com_alfa(v.p.surface, 0.85)), 1.0),
            )));
        }
        if let Some(ant) = self.tela_anterior {
            let saida = (1.0 - p * 1.6).clamp(0.0, 1.0);
            if saida > 0.0 {
                let pag = self.pagina(ant, 1.0, &mut Desenho { v: &v, cx }, area_l, area_a);
                conteudo = conteudo.child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(-12.0 * self.direcao * (1.0 - saida)))
                        .size_full()
                        .p(px(36.0))
                        .opacity(saida)
                        .child(pag),
                );
            }
        }
        // com a capa cheia aberta por inteiro a página fica escondida: não desenhá-la poupa CPU (a letra
        // embaixo continuaria rolando a cada linha)
        let coberta = self.tocando.capa_cheia && self.v("capa_cheia", 0.0) >= 0.999;
        let pag = if coberta {
            div()
        } else {
            self.pagina(self.tela, p, &mut Desenho { v: &v, cx }, area_l, area_a)
        };
        let rolavel = false;
        let mut camada = div()
            .id("pagina")
            .absolute()
            .top_0()
            .left(px(24.0 * self.direcao * (1.0 - p)))
            .size_full()
            .p(px(36.0))
            .opacity(suave(0.0, 0.7, p));
        if rolavel {
            camada = camada.overflow_y_scroll();
        }
        conteudo = conteudo.child(camada.child(pag));

        // a barra do TitleBar não encolhe abaixo do conteúdo (flex_shrink_0): com muitas abas ela empurrava
        // minimizar/maximizar/fechar para fora da janela. Numa camada absoluta o conteúdo não impõe largura
        // mínima: as abas encolhem e o que sobrar é cortado, e os botões da janela ficam sempre.
        let conteudo_titulo = div().flex_1().h_full().min_w_0().relative().child(
            self.barra_topo(&mut Desenho { v: &v, cx }, window)
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        );
        // com a barra do Windows (opção), a faixa de cima fica só com o nome e a busca, sem
        // arrastar a janela nem botões de janela
        let barra_titulo = if self.barra_sistema {
            div()
                .h(px(altura_titulo()))
                .flex_none()
                .flex()
                .items_center()
                .child(conteudo_titulo)
                .into_any_element()
        } else {
            TitleBar::new()
                .h(px(altura_titulo()))
                .child(conteudo_titulo)
                .into_any_element()
        };

        let lateral = com_lateral.then(|| self.lateral_biblioteca(&mut Desenho { v: &v, cx }));
        let barra = self.barra(&mut Desenho { v: &v, cx }, largura);
        let paleta = self.paleta_vista(&mut Desenho { v: &v, cx });
        let aviso = self.aviso_vista(&mut Desenho { v: &v, cx });
        if aviso.is_none() {
            self.aviso_altura.set(0.0);
        }
        let capa_cheia = self.capa_cheia_vista(&mut Desenho { v: &v, cx }, largura, altura);
        let voo = self.voo_vista(&v);
        let menu_ctx = self.menu_ctx_vista(&mut Desenho { v: &v, cx }, largura, altura);
        let antes = self.dialogos.guarda.geracao_vista();
        let dialogo = self.dialogo_vista(&mut Desenho { v: &v, cx }, largura, altura);
        if dialogo.is_some() && self.dialogos.guarda.geracao_vista() != antes {
            // o foco pode ter ficado num campo que saiu da tela (o do passo anterior, o da página de antes): sem
            // isto o Esc e o Enter não chegam ao diálogo. Depois do desenho, quando os campos dele já existem.
            let casca = cx.entity().downgrade();
            window.defer(cx, move |w, cx| {
                let _ = casca.update(cx, |me, cx| {
                    if me.dialogos.dialogo.is_some() && !me.foco.contains_focused(w, cx) {
                        w.focus(&me.foco, cx);
                    }
                });
            });
        }
        let suspenso = self.suspenso_vista(&mut Desenho { v: &v, cx }, largura, altura);
        let soltar = self.painel_soltar(&mut Desenho { v: &v, cx });
        let boas_vindas = self.boas_vindas_vista(&mut Desenho { v: &v, cx }, largura);

        let mut raiz = div()
            .size_full()
            .pb(px(coberto))
            .relative()
            .flex()
            .flex_col()
            .bg(v.bg())
            .text_color(v.texto())
            .font_family(t().tipo.familia.clone())
            .text_size(px(t().tipo.body.tamanho))
            .track_focus(&self.foco)
            .on_key_down(cx.ouvir(|me, ev: &KeyDownEvent, w, cx| {
                me.slsk_atividade();
                if me.paleta.aberta {
                    return;
                }
                let k = &ev.keystroke;
                // Tab e Shift Tab andam pelos botões (o anel de foco aparece); Esc devolve o foco à janela
                if k.key == "tab" && !k.modifiers.control && !k.modifiers.platform && !k.modifiers.alt {
                    me.andar_foco(k.modifiers.shift, w, cx);
                    return;
                }
                if !k.modifiers.modified() && me.tecla_no_menu(&k.key, w, cx) {
                    return;
                }
                if botao_com_foco(me, w, cx) && !k.modifiers.modified() {
                    match k.key.as_str() {
                        // o próprio botão atende quando a tecla sobe
                        "space" | "enter" => return,
                        // com um menu ou diálogo aberto o Esc é dele: um só aperto fecha
                        "escape"
                            if me.menu.is_none() && me.dialogos.suspenso.is_none() && me.dialogos.dialogo.is_none() =>
                        {
                            w.focus(&me.foco, cx);
                            cx.notify();
                            return;
                        }
                        _ => {}
                    }
                }
                // boas-vindas por cima de tudo: Esc pula (ou fecha o menu), Enter segue, ← volta
                if me.guia.boas_vindas.is_some() && !me.guia.boas_vindas_fechando && me.dialogos.dialogo.is_none() {
                    let menu = me.dialogos.suspenso.is_some() && !me.dialogos.suspenso_fechando;
                    if menu {
                        if k.key == "escape" {
                            me.fechar_suspenso();
                            cx.notify();
                        }
                    } else {
                        me.tecla_boas_vindas(&k.key, w, cx);
                    }
                    return;
                }
                // menu suspenso e diálogos de playlist: Esc fecha, Enter confirma; o resto é do campo
                if me.dialogos.suspenso.is_some() && !me.dialogos.suspenso_fechando && k.key == "escape" {
                    me.fechar_suspenso();
                    cx.notify();
                    return;
                }
                if me.dialogos.dialogo.is_some() && !me.dialogos.dialogo_fechando {
                    // capturando um atalho global: a tecla é o atalho
                    if me.tecla_no_atalho(k, w, cx) {
                        return;
                    }
                    match k.key.as_str() {
                        "escape" => me.executar(&Acao::Lista(crate::telas::playlists::AcaoLista::Fechar), w, cx),
                        "enter" if me.dialogos.suspenso.is_none() => {
                            me.executar(&Acao::Lista(crate::telas::playlists::AcaoLista::Confirmar), w, cx)
                        }
                        _ => {}
                    }
                    return;
                }
                let ctrl = k.modifiers.control || k.modifiers.platform;
                if ctrl
                    && k.key == "a"
                    && me.tela == Tela::Faixas
                    && me.detalhe.is_none()
                    && !digitando_agora(me, w, cx)
                {
                    me.colecao_ui.sel = me.vista_faixas().iter().copied().collect();
                    cx.notify();
                    return;
                }
                // R7.7: na página do álbum, Ctrl A seleciona o disco inteiro
                if ctrl
                    && k.key == "a"
                    && let Some(crate::app::Detalhe::Album(ai)) = me.detalhe
                    && !digitando_agora(me, w, cx)
                {
                    me.executar(
                        &Acao::Pagina(crate::telas::paginas::AcaoPagina::SelecionarAlbum(ai)),
                        w,
                        cx,
                    );
                    return;
                }
                if ctrl && k.key == "j" {
                    me.executar(&Acao::IrParaTocando, w, cx);
                    return;
                }
                // abas (R7.2): Ctrl W fecha, Ctrl Tab troca, Ctrl Shift T reabre, Ctrl T vai à busca
                if ctrl {
                    let aba = match k.key.as_str() {
                        "w" => Some(crate::app::AcaoAba::Fechar(me.abas.ativa)),
                        "tab" => Some(crate::app::AcaoAba::Passo(if k.modifiers.shift { -1 } else { 1 })),
                        "t" if k.modifiers.shift => Some(crate::app::AcaoAba::Reabrir),
                        _ => None,
                    };
                    if let Some(a) = aba {
                        me.executar(&Acao::Aba(a), w, cx);
                        cx.notify();
                        return;
                    }
                    if k.key == "t" {
                        me.ir_pela_aba(Tela::Buscar, w, cx);
                        me.buscar.campo.update(cx, |s, cx| s.focus(w, cx));
                        cx.notify();
                        return;
                    }
                }
                // tutorial: ↑ ↓ escolhem o passo, Enter faz o que ele pede
                if me.tela == Tela::Guia && !ctrl && !digitando_agora(me, w, cx) && me.guia_tecla(&k.key, w, cx) {
                    return;
                }
                // Descobrir: setas (ou J/K) trocam de prévia, S salva, Enter toca inteira
                if me.tela == Tela::Descobrir && !ctrl && !digitando_agora(me, w, cx) {
                    use crate::telas::descobrir::AcaoDescobrir as D;
                    let a = match k.key.as_str() {
                        "down" | "j" => Some(D::Proxima),
                        "up" | "k" => Some(D::Anterior),
                        "s" => Some(D::Salvar),
                        "enter" => Some(D::TocarInteira),
                        _ => None,
                    };
                    if let Some(a) = a {
                        me.executar(&Acao::Descobrir(a), w, cx);
                        return;
                    }
                }
                if !k.modifiers.alt && !digitando_agora(me, w, cx) && me.notificacoes_tecla(&k.key, ctrl, w, cx) {
                    return;
                }
                if !k.modifiers.alt && !digitando_agora(me, w, cx) && me.repetidas_tecla(&k.key, ctrl, w, cx) {
                    return;
                }
                if !k.modifiers.alt && !digitando_agora(me, w, cx) && me.spotify_tecla(&k.key, ctrl, w, cx) {
                    return;
                }
                if !k.modifiers.alt && !digitando_agora(me, w, cx) && me.verificador_tecla(&k.key, ctrl, w, cx) {
                    return;
                }
                if me.slsk_tecla(&k.key, w, cx) || me.social_tecla(&k.key, w, cx) {
                    cx.notify();
                    return;
                }
                if ctrl && k.key == "f" && me.tela == Tela::Soulseek {
                    let alvo = if me.slsk.aba == crate::telas::slsk::Aba::Buscar && me.slsk.buscas.is_empty() {
                        me.slsk.campo_busca.clone()
                    } else {
                        me.slsk.filtro.clone()
                    };
                    alvo.update(cx, |s, cx| s.focus(w, cx));
                    cx.notify();
                    return;
                }
                let digitando = gpui_kit::Focusable::focus_handle(&me.colecao_ui.filtro, cx).is_focused(w);
                // qualquer campo de texto (busca, nomes, padrões, mensagens...): o teclado é dele
                let campo = digitando_agora(me, w, cx);
                if k.key == "escape" || (k.modifiers.alt && k.key == "left" && !campo) {
                    if digitando || campo {
                        w.focus(&me.foco, cx);
                    } else {
                        me.voltar_completo(w, cx);
                    }
                    cx.notify();
                    return;
                }
                if ctrl && k.key == "f" && me.tela.e_colecao() {
                    me.colecao_ui.filtro.update(cx, |s, cx| s.focus(w, cx));
                    cx.notify();
                    return;
                }
                if digitando {
                    if k.key == "down" || k.key == "enter" {
                        // do filtro para a lista, sem soltar o teclado
                        w.focus(&me.foco, cx);
                        me.cursor_visivel = false;
                        me.mover_cursor("down");
                        cx.notify();
                    }
                    return;
                }
                // retorno R9, item 4: num campo, nenhuma tecla vira atalho do player (Espaço, letras, setas,
                // Enter, Ctrl ←/→ de pular palavra, Ctrl S/R/L/Q/M...). Só a paleta e as Configurações
                if campo && !(ctrl && matches!(k.key.as_str(), "k" | ",")) {
                    return;
                }
                if !ctrl && !k.modifiers.alt {
                    if !k.modifiers.shift && me.saltar_para_letra(&k.key) {
                        cx.notify();
                        return;
                    }
                    if me.tecla_playlists(&k.key, w, cx) {
                        cx.notify();
                        return;
                    }
                    if k.key == "enter" && me.ativar_cursor(w, cx) {
                        cx.notify();
                        return;
                    }
                    if matches!(
                        k.key.as_str(),
                        "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown"
                    ) && me.mover_cursor(&k.key)
                    {
                        cx.notify();
                        return;
                    }
                }
                let acao = match (ctrl, k.key.as_str()) {
                    (true, "k") => {
                        me.abrir_paleta(w, cx);
                        cx.notify();
                        return;
                    }
                    (true, "/") => Acao::Lista(crate::telas::playlists::AcaoLista::VerAtalhos),
                    (false, "space") => Acao::TocarPausar,
                    (false, "f11") => Acao::AlternarCapaCheia,
                    (true, "l") => Acao::Painel(crate::telas::tocando::Painel::Letra),
                    (true, "q") => Acao::Painel(crate::telas::tocando::Painel::Fila),
                    (true, "m") => Acao::AlternarMini,
                    (true, "right") => Acao::Proxima,
                    (true, "left") => Acao::Anterior,
                    (true, "s") => Acao::AlternarAleatorio,
                    (true, "r") => Acao::CiclarRepetir,
                    (true, ",") => Acao::Ir(Tela::Config),
                    (true, "e") => Acao::Ir(Tela::Esteira),
                    (true, "n") => Acao::Ir(Tela::Notificacoes),
                    (true, "d") => Acao::Ir(Tela::Aparelhos),
                    (true, n @ ("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "0")) => {
                        // Ctrl 1 a 3: as abas fixas; 4 a 0: as telas da Biblioteca, Soulseek e Comunidade
                        let i = n.parse::<usize>().map_or(0, |x| if x == 0 { 9 } else { x - 1 });
                        Acao::Ir(Tela::TODAS[i])
                    }
                    (true, "up") | (false, "up") => {
                        let v = me.inst.volume + 0.05;
                        me.definir_volume(v);
                        cx.notify();
                        return;
                    }
                    (true, "down") | (false, "down") => {
                        let v = me.inst.volume - 0.05;
                        me.definir_volume(v);
                        cx.notify();
                        return;
                    }
                    _ => return,
                };
                me.executar(&acao, w, cx);
            }))
            .on_mouse_move(cx.ouvir(|me, ev: &MouseMoveEvent, _, cx| {
                me.slsk_atividade();
                if me.cursor_visivel {
                    me.cursor_visivel = false;
                    cx.notify();
                }
                if me.lateral.arrastando.is_some() {
                    // tratado pelo ouvinte da janela (abaixo, no fim da raiz)
                } else if me.barra.arrastando_busca.is_some() {
                    me.barra.arrastando_busca = Some(fracao(&me.barra.busca_bounds.get(), ev.position.x));
                    cx.notify();
                } else if me.barra.arrastando_volume {
                    let f = fracao(&me.barra.volume_bounds.get(), ev.position.x);
                    me.definir_volume(f);
                    cx.notify();
                } else if me.config.eq_arrasto.is_some() {
                    me.arrastar_eq(ev.position);
                    cx.notify();
                } else if let Some(aj) = me.config.arrastando_ajuste
                    && let Some(b) = me.config.ajuste_bounds.get(&aj).map(|b| b.get())
                {
                    let f = fracao_ajuste(aj, &b, ev.position);
                    me.ajustar(aj, f);
                    cx.notify();
                }
            }))
            .capture_key_down(|ev, _, _| crate::registro_ui::viu_tecla(ev))
            // Ctrl+clique abre o lugar numa aba nova (R7.2): marcado antes de qualquer peça tratar o clique
            .capture_any_mouse_down(cx.ouvir(|me, ev: &MouseDownEvent, _, _| {
                crate::registro_ui::viu_mouse(ev);
                me.marcar_ctrl_clique(ev.modifiers.control && ev.button == MouseButton::Left);
                me.mouse = (f32::from(ev.position.x), f32::from(ev.position.y));
            }))
            .on_mouse_up(MouseButton::Left, cx.ouvir(|me, _, _, cx| me.soltar_arrasto(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.ouvir(|me, _, _, cx| me.soltar_arrasto(cx)))
            .child(barra_titulo);
        // retorno R9, item 22: a lateral se arrasta pela beirada (duplo clique volta ao tamanho padrão)
        let alca = lateral.is_some().then(|| {
            let ativo = self.lateral.arrastando.is_some();
            // uma faixa de verdade no vão (8 px) entre a lateral e o conteúdo: nada por cima nem por baixo dela
            div()
                .id("alca_lateral")
                .group("alca_lateral")
                .w(px(8.0))
                .flex_none()
                .h_full()
                .py(px(12.0))
                .cursor(gpui_kit::CursorStyle::ResizeLeftRight)
                .arrasta_com_o_dedo(gpui_kit::acesso::ArrastoDoDedo::Horizontal)
                .flex()
                .justify_center()
                .child(
                    div()
                        .w(px(2.0))
                        .h_full()
                        .rounded_full()
                        .bg(if ativo { v.ac() } else { v.ac_a(0.0) })
                        .group_hover("alca_lateral", |s| s.bg(v.ac_a(0.6))),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.ouvir(|me, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if ev.click_count >= 2 {
                            me.lateral.largura = None;
                        } else {
                            me.lateral.arrastando = Some((f32::from(ev.position.x), me.lateral_w()));
                        }
                        cx.notify();
                    }),
                )
        });
        let meio = match lay.lateral {
            crate::layout::Lado::Direita => div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(conteudo)
                .children(alca)
                .children(lateral),
            _ => div()
                .flex_1()
                .min_h_0()
                .flex()
                .children(lateral)
                .children(alca)
                .child(conteudo),
        };
        let cel_aviso = self.aviso_altura.clone();
        let faixa_aviso = aviso.map(|a| {
            div().flex_none().w_full().h(px(alt_aviso)).overflow_hidden().child(
                div()
                    .relative()
                    .child(
                        canvas(move |b, _, _| cel_aviso.set(f32::from(b.size.height)), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .w_full()
                    .px(px(t().esp("x4")))
                    .py(px(t().esp("x2")))
                    .flex()
                    .child(a),
            )
        });
        raiz = if lay.barra_em_cima {
            raiz.child(barra).child(meio).children(faixa_aviso)
        } else {
            raiz.child(meio).children(faixa_aviso).child(barra)
        };
        // retorno R9, item 22: durante o arrasto da lateral, o movimento e a soltura valem na janela inteira
        // (o on_mouse_move da raiz só ouve onde ela não está coberta)
        if self.lateral.arrastando.is_some() {
            let eu = cx.entity().downgrade();
            raiz = raiz.child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let e1 = eu.clone();
                        window.on_mouse_event(move |ev: &MouseMoveEvent, fase, _, cx| {
                            if fase != gpui_kit::DispatchPhase::Capture {
                                return;
                            }
                            let _ = e1.update(cx, |me, cx| {
                                if let Some((x0, w0)) = me.lateral.arrastando {
                                    let dx = f32::from(ev.position.x) - x0;
                                    let dx = if crate::layout::atual().lateral == crate::layout::Lado::Direita {
                                        -dx
                                    } else {
                                        dx
                                    };
                                    me.lateral.largura = Some((w0 + dx).clamp(LATERAL_MIN, LATERAL_MAX));
                                    cx.notify();
                                }
                            });
                        });
                        let e2 = eu.clone();
                        window.on_mouse_event(move |_: &gpui_kit::MouseUpEvent, fase, _, cx| {
                            if fase == gpui_kit::DispatchPhase::Capture {
                                let _ = e2.update(cx, |me, cx| me.soltar_arrasto(cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            );
        }
        // o clique dá foco ao botão (ao descer); quando sobe, o foco volta à janela para as teclas do app
        // valerem de novo. Só um campo de texto fica com ele. Na janela inteira: a barra de título também conta.
        {
            let eu = cx.entity().downgrade();
            raiz = raiz.child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let e = eu.clone();
                        window.on_mouse_event(move |_: &gpui_kit::MouseUpEvent, fase, w, cx| {
                            if fase == gpui_kit::DispatchPhase::Capture {
                                let _ = e.update(cx, |me, cx| {
                                    if botao_com_foco(me, w, cx) {
                                        w.focus(&me.foco, cx);
                                    }
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            );
        }
        if let Some(c) = self.cartao_letra(&mut Desenho { v: &v, cx }) {
            raiz = raiz.child(c);
        }
        let esquerda = if com_lateral && lay.lateral != crate::layout::Lado::Direita {
            self.lateral_w() + 8.0
        } else {
            0.0
        };
        if let Some(c) = self.guia_acomp_vista(
            &mut Desenho { v: &v, cx },
            (largura, altura),
            esquerda,
            lay.barra_em_cima,
        ) {
            raiz = raiz.child(c);
        }
        if let Some(c) = self.guia_dica_vista(&mut Desenho { v: &v, cx }, lay.barra_em_cima) {
            raiz = raiz.child(c);
        }
        if let Some(c) = voo {
            raiz = raiz.child(c);
        }
        if let Some(c) = capa_cheia {
            raiz = raiz.child(c);
        }
        if let Some(m) = menu_ctx {
            raiz = raiz.child(m);
        }
        if let Some(d) = dialogo {
            raiz = raiz.child(d);
        }
        // nas boas-vindas, o menu (o de idiomas) é delas: vai por cima
        let (suspenso, suspenso_bv) = if boas_vindas.is_some() {
            (None, suspenso)
        } else {
            (suspenso, None)
        };
        if let Some(s) = suspenso {
            raiz = raiz.child(s);
        }
        if let Some(s) = soltar {
            raiz = raiz.child(s);
        }
        if let Some(pal) = paleta {
            raiz = raiz.child(pal);
        }
        if let Some(b) = boas_vindas {
            raiz = raiz.child(b);
        }
        if let Some(s) = suspenso_bv {
            raiz = raiz.child(s);
        }
        let _ = point(px(0.0), px(0.0));
        raiz
    }
}

impl Casca {
    /// A largura da lateral: a arrastada pelo usuário ou a do layout.
    pub(crate) fn lateral_w(&self) -> f32 {
        self.lateral
            .largura
            .unwrap_or_else(|| crate::layout::atual().largura_lateral)
            .clamp(LATERAL_MIN, LATERAL_MAX)
    }

    pub(crate) fn soltar_arrasto(&mut self, cx: &mut Context<Self>) {
        if self.lateral.arrastando.take().is_some() {
            self.salvar();
        }
        if let Some(f) = self.barra.arrastando_busca.take()
            && let Some(d) = self.duracao()
        {
            self.pular_arrastando(f64::from(f) * d);
        }
        if self.config.arrastando_ajuste.is_some() {
            self.soltar_ajuste();
        }
        if self.config.eq_arrasto.is_some() {
            self.soltar_eq();
        }
        if self.barra.arrastando_volume {
            self.barra.arrastando_volume = false;
            let vol = (self.inst.volume * 100.0).round() as u8;
            let _ = self.motor.mudar_config(|c| c.audio.volume = vol);
        }
        cx.notify();
    }
}

/// R7.11: o leitor de tela (AccessKit) só enxerga o que tem papel. Os botões levam o papel e um nome;
/// o atalho que a dica mostra entre parênteses vira `aria_keyshortcuts`, não parte do nome.
pub(crate) trait Acessivel: StatefulInteractiveElement + Sized {
    /// Também entra na ordem do Tab, com o anel de foco do design (2 px no acento, afastado 2 px),
    /// que só aparece quando se chega pelo teclado.
    fn botao_a11y(self, rotulo: impl Into<SharedString>) -> Self {
        self.com_papel(Role::Button, rotulo).focavel()
    }
    fn focavel(self) -> Self {
        self.tab_index(0).focus_visible(|mut s| {
            s.box_shadow = Some(anel_de_foco());
            s
        })
    }
    fn com_papel(self, papel: Role, rotulo: impl Into<SharedString>) -> Self {
        let r: SharedString = rotulo.into();
        let (nome, atalho) = separar_atalho(&r);
        let e = self.role(papel).aria_label(nome);
        match atalho {
            Some(a) => e.aria_keyshortcuts(a),
            None => e,
        }
    }
}
impl<E: StatefulInteractiveElement> Acessivel for E {}

thread_local! {
    /// (acento, fundo) do tema em uso, para o anel de foco (a raiz atualiza a cada quadro).
    static CORES_FOCO: std::cell::Cell<(Hsla, Hsla)> = std::cell::Cell::new((hsla([0.0, 0.0, 0.5, 1.0]), hsla([0.0, 0.0, 0.0, 1.0])));
}

/// O anel de foco: o vão na cor do fundo e, por fora dele, o anel no acento.
pub(crate) fn anel_de_foco() -> Vec<BoxShadow> {
    let (acento, fundo) = CORES_FOCO.with(|c| c.get());
    let vao = t().medida("stroke-focus-gap");
    let anel = t().medida("stroke-focus-ring");
    vec![
        BoxShadow::new(px(0.0), px(0.0), acento).spread_radius(px(vao + anel)),
        BoxShadow::new(px(0.0), px(0.0), fundo).spread_radius(px(vao)),
    ]
}

thread_local! {
    /// A dica de cada campo de texto (tirada do campo: a biblioteca a desenha cortada quando não cabe).
    static DICAS: std::cell::RefCell<std::collections::HashMap<gpui_kit::EntityId, SharedString>> = Default::default();
}

/// Um campo de texto sem moldura. A dica que não cabe termina em reticências, e continua inteira para o leitor de tela.
#[derive(IntoElement)]
pub(crate) struct Entrada {
    ent: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    limpavel: bool,
    secreto: bool,
    cor: gpui_kit::Hsla,
}

impl Entrada {
    pub(crate) fn nova(ent: &gpui_kit::Entity<gpui_kit::component::input::InputState>, v: &V) -> Self {
        Self {
            ent: ent.clone(),
            limpavel: false,
            secreto: false,
            cor: v.tenue(),
        }
    }
    /// Com o "x" que apaga o texto.
    pub(crate) fn limpavel(mut self) -> Self {
        self.limpavel = true;
        self
    }
    /// Com o olho que mostra ou esconde o que foi digitado.
    pub(crate) fn secreto(mut self, sim: bool) -> Self {
        self.secreto = sim;
        self
    }
}

impl RenderOnce for Entrada {
    fn render(self, window: &mut Window, cx: &mut gpui_kit::App) -> impl IntoElement {
        let id = self.ent.entity_id();
        let dica = self.ent.read(cx).presentation().placeholder().clone();
        if !dica.is_empty() {
            DICAS.with_borrow_mut(|d| d.insert(id, dica));
            self.ent.update(cx, |s, cx| s.set_placeholder("", window, cx));
        }
        let dica = DICAS.with_borrow(|d| d.get(&id).cloned()).unwrap_or_default();
        let vazio = self.ent.read(cx).value().is_empty();
        let mut campo = Input::new(&self.ent)
            .appearance(false)
            .bordered(false)
            .cleanable(self.limpavel)
            .aria_label(dica.clone());
        if self.secreto {
            campo = campo.mask_toggle();
        }
        div().relative().w_full().min_w_0().child(campo).when(vazio, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    // o olho fica à direita da dica
                    .when(self.secreto, |d| d.right(px(28.0)))
                    .flex()
                    .items_center()
                    .child(div().flex_1().min_w_0().truncate().text_color(self.cor).child(dica)),
            )
        })
    }
}

/// "Tocar (Espaço)" → ("Tocar", Some("Espaço")).
pub(crate) fn separar_atalho(r: &str) -> (String, Option<String>) {
    match r.rfind(" (") {
        Some(i) if r.ends_with(')') => (r[..i].to_string(), Some(r[i + 2..r.len() - 1].to_string())),
        _ => (r.to_string(), None),
    }
}

pub(crate) const LATERAL_MIN: f32 = 200.0;
pub(crate) const LATERAL_MAX: f32 = 520.0;

#[cfg(test)]
mod testes_artistas {
    #[test]
    fn nome_que_nao_se_ve_nao_conta() {
        let desconhecido = i18n::tr!("Artista desconhecido");
        for s in ["", ";", "; ;", ";\u{200B};", ";\u{FEFF};;\u{2060} ;"] {
            assert_eq!(super::artistas(s), desconhecido, "{s:?}");
        }
        assert_eq!(super::artistas(";\u{200B};;Ana;;Bia;"), "Ana, Bia");
    }
}

#[cfg(test)]
mod testes_a11y {
    #[test]
    fn atalho_sai_do_nome() {
        assert_eq!(
            super::separar_atalho("Tocar (Espaço)"),
            ("Tocar".into(), Some("Espaço".into()))
        );
        assert_eq!(super::separar_atalho("Fila"), ("Fila".into(), None));
    }
}
