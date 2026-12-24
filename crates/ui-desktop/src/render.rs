//! O desenho da casca. Tudo que se mexe anda por molas (design system, seção 5); cores e medidas vêm
//! dos tokens.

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
pub(crate) use crate::app::{Acao, Casca, ModoTema, Tela, tempo};
pub(crate) use crate::assets::icone;
pub(crate) use crate::cor::{self, Cor, com_alfa, hsla};
pub(crate) use crate::tokens::{Degrau, Papeis, t};

pub(crate) mod arrastar;
pub(crate) mod atalhos;
pub(crate) mod boas_vindas;
pub(crate) mod colecao;
pub use colecao::COLUNAS;
pub(crate) mod aparelhos;
pub(crate) mod buscar;
pub(crate) mod config;
pub(crate) mod filtros_faixas;
pub(crate) mod letras_massa;
pub(crate) mod populares;
pub(crate) use filtros_faixas::AcaoFacetas;
pub(crate) use letras_massa::AcaoLetras;
pub(crate) mod esteira;
pub(crate) mod guia;
pub(crate) mod inicio;
pub(crate) mod lateral;
pub(crate) mod mini;
pub(crate) mod notificacoes;
pub(crate) mod paginas;
pub(crate) mod playlists;
pub(crate) mod plugins;
pub(crate) mod topo;
pub use inicio::Prateleiras;
pub(crate) mod repetidas;
pub(crate) mod saidas;
pub(crate) mod servicos;
pub(crate) mod slsk;
pub(crate) mod slsk_cfg;
pub(crate) mod social;
pub(crate) mod spotify;
pub(crate) mod tocando;
pub(crate) mod verificacoes;
pub(crate) mod verificador;
pub(crate) mod visual;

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
    pub(crate) fn tema_dos_componentes(&self, v: &V, cx: &mut Context<Self>) {
        let th = Theme::global_mut(cx);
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
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn botao_icone(
        &mut self,
        id: &'static str,
        nome: &str,
        tamanho: f32,
        ativo: bool,
        dica: &'static str,
        v: &V,
        cx: &mut Context<Self>,
        acao: Acao,
    ) -> Stateful<Div> {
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
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |me, _, _, cx| {
                    me.alvo(&format!("p_{id}"), "snappy", 0.92);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |me, _, _, cx| {
                    me.alvo(&format!("p_{id}"), "snappy", 1.0);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |me, e, w, cx| {
                me.anotar_clique(e);
                me.executar(&acao, w, cx);
            }))
    }

    /// R7.11: o botão direito sobre a capa ou o nome abre o menu curto da esteira (completar,
    /// discografia, versão melhor). No celular é o dedo segurado.
    pub(crate) fn com_esteira(
        d: Stateful<Div>,
        alvo: Option<crate::esteira_ui::AlvoEsteira>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        match alvo {
            None => d,
            Some(a) => d.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |me, e: &MouseDownEvent, _, cx| {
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
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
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
                .on_click(cx.listener(move |me, e: &gpui_kit::ClickEvent, w, cx| {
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
    #[allow(
        clippy::too_many_arguments,
        reason = "um botão do design system; os parâmetros são o próprio desenho"
    )]
    pub(crate) fn botao(
        &mut self,
        id: &'static str,
        nome_icone: Option<&'static str>,
        rotulo: impl Into<SharedString>,
        primario: bool,
        v: &V,
        cx: &mut Context<Self>,
        acao: Acao,
    ) -> Stateful<Div> {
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
            let anel = self.guia_anel(v, cx);
            d = d.relative().shadow(anel).child(self.guia_medir());
        }
        if let Some(n) = nome_icone {
            d = d.child(ico(n, 16.0, frente));
        }
        let rotulo: SharedString = rotulo.into();
        d.botao_a11y(rotulo.clone())
            .child(div().min_w_0().truncate().child(rotulo))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |me, _, _, cx| {
                    me.alvo(&format!("p_{id}"), "snappy", 0.96);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |me, _, _, cx| {
                    me.alvo(&format!("p_{id}"), "snappy", 1.0);
                    if me.guia_destaca(id) {
                        me.guia_apagar_destaque();
                    }
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |me, e, w, cx| {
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

    pub(crate) fn pagina(&mut self, tl: Tela, p: f32, v: &V, largura: f32, altura: f32, cx: &mut Context<Self>) -> Div {
        self.pagina_baixa = altura < 520.0;
        match tl {
            Tela::Inicio => self.tela_inicio(p, v, largura, cx),
            Tela::Buscar => self.tela_buscar(p, v, largura, cx),
            Tela::Descobrir => self.tela_descobrir(p, v, largura, altura, cx),
            // nada carregado: o "Tocando agora" vira a página de início
            Tela::Tocando if self.atual.is_none() => self.tela_inicio(p, v, largura, cx),
            Tela::Tocando => self.tela_tocando(p, v, largura, altura, cx),
            Tela::Config => self.tela_config(p, v, cx),
            Tela::Playlists => {
                let pg = self.tela_playlists(p, v, largura, cx);
                self.com_fichas(tl, pg, v, cx)
            }
            Tela::Soulseek => self.tela_soulseek(p, v, largura, cx),
            Tela::Comunidade => self.tela_comunidade(p, v, largura, cx),
            Tela::Esteira => self.tela_esteira(p, v, largura, cx),
            Tela::Aparelhos => self.tela_aparelhos(p, v, largura, cx),
            Tela::Estatisticas => self.tela_estatisticas(p, v, largura, cx),
            Tela::Feedback => self.tela_feedback(p, v, largura, cx),
            Tela::Spotify => self.tela_spotify(p, v, cx),
            Tela::Verificador => self.tela_verificador(p, v, altura, cx),
            Tela::Plugins => self.tela_plugins(p, v, cx),
            Tela::Repetidas => self.tela_repetidas(p, v, cx),
            Tela::Verificacoes => self.tela_verificacoes(p, v, cx),
            Tela::Notificacoes => self.tela_notificacoes(p, v, cx),
            Tela::Guia => self.tela_guia(p, v, cx),
            Tela::Albuns | Tela::Artistas | Tela::Generos | Tela::Faixas | Tela::Pastas => {
                let pg = self.tela_colecao(tl, p, v, largura, altura, cx);
                if self.detalhe.is_none() && tl != Tela::Pastas {
                    self.com_fichas(tl, pg, v, cx)
                } else {
                    pg
                }
            }
        }
    }

    // ------------------------------------------------------------------ barra de reprodução

    /// As ilhas (visualizador e progresso) são pintadas por cima de tudo; o que cobre a janela inteira
    /// (a capa cheia, um diálogo) as esconde, senão a barra de baixo vaza através dele.
    pub(crate) fn ilhas_cobertas(&self) -> bool {
        self.capa_cheia || self.listas.dialogo.is_some() || self.boas_vindas.is_some()
    }

    /// R8.9: diz à ilha do progresso o que pintar; se mudou, acorda a ilha.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn publicar_prog(
        &mut self,
        ativo: bool,
        frac: f32,
        texto: String,
        picos: Option<Arc<core_audio::onda::Onda>>,
        cresce: f32,
        hb: f32,
        grossura: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) {
        let ativo = ativo && !self.ilhas_cobertas();
        let novo = {
            let e = self.prog_estado.borrow();
            crate::ilhas::EstadoProg {
                ativo,
                trilha: e.trilha,
                rotulo: e.rotulo,
                frac,
                texto,
                picos,
                cresce,
                hb,
                grossura,
                feito: v.ac(),
                botao: hsla(v.p.text),
                texto_cor: v.tenue(),
                escuro: self.escuro(),
            }
        };
        if self.prog_estado.borrow().igual(&novo) {
            return;
        }
        *self.prog_estado.borrow_mut() = novo;
        if let Some(p) = self.prog.clone() {
            cx.defer(move |cx| {
                let _ = p.update(cx, |_, cx| cx.notify());
            });
        }
    }

    pub(crate) fn barra(&mut self, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        use crate::barra_ui::AcaoBarra;
        let tocando = self.inst.estado == Estado::Tocando;
        let dur = self.duracao();
        let pos = self
            .arrastando_busca
            .map_or(self.inst.posicao, |f| f as f64 * dur.unwrap_or(0.0));
        let frac = dur.map_or(0.0, |d| (pos / d).clamp(0.0, 1.0)) as f32;
        self.tique_da_barra(tocando, cx);
        let (onda_ligada, grossas) = {
            let i = &self.motor.config().interface;
            (i.barra_onda, i.barras_grossas)
        };
        // larguras: abaixo de 1180 px o selo e a rádio/letra vão para o "Mais"; abaixo de 980, o volume vira só o botão
        let estreita = largura < 1180.0;
        let apertada = largura < 980.0;

        // ---------------------------------------------------------------- centro: capa e faixa
        let tt = self.v("titulo", 1.0);
        let atual = self.atual.clone();
        let (titulo, art, album) = atual
            .as_ref()
            .map(|a| (a.titulo.clone(), artistas(&a.artistas), a.album.clone()))
            .unwrap_or_else(|| {
                (
                    tr!("Nada tocando").into(),
                    tr!("Ctrl K para buscar").into(),
                    String::new(),
                )
            });
        let id_atual = atual.as_ref().map(|a| a.id);
        let primeiro_artista = atual
            .as_ref()
            .and_then(|a| core_library::delimitado::de_delimitado(&a.artistas).into_iter().next());
        let link = |id: &'static str, texto: String, h: Hsla, acao: Option<Acao>, cx: &mut Context<Self>| {
            use crate::esteira_ui::AlvoEsteira;
            let alvo = match &acao {
                Some(Acao::AbrirArtistaDoNome(n)) => Some(AlvoEsteira::Artista(n.clone())),
                Some(Acao::AbrirAlbumDaFaixa(id)) => Some(AlvoEsteira::AlbumDaFaixa(*id)),
                _ => id_atual.map(AlvoEsteira::Faixa),
            };
            let tem = acao.is_some();
            Self::com_esteira(
                div()
                    .id(id)
                    .min_w_0()
                    .truncate()
                    .text_color(h)
                    .when(tem, |d| d.cursor_pointer().hover(|s| s.underline()))
                    // são três links em duas linhas de texto; com o dedo, "Tocando agora" leva ao artista e ao álbum
                    .alvo_livre("links da faixa que toca; a tela Tocando tem os mesmos, maiores")
                    .child(texto),
                alvo,
                cx,
            )
            .when_some(acao, |d, a| {
                d.on_click(cx.listener(move |me, _, w, cx| me.executar(&a, w, cx)))
            })
        };
        let linha2 = div()
            .flex()
            .min_w_0()
            .gap(px(4.0))
            .child(
                link(
                    "barra_artista",
                    art,
                    v.fraco(),
                    primeiro_artista.map(Acao::AbrirArtistaDoNome),
                    cx,
                )
                .flex_shrink_0()
                .max_w(relative(0.6)),
            )
            .when(!album.is_empty(), |d| {
                d.child(div().flex_none().text_color(v.tenue()).child("·")).child(
                    link(
                        "barra_album",
                        album,
                        v.fraco(),
                        id_atual.map(Acao::AbrirAlbumDaFaixa),
                        cx,
                    )
                    .flex_1(),
                )
            });
        let mut textos = div().relative().flex_1().min_w_0().h(px(40.0)).child(
            div()
                .absolute()
                .top(px(4.0 * (1.0 - tt)))
                .w_full()
                .opacity(tt)
                .flex()
                .flex_col()
                .child(
                    tipo(div(), t().tipo.body)
                        .font_weight(peso(600.0))
                        .flex()
                        .min_w_0()
                        .child(link(
                            "barra_titulo",
                            titulo,
                            v.texto(),
                            id_atual.map(|_| Acao::Ir(Tela::Tocando)),
                            cx,
                        )),
                )
                .child(tipo(div(), t().tipo.callout).child(linha2)),
        );
        if let Some((ta, aa)) = self.titulo_anterior.clone()
            && tt < 1.0
        {
            textos = textos.child(
                div()
                    .absolute()
                    .top(px(-4.0 * tt))
                    .w_full()
                    .opacity(1.0 - tt)
                    .flex()
                    .flex_col()
                    .child(tipo(div(), t().tipo.body).font_weight(peso(600.0)).truncate().child(ta))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.fraco())
                            .truncate()
                            .child(artistas(&aa)),
                    ),
            );
        }
        let capa_hash = atual.as_ref().and_then(|a| a.capa.clone());
        let centro = div().flex_1().min_w_0().flex().items_center().justify_center().child(
            div()
                .w_full()
                .max_w(px((largura * 0.34).clamp(460.0, 760.0)))
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(Self::com_esteira(
                    div()
                        .id("barra_capa")
                        .relative()
                        .flex_none()
                        .opacity(if self.voo.is_some() { 0.0 } else { 1.0 })
                        .child({
                            let c = self.caixa_capa_barra.clone();
                            canvas(move |b, _, _| c.set(b), |_, _, _, _| {}).absolute().size_full()
                        })
                        .rounded(px(t().raio.small))
                        .shadow(sombra(2, self.escuro()))
                        .cursor_pointer()
                        .child(self.capa(capa_hash.as_deref(), 52.0, t().raio.small, v))
                        .tooltip(|w, cx| Tooltip::new(tr!("Abrir Tocando agora")).build(w, cx))
                        .botao_a11y(tr!("Abrir Tocando agora"))
                        .on_click(cx.listener(|me, _, _, cx| {
                            me.ir(Tela::Tocando);
                            cx.notify();
                        })),
                    id_atual.map(crate::esteira_ui::AlvoEsteira::Faixa),
                    cx,
                ))
                .child(textos)
                .when_some(self.visualizador(v, cx), |d, e| d.child(e)),
        );

        // ---------------------------------------------------------------- esquerda: controles e onda
        let pr = self.v("p_play", 1.0);
        let hp = self.v("h_play", 0.0);
        let lado = 38.0 * pr;
        let play = div()
            .id("play")
            .size(px(40.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(px(lado))
                    .rounded_full()
                    .bg(hsla(cor::misturar(v.acento, v.sobre_ui, 0.08 * hp)))
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(4.0 + 3.0 * hp), v.ac_a(0.30 + 0.15 * hp))
                            .blur_radius(px(14.0 + 6.0 * hp)),
                    ])
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(if tocando { "pause" } else { "play" }, 17.0 * pr, V::h(v.sobre_ui))),
            )
            .cursor_pointer()
            .tooltip(move |w, cx| {
                Tooltip::new(if tocando {
                    tr!("Pausar (Espaço)")
                } else {
                    tr!("Tocar (Espaço)")
                })
                .build(w, cx)
            })
            .botao_a11y(if tocando {
                tr!("Pausar (Espaço)")
            } else {
                tr!("Tocar (Espaço)")
            })
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_play", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|me, _, _, cx| {
                    me.alvo("p_play", "snappy", 0.9);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|me, _, _, cx| {
                    me.alvo("p_play", "snappy", 1.0);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::TocarPausar, w, cx)));
        let repetir_icone = if self.inst.repetir == Repetir::Uma {
            "repeat-1"
        } else {
            "repeat"
        };
        let aleatorio = self.inst.aleatorio;
        let repetir_ativo = self.inst.repetir != Repetir::Desligado;
        let b_alea = self.botao_icone(
            "alea",
            "shuffle",
            16.0,
            aleatorio,
            tr!("Aleatório (Ctrl S)"),
            v,
            cx,
            Acao::AlternarAleatorio,
        );
        let b_ant = self.botao_icone(
            "ant",
            "skip-back",
            18.0,
            false,
            tr!("Anterior (Ctrl ←)"),
            v,
            cx,
            Acao::Anterior,
        );
        let b_prox = self.botao_icone(
            "prox",
            "skip-forward",
            18.0,
            false,
            tr!("Próxima (Ctrl →)"),
            v,
            cx,
            Acao::Proxima,
        );
        let b_rep = self.botao_icone(
            "rep",
            repetir_icone,
            16.0,
            repetir_ativo,
            tr!("Repetir (Ctrl R)"),
            v,
            cx,
            Acao::CiclarRepetir,
        );
        let b_parar = self
            .motor
            .config()
            .interface
            .botao_parar
            .then(|| self.botao_icone("parar", "square", 15.0, false, tr!("Parar"), v, cx, Acao::Parar));
        // R7.13: a ordem e a presença dos controles vêm do layout
        let lay = crate::layout::atual();
        let mut pecas_ctl: Vec<(&str, AnyElement)> = vec![
            ("aleatorio", b_alea.into_any_element()),
            ("anterior", b_ant.into_any_element()),
            ("tocar", play.into_any_element()),
            ("proxima", b_prox.into_any_element()),
            ("repetir", b_rep.into_any_element()),
        ];
        if let Some(b) = b_parar {
            pecas_ctl.push(("parar", b.into_any_element()));
        }
        let controles = div()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .children(ordenar_pecas(&lay.controles, pecas_ctl));

        // linha do tempo: a forma de onda da faixa quando a análise já chegou; senão, a linha (ou a senoide)
        let hb = self
            .v("h_busca", 0.0)
            .max(if self.arrastando_busca.is_some() { 1.0 } else { 0.0 });
        let picos = self.onda_atual();
        let cresce = self.v("onda_real", 0.0);
        let com_picos = picos.is_some();
        let alt_busca = alvo(if com_picos { 20.0 } else { 18.0 });
        let base = if grossas { 7.0 } else { 4.0 };
        let grossura = base + 2.0 * hb;
        let amp_alvo = if onda_ligada && !com_picos && tocando && self.arrastando_busca.is_none() {
            1.0
        } else {
            0.0
        };
        self.alvo("onda", "gentle", amp_alvo);
        let amp = self.v("onda", amp_alvo) * if grossas { 3.2 } else { 2.6 };
        let com_onda = !com_picos && onda_ligada && amp > 0.05;
        // R8.9: sem a senoide, a parte tocada, o botão e o relógio são da ilha `Progresso`
        let ilha = !com_onda && self.prog.is_some();
        self.publicar_prog(ilha, frac, tempo(pos), picos.clone(), cresce, hb, grossura, v, cx);
        let frac_casca = if ilha { 0.0 } else { frac };
        let hb_casca = if ilha { 0.0 } else { hb };
        let fase = if self.reduzido { 0.0 } else { visual::fase_onda() };
        let cor_onda = v.ac();
        let resto = hsla(com_alfa(v.p.text, 0.20 + 0.08 * hb));
        let cel = self.busca_bounds.clone();
        let (prog_c, prog_e) = (self.prog_estado.clone(), self.prog.clone());
        let meio_y = alt_busca / 2.0;
        let busca = div()
            .id("busca")
            .relative()
            .flex_1()
            .h(px(alt_busca))
            .cursor_pointer()
            .com_papel(Role::Slider, tr!("Posição na música"))
            .aria_value(tempo(pos))
            .aria_numeric_value(pos)
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(dur.unwrap_or(0.0))
            .focavel()
            .arrasta_com_o_dedo(gpui_kit::acesso::ArrastoDoDedo::Horizontal)
            .on_key_down(cx.listener(|me, ev: &KeyDownEvent, w, cx| {
                if let (Some(d), Some(dur)) = (crate::acesso_ui::passo_da_tecla(ev), me.duracao()) {
                    cx.stop_propagation();
                    let s = (me.inst.posicao + f64::from(d) * 5.0).clamp(0.0, dur);
                    me.executar(&Acao::BuscarPara(s), w, cx);
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |b, _, cx| {
                        cel.set(b);
                        let mut e = prog_c.borrow_mut();
                        if e.trilha != Some(b) {
                            e.trilha = Some(b);
                            if let Some(p) = prog_e.clone() {
                                cx.defer(move |cx| {
                                    let _ = p.update(cx, |_, cx| cx.notify());
                                });
                            }
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .when_some(picos, |d, o| {
                d.child(
                    canvas(
                        |_, _, _| {},
                        move |b, _, w, _| {
                            let n = ((f32::from(b.size.width) / 4.0) as usize).clamp(24, 200);
                            let p = o.em(n);
                            visual::pintar_picos(b, &p, frac_casca, cresce, -1.0, cor_onda, resto, w);
                        },
                    )
                    .absolute()
                    .size_full(),
                )
            })
            .when(!com_picos, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(meio_y - grossura / 2.0))
                        .h(px(grossura))
                        .rounded_full()
                        .bg(hsla(com_alfa(v.p.text, 0.12)))
                        .when(!com_onda && !ilha, |d| {
                            d.child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac()))
                        }),
                )
            })
            .when(com_onda, |d| {
                d.child(
                    canvas(
                        |_, _, _| {},
                        move |b, _, w, _| visual::pintar_onda(b, frac, grossura, amp, fase, cor_onda, w),
                    )
                    .absolute()
                    .size_full(),
                )
            })
            .when(hb_casca > 0.01, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(relative(frac_casca))
                        .top(px(meio_y - if com_picos { 9.0 * hb } else { 6.0 * hb }))
                        .ml(px(if com_picos { -1.5 * hb } else { -6.0 * hb }))
                        .w(px(if com_picos { 3.0 * hb } else { 12.0 * hb }))
                        .h(px(if com_picos { 18.0 * hb } else { 12.0 * hb }))
                        .rounded_full()
                        .bg(hsla(v.p.text))
                        .shadow(sombra(2, true)),
                )
            })
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_busca", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|me, ev: &MouseDownEvent, _, cx| {
                    if me.duracao().is_some() {
                        me.arrastando_busca = Some(fracao(&me.busca_bounds.get(), ev.position.x));
                        cx.notify();
                    }
                }),
            );
        // retorno R9, item 21: a largura dos tempos segue a duração ("1:02:34" não cabe em 40 px)
        let w_tempo = if dur.is_some_and(|d| d >= 3600.0) { 56.0 } else { 40.0 };
        let tempo_txt = |s: String| {
            tipo(div(), t().tipo.caption)
                .w(px(w_tempo))
                .flex_none()
                .text_color(v.tenue())
                .font_features(tnum())
                .child(s)
        };
        let esquerda = div()
            .w(px(lado_barra(largura)))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2.0))
            .child(controles)
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(if ilha {
                        // o relógio é pintado pela ilha; aqui fica a caixa (e onde ela está)
                        let c = self.prog_estado.clone();
                        let prog = self.prog.clone();
                        tempo_txt(String::new()).relative().h(px(t().tipo.caption.linha)).child(
                            canvas(
                                move |b, _, cx| {
                                    let mut e = c.borrow_mut();
                                    if e.rotulo != Some(b) {
                                        e.rotulo = Some(b);
                                        if let Some(p) = prog.clone() {
                                            cx.defer(move |cx| {
                                                let _ = p.update(cx, |_, cx| cx.notify());
                                            });
                                        }
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                        )
                    } else {
                        tempo_txt(tempo(pos))
                    })
                    .child(busca)
                    .child(
                        tempo_txt(dur.map(tempo).unwrap_or_else(|| "–:––".into()))
                            .flex()
                            .justify_end(),
                    ),
            );

        // ---------------------------------------------------------------- direita: ações
        let selo = (!estreita).then(|| self.inst.saida.clone()).flatten().map(|s| {
            let f = s.formato;
            let khz = format!("{:.1}", f.taxa as f64 / 1000.0);
            let khz = khz.strip_suffix(".0").unwrap_or(&khz).replace('.', i18n::virgula());
            let bits = match f.amostra {
                TipoAmostra::Int { bits, .. } => format!("{bits}/"),
                TipoAmostra::F32 => String::new(),
            };
            let (cor_s, texto, icone_s, nome) = if s.bitperfect {
                (t().tom_ok, format!("{bits}{khz}"), "shield-check", tr!("Bit-perfect"))
            } else if f.exclusivo {
                (v.p.text_muted, format!("{bits}{khz}"), "speaker", tr!("Exclusivo"))
            } else {
                (v.p.text_faint, format!("{khz} kHz"), "speaker", tr!("Compartilhado"))
            };
            let dica: SharedString = format!(
                "{nome}: {}",
                s.caminho.iter().map(|e| e.rotulo()).collect::<Vec<_>>().join("  →  ")
            )
            .into();
            tipo(div(), t().tipo.caption)
                .id("selo")
                .h(px(24.0))
                .px(px(8.0))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(5.0))
                .rounded_full()
                .bg(hsla(com_alfa(cor_s, 0.12)))
                .text_color(hsla(cor_s))
                .font_weight(peso(600.0))
                .font_features(tnum())
                .cursor_pointer()
                .child(ico(icone_s, 12.0, hsla(cor_s)))
                .child(texto)
                .botao_a11y(dica.clone())
                .tooltip(move |w, cx| Tooltip::new(dica.clone()).build(w, cx))
                .on_click(cx.listener(|me, _, _, cx| {
                    me.ir(Tela::Tocando);
                    cx.notify();
                }))
        });
        let amei = atual.as_ref().map(|a| a.caminho.clone()).map(|c| {
            let (_, amada) = self.avaliacao_de(&c);
            self.coracao_el("barra_amei", vec![c], amada, 16.0, v, cx)
        });
        let b_playlist = self.botao_icone(
            "barra_playlist",
            "list-plus",
            16.0,
            false,
            tr!("Adicionar à playlist"),
            v,
            cx,
            Acao::Barra(AcaoBarra::Playlist),
        );
        let radio = self.radio.as_ref().map(|r| r.nome.clone());
        let b_radio = (!estreita).then(|| {
            self.botao_icone(
                "barra_radio",
                "radio-tower",
                16.0,
                radio.is_some(),
                if radio.is_some() {
                    tr!("Rádio ligada: clique para desligar")
                } else {
                    tr!("Começar rádio desta faixa")
                },
                v,
                cx,
                Acao::Barra(AcaoBarra::Radio),
            )
        });
        let b_letra = (!estreita).then(|| {
            self.botao_icone(
                "barra_letra",
                "mic-vocal",
                16.0,
                self.letra_flutuante,
                tr!("Letra (Ctrl L)"),
                v,
                cx,
                Acao::Barra(AcaoBarra::Letra),
            )
        });
        let no_tocando = self.tela == Tela::Tocando;
        let painel = self.painel;
        let b_fila = self.botao_icone(
            "barra_fila",
            "list-music",
            16.0,
            no_tocando && painel == crate::app::Painel::Fila,
            tr!("Fila (Ctrl Q)"),
            v,
            cx,
            Acao::Painel(crate::app::Painel::Fila),
        );
        let b_disp = self.botao_icone(
            "barra_disp",
            "monitor-speaker",
            16.0,
            self.tela == Tela::Aparelhos,
            tr!("Dispositivos"),
            v,
            cx,
            Acao::Ir(Tela::Aparelhos),
        );
        let vol = if self.inst.mudo { 0.0 } else { self.inst.volume };
        let icone_vol = if vol == 0.0 {
            "volume-x"
        } else if vol < 0.5 {
            "volume-1"
        } else {
            "volume-2"
        };
        let hv = self.v("h_vol", 0.0).max(if self.arrastando_volume { 1.0 } else { 0.0 });
        let celv = self.volume_bounds.clone();
        let base_vol = if grossas { 7.0 } else { 4.0 };
        let alt_vol = alvo(18.0);
        let b_mudo = self.botao_icone(
            "mudo",
            icone_vol,
            16.0,
            false,
            tr!("Sem som"),
            v,
            cx,
            Acao::AlternarMudo,
        );
        let volume = (!apertada).then(|| {
            div()
                .id("volume")
                .relative()
                .w(px(if alvo(0.0) > 0.0 { 120.0 } else { 88.0 }))
                .h(px(alt_vol))
                .cursor_pointer()
                .com_papel(Role::Slider, tr!("Volume"))
                .aria_value(format!("{:.0}%", vol * 100.0))
                .aria_numeric_value(f64::from(vol * 100.0))
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(100.0)
                .focavel()
                .on_key_down(cx.listener(|me, ev: &KeyDownEvent, _, cx| {
                    if let Some(d) = crate::acesso_ui::passo_da_tecla(ev) {
                        cx.stop_propagation();
                        me.definir_volume(me.inst.volume + d * 0.05);
                        cx.notify();
                    }
                }))
                .child(
                    canvas(move |b, _, _| celv.set(b), |_, _, _, _| {})
                        .absolute()
                        .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(alt_vol / 2.0 - (base_vol / 2.0 + hv)))
                        .h(px(base_vol + 2.0 * hv))
                        .rounded_full()
                        .bg(hsla(com_alfa(v.p.text, 0.12)))
                        .child(div().h_full().w(relative(vol)).rounded_full().bg(hsla(cor::misturar(
                            v.p.text_muted,
                            v.acento,
                            hv,
                        )))),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(vol))
                        .top(px(alt_vol / 2.0 - 6.0 * hv))
                        .ml(px(-6.0 * hv))
                        .size(px(12.0 * hv))
                        .rounded_full()
                        .bg(hsla(v.p.text)),
                )
                .on_hover(cx.listener(|me, e: &bool, _, cx| {
                    me.alvo("h_vol", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|me, ev: &MouseDownEvent, _, cx| {
                        me.arrastando_volume = true;
                        let f = fracao(&me.volume_bounds.get(), ev.position.x);
                        me.definir_volume(f);
                        cx.notify();
                    }),
                )
                .arrasta_com_o_dedo(gpui_kit::acesso::ArrastoDoDedo::Horizontal)
                .on_scroll(cx.listener(|me, ev: &gpui_kit::ScrollEvent, w, cx| {
                    // passar o dedo por cima rolando a tela não é girar a roda
                    if w.last_input_was_touch() {
                        return;
                    }
                    let d = f32::from(ev.delta.pixel_delta(px(20.0)).y);
                    let v = me.inst.volume + d.signum() * 0.05;
                    me.definir_volume(v);
                    cx.notify();
                }))
        });
        let b_mais = self.botao_icone(
            "barra_mais",
            "ellipsis",
            16.0,
            false,
            tr!("Mais"),
            v,
            cx,
            Acao::Barra(AcaoBarra::Mais),
        );
        let b_expandir = self.botao_icone(
            "barra_expandir",
            if no_tocando { "minimize-2" } else { "maximize-2" },
            15.0,
            no_tocando,
            if no_tocando {
                tr!("Voltar")
            } else {
                tr!("Tocando agora")
            },
            v,
            cx,
            if no_tocando {
                Acao::Voltar
            } else {
                Acao::Ir(Tela::Tocando)
            },
        );
        let mut pecas_acao: Vec<(&str, AnyElement)> = Vec::new();
        if let Some(s) = selo {
            pecas_acao.push(("selo", s.into_any_element()));
        }
        if let Some(c) = amei {
            pecas_acao.push(("amei", div().ml(px(6.0)).child(c).into_any_element()));
        }
        pecas_acao.push(("playlist", b_playlist.into_any_element()));
        if let Some(b) = b_radio {
            pecas_acao.push(("radio", b.into_any_element()));
        }
        if let Some(b) = b_letra {
            pecas_acao.push(("letra", b.into_any_element()));
        }
        pecas_acao.push(("fila", b_fila.into_any_element()));
        pecas_acao.push(("dispositivos", b_disp.into_any_element()));
        // o volume é o botão de mudo e a barrinha juntos
        pecas_acao.push((
            "volume",
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(b_mudo)
                .children(volume)
                .into_any_element(),
        ));
        pecas_acao.push(("mais", b_mais.into_any_element()));
        pecas_acao.push(("expandir", b_expandir.into_any_element()));
        // as duas laterais com a mesma largura: o centro fica no meio da janela de verdade
        let direita = div()
            .flex_none()
            .min_w(px(lado_barra(largura)))
            .flex()
            .items_center()
            .flex_wrap()
            .justify_end()
            .gap(px(4.0))
            .children(ordenar_pecas(&lay.acoes, pecas_acao));

        // a barra pega a cor da capa enquanto toca e volta ao cinza na pausa
        self.alvo("barra_cor", "gentle", if tocando { 1.0 } else { 0.0 });
        let k = self.v("barra_cor", 0.0);
        let fundo = cor::misturar(v.p.surface, v.acento, (if self.escuro() { 0.16 } else { 0.10 }) * k);
        div()
            .relative()
            .h(px(altura_barra()))
            .flex_none()
            .w_full()
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(20.0))
            .bg(hsla(fundo))
            .map(|d| {
                if lay.barra_em_cima {
                    d.border_b_1()
                } else {
                    d.border_t_1()
                }
            })
            .border_color(hsla(com_alfa(cor::misturar(v.p.outline, v.acento, 0.4 * k), 0.7)))
            .children(ordenar_pecas(
                &lay.zonas,
                vec![
                    ("controles", esquerda.into_any_element()),
                    ("faixa", centro.into_any_element()),
                    ("acoes", direita.into_any_element()),
                ],
            ))
    }

    /// A letra flutuante (R7.3): um cartão sobre a barra, à direita, com a linha que toca e as vizinhas.
    pub(crate) fn cartao_letra(&mut self, v: &V, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        self.alvo("letra_flut", "snappy", if self.letra_flutuante { 1.0 } else { 0.0 });
        let a = self.v("letra_flut", 0.0);
        if a < 0.01 {
            return None;
        }
        let ms = (self.posicao_agora() * 1000.0) as u64;
        let (antes, agora, depois): (String, String, String) = match self.letra.as_ref().and_then(|(_, l)| l.clone()) {
            Some(l) => match &l.0 {
                core_meta::letras::Letra::Sincronizada(linhas) => {
                    let i = core_meta::letras::linha_em(linhas, ms);
                    let txt = |j: Option<usize>| {
                        j.and_then(|j| linhas.get(j))
                            .map(|x| {
                                if x.texto.trim().is_empty() {
                                    "♪".to_owned()
                                } else {
                                    x.texto.clone()
                                }
                            })
                            .unwrap_or_default()
                    };
                    match i {
                        Some(i) => (txt(i.checked_sub(1)), txt(Some(i)), txt(Some(i + 1))),
                        None => (String::new(), "♪".into(), txt(Some(0))),
                    }
                }
                core_meta::letras::Letra::Simples(linhas) => {
                    let mut it = linhas.iter().filter(|s| !s.trim().is_empty());
                    let um = it.next().cloned().unwrap_or_default();
                    let dois = it.next().cloned().unwrap_or_default();
                    (tr!("Letra sem tempos").into(), um, dois)
                }
            },
            None => (String::new(), tr!("Sem letra para esta faixa").into(), String::new()),
        };
        let linha = |s: String, forte: bool| {
            tipo(div(), if forte { t().tipo.headline } else { t().tipo.callout })
                .when(forte, |d| d.font_weight(peso(700.0)))
                .text_color(if forte { v.texto() } else { v.fraco() })
                .line_clamp(2)
                .text_ellipsis()
                .child(if s.is_empty() { " ".to_owned() } else { s })
        };
        Some(
            div()
                .id("letra_flutuante")
                .absolute()
                .occlude()
                .right(px(20.0))
                .bottom(px(altura_barra() + 12.0 - 10.0 * (1.0 - a)))
                .w(px(380.0))
                .opacity(a)
                .p(px(18.0))
                .rounded(px(t().raio.large))
                .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.14)))
                .border_1()
                .border_color(v.ac_a(0.25))
                .shadow(sombra(4, self.escuro()))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(ico("mic-vocal", 13.0, v.ac()))
                        .child(
                            tipo(div(), t().tipo.caption)
                                .flex_1()
                                .text_color(v.ac())
                                .font_weight(peso(600.0))
                                .child(tr!("Letra")),
                        )
                        .child(
                            div()
                                .id("letra_flut_fechar")
                                .botao_a11y(tr!("Fechar"))
                                .cursor_pointer()
                                .child(ico("x", 14.0, v.fraco()))
                                .on_click(cx.listener(|me, _, w, cx| {
                                    me.executar(&Acao::Barra(crate::barra_ui::AcaoBarra::Letra), w, cx)
                                })),
                        ),
                )
                .child(linha(antes, false))
                .child(linha(agora, true))
                .child(linha(depois, false)),
        )
    }

    // ------------------------------------------------------------------ paleta

    pub(crate) fn paleta_vista(&mut self, v: &V, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pv = self.v("paleta", 0.0);
        if pv <= 0.001 && !self.paleta_aberta {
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
        for (i, it) in self.itens_paleta.iter().enumerate() {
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
            let sel = i == self.sel;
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
                    .on_mouse_move(cx.listener(move |me, _: &MouseMoveEvent, _, cx| {
                        if me.sel != i {
                            me.sel = i;
                            me.alvo("paleta_sel", "snappy", i as f32);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.sel = i;
                        me.confirmar_paleta(w, cx);
                    }))
                    .into_any_element(),
            );
            y += LINHA;
        }
        let altura_lista = (y + 4.0).min(420.0).max(if ys.is_empty() { 96.0 } else { 0.0 });
        if !ys.is_empty() {
            let s = self.v("paleta_sel", self.sel as f32).clamp(0.0, (ys.len() - 1) as f32);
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
            let q = self.paleta.read(cx).value().to_string();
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
            .on_action(cx.listener(|me, _: &PaletaAcima, _, cx| {
                me.mover_sel(-1);
                cx.notify();
            }))
            .on_action(cx.listener(|me, _: &PaletaAbaixo, _, cx| {
                me.mover_sel(1);
                cx.notify();
            }))
            .on_action(cx.listener(|me, _: &PaletaFechar, w, cx| {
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
                            .child(Entrada::nova(&self.paleta, v)),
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
                        .on_click(cx.listener(|me, _, w, cx| {
                            me.fechar_paleta_com(w, cx);
                            cx.notify();
                        })),
                )
                .child(painel)
                .into_any_element(),
        )
    }

    pub(crate) fn aviso_vista(&mut self, v: &V, cx: &mut Context<Self>) -> Option<AnyElement> {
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
                    .on_hover(cx.listener(|me, e: &bool, _, cx| {
                        me.alvo("h_aviso_relatar", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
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
                .on_hover(cx.listener(|me, e: &bool, _, cx| {
                    me.alvo("h_aviso_desfazer", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(cx.listener(move |me, _, w, cx| {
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
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_aviso_x", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(|me, _, _, cx| {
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

    pub(crate) fn passo_demo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((inicio, passo)) = self.demo else { return };
        let s = inicio.elapsed().as_secs_f32();
        // (segundo, ação). A grade de álbuns rola em saltos para medir a virtualização e o cache de capas.
        const ROTEIRO: [(f32, u8); 22] = [
            (0.6, 0),
            (1.4, 12),
            (2.0, 13),
            (2.6, 14),
            (3.2, 15),
            (3.8, 16),
            (4.6, 17),
            (5.4, 18),
            (6.0, 19),
            (6.8, 20),
            (7.6, 21),
            (8.4, 1),
            (9.2, 2),
            (10.0, 3),
            (10.9, 4),
            (11.8, 5),
            (12.7, 6),
            (13.5, 7),
            (14.4, 8),
            (15.2, 9),
            (16.0, 10),
            (16.8, 11),
        ];
        if let Some(&(quando, acao)) = ROTEIRO.get(passo)
            && s >= quando
        {
            self.demo = Some((inicio, passo + 1));
            let n_albuns = self.colecao.as_ref().map_or(0, |c| c.albuns.len());
            match acao {
                0 => self.ir(Tela::Albuns),
                1 => self.ir(Tela::Tocando),
                2 => self.ir(Tela::Config),
                3 => self.mudar_tema(ModoTema::Claro, window),
                4 => self.mudar_tema(ModoTema::Preto, window),
                5 => self.mudar_tema(ModoTema::Escuro, window),
                6 => self.abrir_paleta(window, cx),
                7 => self.mover_sel(3),
                8 => self.fechar_paleta_com(window, cx),
                9 => self.ir(Tela::Inicio),
                10 => self.ir(Tela::Faixas),
                12..=15 => {
                    // linhas de ~5 álbuns: 1/4, 1/2, 3/4 e o fim da coleção
                    let f = f32::from(acao - 11) / 4.0;
                    self.rolar_albuns(((n_albuns as f32 / 5.0) * f) as usize);
                }
                16 => self.rolar_albuns(0),
                17 => {
                    if n_albuns > 0 {
                        self.executar(&Acao::AbrirAlbum(0), window, cx);
                    }
                }
                18 => {
                    self.voltar();
                }
                19 => self.ir(Tela::Artistas),
                20 => self.ir(Tela::Generos),
                21 => self.ir(Tela::Pastas),
                _ if self.estresse.is_some() => {
                    // R7.15: uma volta a mais; troca de faixa, busca na paleta e recomeça
                    let n = self.estresse.unwrap_or(0) + 1;
                    self.estresse = Some(n);
                    self.player.proxima();
                    self.abrir_paleta(window, cx);
                    let q: SharedString = ["a", "jazz", "zz", "the", "ç"][n as usize % 5].into();
                    self.paleta.update(cx, |s, cx| s.set_value(q, window, cx));
                    self.atualizar_paleta(cx);
                    self.fechar_paleta_com(window, cx);
                    self.quadros.clear();
                    println!("volta {n}");
                    self.demo = Some((Instant::now(), 0));
                }
                _ => {
                    let m = medir(&self.quadros);
                    if let Some((n, p50, p99, pior)) = m {
                        let acima = self.quadros.iter().filter(|q| **q > 8.33).count();
                        let muito = self.quadros.iter().filter(|q| **q > 16.7).count();
                        println!(
                            "quadros animados: {n}  p50 {p50:.2} ms  p99 {p99:.2} ms  pior {pior:.2} ms  >8,3 ms: {acima}  >16,7 ms: {muito}"
                        );
                    }
                    println!(
                        "coleção: {} álbuns montados em {:.0} ms; capas no cache: {}",
                        n_albuns,
                        self.colecao_ms.unwrap_or(-1.0),
                        self.capas_lru.read(cx).len()
                    );
                    cx.quit();
                }
            }
        }
    }
}

/// Fração de um deslizador de configuração: as bandas do equalizador são verticais (cima = mais).
pub(crate) fn fracao_ajuste(
    aj: crate::config_ui::Ajuste,
    b: &gpui_kit::Bounds<gpui_kit::Pixels>,
    p: gpui_kit::Point<gpui_kit::Pixels>,
) -> f32 {
    if matches!(aj, crate::config_ui::Ajuste::Banda(_)) {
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

/// (n, p50, p99, pior) em ms.
pub fn medir(q: &[f32]) -> Option<(usize, f32, f32, f32)> {
    if q.len() < 10 {
        return None;
    }
    let mut v = q.to_vec();
    v.sort_by(f32::total_cmp);
    let p = |x: f32| v[((v.len() - 1) as f32 * x) as usize];
    Some((v.len(), p(0.5), p(0.99), *v.last().unwrap()))
}

pub(crate) fn artistas(s: &str) -> String {
    let v = core_library::delimitado::de_delimitado(s);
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
            self.quadros.push(dt * 1000.0);
            if let Some((t0, passo)) = self.demo
                && dt > 0.0167
            {
                println!(
                    "lento: passo {passo} em {:.2} s: {:.1} ms",
                    t0.elapsed().as_secs_f32(),
                    dt * 1000.0
                );
            }
            if self.quadros.len() > 4000 {
                self.quadros.drain(..1000);
            }
        }
        self.ultimo_quadro = Some(agora);
        contar_quadro(self.animando);
        self.passo_demo(window, cx);
        self.seguir_abas(window, cx);
        self.seguir_trecho();
        self.seguir_descobrir(cx);
        if self.tela == Tela::Inicio && self.boas_vindas.is_none() {
            self.guia_reler(cx);
            self.guia_lembrete(window.is_window_active());
        }
        if self.pular_pendente && self.colecao.is_some() {
            self.pular_pendente = false;
            self.pular_para_tocando();
        }
        if self.pacote_pendente {
            self.pacote_pendente = false;
            self.recarregar_visual(window, cx);
        }
        if self.colecao.is_some()
            && let Some(s) = self.secao_inicial.take()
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
        if self.voo.is_some() && self.v("voo", 1.0) >= 0.999 {
            self.voo = None;
        }
        movendo |= self.demo.is_some();
        // carregando num diálogo de serviço: o ícone gira
        movendo |= matches!(self.listas.dialogo, Some(crate::listas::Dialogo::LastfmEspera))
            || self.listas.erro_dialogo.as_deref().is_some_and(|e| e.ends_with('…'))
            // procurando a letra: o ícone gira (até a resposta, no máximo 25 s)
            || self.letra_pedida.as_ref().is_some_and(|(c, t)| {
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
        self.tema_dos_componentes(&v, cx);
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
            if let Some(f) = self.fundo_anterior.clone()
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
            if let Some(f) = self.fundo_atual.clone() {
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
                let pag = self.pagina(ant, 1.0, &v, area_l, area_a, cx);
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
        let coberta = self.capa_cheia && self.v("capa_cheia", 0.0) >= 0.999;
        let pag = if coberta {
            div()
        } else {
            self.pagina(self.tela, p, &v, area_l, area_a, cx)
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
        let conteudo_titulo = div()
            .flex_1()
            .h_full()
            .min_w_0()
            .relative()
            .child(self.barra_topo(&v, window, cx).absolute().top_0().left_0().size_full());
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

        let lateral = com_lateral.then(|| self.lateral_biblioteca(&v, cx));
        let barra = self.barra(&v, largura, cx);
        let paleta = self.paleta_vista(&v, cx);
        let aviso = self.aviso_vista(&v, cx);
        if aviso.is_none() {
            self.aviso_altura.set(0.0);
        }
        let capa_cheia = self.capa_cheia_vista(&v, largura, altura, cx);
        let voo = self.voo_vista(&v);
        let menu_ctx = self.menu_ctx_vista(&v, largura, altura, cx);
        let antes = self.listas.guarda.geracao_vista();
        let dialogo = self.dialogo_vista(&v, largura, altura, cx);
        if dialogo.is_some() && self.listas.guarda.geracao_vista() != antes {
            // o foco pode ter ficado num campo que saiu da tela (o do passo anterior, o da página de antes): sem
            // isto o Esc e o Enter não chegam ao diálogo. Depois do desenho, quando os campos dele já existem.
            let casca = cx.entity().downgrade();
            window.defer(cx, move |w, cx| {
                let _ = casca.update(cx, |me, cx| {
                    if me.listas.dialogo.is_some() && !me.foco.contains_focused(w, cx) {
                        w.focus(&me.foco, cx);
                    }
                });
            });
        }
        let suspenso = self.suspenso_vista(&v, largura, altura, cx);
        let soltar = self.painel_soltar(&v, cx);
        let boas_vindas = self.boas_vindas_vista(&v, largura, cx);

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
            .on_key_down(cx.listener(|me, ev: &KeyDownEvent, w, cx| {
                me.slsk_atividade();
                if me.paleta_aberta {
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
                            if me.menu.is_none() && me.listas.suspenso.is_none() && me.listas.dialogo.is_none() =>
                        {
                            w.focus(&me.foco, cx);
                            cx.notify();
                            return;
                        }
                        _ => {}
                    }
                }
                // boas-vindas por cima de tudo: Esc pula (ou fecha o menu), Enter segue, ← volta
                if me.boas_vindas.is_some() && !me.boas_vindas_fechando && me.listas.dialogo.is_none() {
                    let menu = me.listas.suspenso.is_some() && !me.listas.suspenso_fechando;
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
                if me.listas.suspenso.is_some() && !me.listas.suspenso_fechando && k.key == "escape" {
                    me.fechar_suspenso();
                    cx.notify();
                    return;
                }
                if me.listas.dialogo.is_some() && !me.listas.dialogo_fechando {
                    // capturando um atalho global: a tecla é o atalho
                    if me.tecla_no_atalho(k, w, cx) {
                        return;
                    }
                    match k.key.as_str() {
                        "escape" => me.executar(&Acao::Lista(crate::listas::AcaoLista::Fechar), w, cx),
                        "enter" if me.listas.suspenso.is_none() => {
                            me.executar(&Acao::Lista(crate::listas::AcaoLista::Confirmar), w, cx)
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
                    me.sel_faixas = me.vista_faixas().iter().copied().collect();
                    cx.notify();
                    return;
                }
                // R7.7: na página do álbum, Ctrl A seleciona o disco inteiro
                if ctrl
                    && k.key == "a"
                    && let Some(crate::app::Detalhe::Album(ai)) = me.detalhe
                    && !digitando_agora(me, w, cx)
                {
                    me.executar(&Acao::Pagina(crate::paginas_ui::AcaoPagina::SelecionarAlbum(ai)), w, cx);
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
                        me.busca.update(cx, |s, cx| s.focus(w, cx));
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
                    use crate::descobrir_ui::AcaoDescobrir as D;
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
                    let alvo = if me.slsk.aba == crate::slsk_ui::Aba::Buscar && me.slsk.buscas.is_empty() {
                        me.slsk.campo_busca.clone()
                    } else {
                        me.slsk.filtro.clone()
                    };
                    alvo.update(cx, |s, cx| s.focus(w, cx));
                    cx.notify();
                    return;
                }
                let digitando = gpui_kit::Focusable::focus_handle(&me.filtro, cx).is_focused(w);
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
                    me.filtro.update(cx, |s, cx| s.focus(w, cx));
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
                    (true, "/") => Acao::Lista(crate::listas::AcaoLista::VerAtalhos),
                    (false, "space") => Acao::TocarPausar,
                    (false, "f11") => Acao::AlternarCapaCheia,
                    (true, "l") => Acao::Painel(crate::app::Painel::Letra),
                    (true, "q") => Acao::Painel(crate::app::Painel::Fila),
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
            .on_mouse_move(cx.listener(|me, ev: &MouseMoveEvent, _, cx| {
                me.slsk_atividade();
                if me.cursor_visivel {
                    me.cursor_visivel = false;
                    cx.notify();
                }
                if me.arrastando_lateral.is_some() {
                    // tratado pelo ouvinte da janela (abaixo, no fim da raiz)
                } else if me.arrastando_busca.is_some() {
                    me.arrastando_busca = Some(fracao(&me.busca_bounds.get(), ev.position.x));
                    cx.notify();
                } else if me.arrastando_volume {
                    let f = fracao(&me.volume_bounds.get(), ev.position.x);
                    me.definir_volume(f);
                    cx.notify();
                } else if me.eq_arrasto.is_some() {
                    me.arrastar_eq(ev.position);
                    cx.notify();
                } else if let Some(aj) = me.arrastando_ajuste
                    && let Some(b) = me.ajuste_bounds.get(&aj).map(|b| b.get())
                {
                    let f = fracao_ajuste(aj, &b, ev.position);
                    me.ajustar(aj, f);
                    cx.notify();
                }
            }))
            // Ctrl+clique abre o lugar numa aba nova (R7.2): marcado antes de qualquer peça tratar o clique
            .capture_any_mouse_down(cx.listener(|me, ev: &MouseDownEvent, _, _| {
                me.marcar_ctrl_clique(ev.modifiers.control && ev.button == MouseButton::Left);
                me.mouse = (f32::from(ev.position.x), f32::from(ev.position.y));
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|me, _, _, cx| me.soltar_arrasto(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|me, _, _, cx| me.soltar_arrasto(cx)))
            .child(barra_titulo);
        // retorno R9, item 22: a lateral se arrasta pela beirada (duplo clique volta ao tamanho padrão)
        let alca = lateral.is_some().then(|| {
            let ativo = self.arrastando_lateral.is_some();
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
                    cx.listener(|me, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if ev.click_count >= 2 {
                            me.largura_lateral = None;
                        } else {
                            me.arrastando_lateral = Some((f32::from(ev.position.x), me.lateral_w()));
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
        if self.arrastando_lateral.is_some() {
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
                                if let Some((x0, w0)) = me.arrastando_lateral {
                                    let dx = f32::from(ev.position.x) - x0;
                                    let dx = if crate::layout::atual().lateral == crate::layout::Lado::Direita {
                                        -dx
                                    } else {
                                        dx
                                    };
                                    me.largura_lateral = Some((w0 + dx).clamp(LATERAL_MIN, LATERAL_MAX));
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
        if let Some(c) = self.cartao_letra(&v, cx) {
            raiz = raiz.child(c);
        }
        let esquerda = if com_lateral && lay.lateral != crate::layout::Lado::Direita {
            self.lateral_w() + 8.0
        } else {
            0.0
        };
        if let Some(c) = self.guia_acomp_vista(&v, (largura, altura), esquerda, lay.barra_em_cima, cx) {
            raiz = raiz.child(c);
        }
        if let Some(c) = self.guia_dica_vista(&v, lay.barra_em_cima, cx) {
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
        self.largura_lateral
            .unwrap_or_else(|| crate::layout::atual().largura_lateral)
            .clamp(LATERAL_MIN, LATERAL_MAX)
    }

    pub(crate) fn soltar_arrasto(&mut self, cx: &mut Context<Self>) {
        if self.arrastando_lateral.take().is_some() {
            self.salvar();
        }
        if let Some(f) = self.arrastando_busca.take()
            && let Some(d) = self.duracao()
        {
            self.player.buscar(f as f64 * d);
            self.inst.posicao = f as f64 * d;
        }
        if self.arrastando_ajuste.is_some() {
            self.soltar_ajuste();
        }
        if self.eq_arrasto.is_some() {
            self.soltar_eq();
        }
        if self.arrastando_volume {
            self.arrastando_volume = false;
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

/// R7.13: as peças com nome na ordem do layout; as que não estão na lista ficam de fora.
pub(crate) fn ordenar_pecas(ordem: &[&'static str], mut pecas: Vec<(&str, AnyElement)>) -> Vec<AnyElement> {
    let mut out = Vec::with_capacity(ordem.len());
    for nome in ordem {
        if let Some(i) = pecas.iter().position(|(n, _)| n == nome) {
            out.push(pecas.swap_remove(i).1);
        }
    }
    out
}

/// R7.14: `AUDIOPHILE_QUADROS=1` escreve, a cada 5 s, quantos quadros a janela desenhou e quantos
/// pediram o seguinte (diagnóstico de CPU parado; não custa nada desligado).
pub(crate) fn contar_quadro(animando: bool) {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{LazyLock, Mutex};
    static LIGADO: LazyLock<bool> = LazyLock::new(|| std::env::var_os("AUDIOPHILE_QUADROS").is_some());
    static N: AtomicU32 = AtomicU32::new(0);
    static ANIM: AtomicU32 = AtomicU32::new(0);
    static DESDE: Mutex<Option<Instant>> = Mutex::new(None);
    if !*LIGADO {
        return;
    }
    N.fetch_add(1, Ordering::Relaxed);
    if animando {
        ANIM.fetch_add(1, Ordering::Relaxed);
    }
    let mut d = DESDE.trava();
    let t0 = *d.get_or_insert_with(Instant::now);
    if t0.elapsed().as_secs_f32() >= 5.0 {
        println!(
            "quadros em 5 s: {} (animando: {})",
            N.swap(0, Ordering::Relaxed),
            ANIM.swap(0, Ordering::Relaxed)
        );
        *d = Some(Instant::now());
    }
}

/// Retorno R9, item 21: a largura das laterais da barra (controles e ações), crescendo com a janela.
pub(crate) fn lado_barra(largura: f32) -> f32 {
    if largura < 980.0 {
        260.0
    } else {
        (largura * 0.24).clamp(320.0, 560.0)
    }
}

pub(crate) const LATERAL_MIN: f32 = 200.0;
pub(crate) const LATERAL_MAX: f32 = 520.0;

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
