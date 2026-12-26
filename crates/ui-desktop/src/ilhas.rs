//! R8.9 (43a): a janela em vistas separadas. Quando uma vista pede redesenho, o GPUI redesenha ela e as
//! vistas acima dela; as de lado guardadas com `cached` só repetem o quadro anterior. Por isso o que mexe
//! sozinho (o visualizador a 30 qps) fica numa "ilha" fora da árvore da casca:
//!
//! - `Janela` é a raiz: a casca (em cache) e as ilhas por cima.
//! - A casca desenha a caixa do visualizador (fundo, dica, clique) e publica onde ela está e como deve
//!   aparecer em `EstadoVis`; a ilha `Visualizador` lê o espectro do player e pinta as barras por cima,
//!   pedindo os próprios quadros. A casca só redesenha quando algo dela muda.

use crate::registro_ui::Ouvir as _;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use core_audio::onda::Onda;
use core_audio::player::LeitorEspectro;
use gpui_kit::prelude::*;
use gpui_kit::{Bounds, ContentMask, Context, Entity, Hsla, Pixels, Point, StyleRefinement, Window, canvas, div, px};

use crate::app::{BANDAS_VIS, Casca};
use crate::cor::Cor;

/// O que a casca diz ao visualizador a cada redesenho dela.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EstadoVis {
    /// a caixa na barra, em coordenadas da janela (sem caixa: escondido)
    pub caixa: Option<Bounds<Pixels>>,
    /// 0 a 1: abrindo ou recolhendo
    pub aberto: f32,
    /// ligado nas configurações e com música carregada
    pub ligado: bool,
    pub tocando: bool,
    pub estilo: String,
    pub acento: Cor,
    pub fundo: Cor,
    pub fps: u32,
}

pub type VisCompartilhado = Rc<RefCell<EstadoVis>>;

pub struct Visualizador {
    estado: VisCompartilhado,
    leitor: LeitorEspectro,
    espectro: Vec<f32>,
    t: Option<Instant>,
    agendado: bool,
}

impl Visualizador {
    pub fn new(estado: VisCompartilhado, leitor: LeitorEspectro) -> Self {
        Self {
            estado,
            leitor,
            espectro: vec![0.0; BANDAS_VIS],
            t: None,
            agendado: false,
        }
    }

    /// Mede o que está saindo e suaviza (sobe em ~30 ms, desce em ~180 ms). Devolve se ainda há movimento.
    fn atualizar(&mut self, tocando: bool) -> bool {
        let agora = Instant::now();
        let dt = self
            .t
            .map_or(1.0 / 30.0, |t| agora.duration_since(t).as_secs_f32())
            .min(0.25);
        self.t = Some(agora);
        let novo: Vec<f32> = if tocando {
            // o motor dá de −70 a 0 dB; música vive entre −60 e −6, então esse trecho ocupa a altura
            self.leitor
                .bandas(BANDAS_VIS)
                .into_iter()
                .map(|b| ((b * 70.0 - 10.0) / 54.0).clamp(0.0, 1.0))
                .collect()
        } else {
            vec![0.0; BANDAS_VIS]
        };
        let (sobe, desce) = (1.0 - (-dt / 0.03).exp(), 1.0 - (-dt / 0.18).exp());
        let mut maior = 0.0f32;
        for (s, n) in self.espectro.iter_mut().zip(novo) {
            let k = if n > *s { sobe } else { desce };
            *s += (n - *s) * k;
            maior = maior.max(*s);
        }
        tocando || maior > 0.004
    }

    fn agendar(&mut self, passo: Duration, cx: &mut Context<Self>) {
        if self.agendado {
            return;
        }
        self.agendado = true;
        cx.tarefa(async move |this, cx| {
            cx.background_executor().timer(passo).await;
            let _ = this.update(cx, |me, cx| {
                me.agendado = false;
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for Visualizador {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let e = self.estado.borrow().clone();
        if e.ligado {
            if self.atualizar(e.tocando) {
                self.agendar(Duration::from_millis(1000 / e.fps.clamp(10, 60) as u64), cx);
            }
        } else {
            self.espectro.iter_mut().for_each(|b| *b = 0.0);
            self.t = None;
        }
        let Some(caixa) = e.caixa.filter(|_| e.aberto >= 0.01) else {
            return div().absolute().size_0();
        };
        // as barras sobem da base ao abrir e descem ao recolher (a caixa não muda de largura)
        let bandas: Vec<f32> = self.espectro.iter().map(|b| b * e.aberto).collect();
        let desce = px(10.0 * (1.0 - e.aberto));
        let opac = crate::render::suave(0.0, 0.5, e.aberto);
        div().absolute().inset_0().child(
            canvas(
                |_, _, _| {},
                move |_, _, w, _| {
                    let mut b = caixa;
                    b.origin.y += desce;
                    w.with_content_mask(Some(ContentMask { bounds: caixa }), |w| {
                        crate::telas::barra::visual::pintar_visualizador(
                            b, &bandas, &e.estilo, e.acento, e.fundo, opac, w,
                        );
                    });
                },
            )
            .size_full(),
        )
    }
}

/// A forma da linha do tempo.
#[derive(Clone, Default)]
pub struct OndaProg {
    pub picos: Option<Arc<Onda>>,
    /// as barras nascendo do meio (0 a 1)
    pub cresce: f32,
    /// o mouse em cima (0 a 1): o botão cresce
    pub hb: f32,
    pub grossura: f32,
}

/// O que a casca diz à ilha do progresso: onde ficam a linha do tempo e o relógio, e o que pintar.
/// A posição (`frac`, `texto`) muda 4 vezes por segundo tocando; quem atualiza é `Casca::drenar`,
/// que acorda só esta ilha quando a posição só aparece na barra.
#[derive(Clone, Default)]
pub struct EstadoProg {
    /// a ilha pinta a parte tocada, o botão e o relógio (com a senoide ligada, a casca pinta tudo)
    pub ativo: bool,
    pub trilha: Option<Bounds<Pixels>>,
    pub rotulo: Option<Bounds<Pixels>>,
    pub frac: f32,
    pub texto: String,
    pub onda: OndaProg,
    pub feito: Hsla,
    pub botao: Hsla,
    pub texto_cor: Hsla,
    pub escuro: bool,
}

impl EstadoProg {
    /// Para saber se mudou (a forma de onda compara pelo ponteiro).
    fn chave(&self) -> impl PartialEq {
        (
            self.ativo,
            self.trilha,
            self.rotulo,
            self.frac.to_bits(),
            self.texto.clone(),
            self.onda.picos.as_ref().map(|p| Arc::as_ptr(p) as usize),
            (
                self.onda.cresce.to_bits(),
                self.onda.hb.to_bits(),
                self.onda.grossura.to_bits(),
            ),
            (self.feito, self.botao, self.texto_cor, self.escuro),
        )
    }

    pub fn igual(&self, o: &EstadoProg) -> bool {
        self.chave() == o.chave()
    }
}

pub type ProgCompartilhado = Rc<RefCell<EstadoProg>>;

pub struct Progresso {
    estado: ProgCompartilhado,
    /// onde a ilha começa na janela (as peças se posicionam relativas a ela)
    origem: Rc<std::cell::Cell<Point<Pixels>>>,
}

impl Progresso {
    pub fn new(estado: ProgCompartilhado) -> Self {
        Self {
            estado,
            origem: Default::default(),
        }
    }
}

impl Render for Progresso {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let e = self.estado.borrow().clone();
        let raiz = div().absolute().inset_0();
        let Some(b) = e.trilha.filter(|_| e.ativo) else {
            return raiz;
        };
        let o = self.origem.get();
        let rel = |p: Point<Pixels>| (p.x - o.x, p.y - o.y);
        let origem = self.origem.clone();
        let (bx, by) = rel(b.origin);
        let (larg, alt) = (f32::from(b.size.width), f32::from(b.size.height));
        let meio = f32::from(by) + alt / 2.0;
        let com_picos = e.onda.picos.is_some();
        let mut raiz = raiz.child(
            canvas(move |b, _, _| origem.set(b.origin), |_, _, _, _| {})
                .absolute()
                .size_full(),
        );
        if let Some(onda) = e.onda.picos.clone() {
            let (frac, cresce, feito) = (e.frac, e.onda.cresce, e.feito);
            raiz = raiz.child(
                canvas(
                    |_, _, _| {},
                    move |_, _, w, _| {
                        let n = ((larg / 4.0) as usize).clamp(24, 200);
                        let p = onda.em(n);
                        let nada = Hsla { a: 0.0, ..feito };
                        crate::telas::barra::visual::pintar_picos(b, &p, frac, cresce, feito, nada, w);
                    },
                )
                .absolute()
                .size_full(),
            );
        } else if e.frac > 0.0 {
            raiz = raiz.child(
                div()
                    .absolute()
                    .left(bx)
                    .top(px(meio - e.onda.grossura / 2.0))
                    .w(px(larg * e.frac))
                    .h(px(e.onda.grossura))
                    .rounded_full()
                    .bg(e.feito),
            );
        }
        if e.onda.hb > 0.01 {
            let hb = e.onda.hb;
            let (w, h, ml) = if com_picos {
                (3.0 * hb, 18.0 * hb, -1.5 * hb)
            } else {
                (12.0 * hb, 12.0 * hb, -6.0 * hb)
            };
            raiz = raiz.child(
                div()
                    .absolute()
                    .left(bx + px(larg * e.frac + ml))
                    .top(px(meio - h / 2.0))
                    .w(px(w))
                    .h(px(h))
                    .rounded_full()
                    .bg(e.botao)
                    .shadow(crate::render::sombra(2, true)),
            );
        }
        if let Some(r) = e.rotulo {
            let (rx, ry) = rel(r.origin);
            raiz = raiz.child(
                crate::render::tipo(div(), crate::tokens::t().tipo.caption)
                    .absolute()
                    .left(rx)
                    .top(ry)
                    .w(r.size.width)
                    .h(r.size.height)
                    .text_color(e.texto_cor)
                    .font_features(crate::render::tnum())
                    .child(e.texto),
            );
        }
        raiz
    }
}

/// A raiz da janela: a casca guardada em cache e as ilhas por cima.
pub struct Janela {
    pub casca: Entity<Casca>,
    pub vis: Entity<Visualizador>,
    pub prog: Entity<Progresso>,
}

impl Render for Janela {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // cada uma em cache: o quadro do visualizador não refaz a casca nem o progresso
        let cheia = || StyleRefinement::default().size_full();
        let por_cima = || StyleRefinement::default().absolute().inset_0();
        // As áreas da barra de título (arrastar, minimizar, maximizar, fechar) de novo aqui, embaixo da
        // casca: o GPUI não copia as áreas de controle de uma vista reaproveitada do cache, e com a música
        // tocando o visualizador redesenha a janela 60 vezes por segundo com a casca em cache. Sem isto o
        // Windows não achava a barra de título nesses quadros e a janela não arrastava.
        let barra_sistema = self.casca.read(cx).barra_sistema;
        let controles = (!barra_sistema && !w.is_fullscreen()).then(|| {
            use gpui_kit::WindowControlArea as A;
            let alt = gpui_kit::component::TITLE_BAR_HEIGHT;
            let botao = |id: &'static str, area: A| div().id(id).w(alt).h_full().flex_none().window_control_area(area);
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(alt)
                .flex()
                .child(div().flex_1().h_full().window_control_area(A::Drag))
                .child(botao("jan_min", A::Min))
                .child(botao("jan_max", A::Max))
                .child(botao("jan_fechar", A::Close))
        });
        div()
            .size_full()
            .relative()
            .children(controles)
            .child(self.casca.clone().cached(cheia()))
            .child(self.prog.clone().cached(por_cima()))
            .child(self.vis.clone().cached(por_cima()))
    }
}
