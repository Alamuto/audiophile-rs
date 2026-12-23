//! Acessibilidade e toque do Audiophile (não existe no gpui-pre original; veja `vendor/gpui-pre/ACESSO.md`).
//!
//! O que vale para qualquer elemento, sem a tela pedir: a barra de rolagem de tudo que rola, o alvo mínimo dos
//! controles, o papel e o foco pelo teclado de quem tem `on_click`, o elemento com foco trazido para a parte
//! visível, e o dedo (arrastar um deslizador, segurar para abrir o menu do botão direito).
//!
//! Tudo desligado por padrão: sem [`definir`], o GPUI se comporta como o original.

use crate::{
    AbsoluteLength, App, Axis, BorderStyle, Bounds, BoxShadow, Corners, CursorStyle, DefiniteLength, DispatchPhase,
    Edges, Hitbox, HitboxBehavior, HitboxId, Hsla, Length, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Size, Style, TouchEvent, TouchId, TouchPhase, Window, point, px, quad, size,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// O desenho da barra de rolagem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EstiloBarra {
    /// A faixa que aceita o clique e que o conteúdo deixa livre.
    pub trilho: Pixels,
    /// A largura do polegar em repouso (cresce um pouco com o mouse em cima).
    pub polegar: Pixels,
    /// O menor comprimento do polegar, por maior que seja a lista.
    pub polegar_min: Pixels,
    /// Cor em repouso.
    pub cor: Hsla,
    /// Cor com o mouse em cima.
    pub cor_sobre: Hsla,
    /// Cor enquanto se arrasta.
    pub cor_agarrada: Hsla,
}

/// O que vale para todos os elementos da linha da interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Acesso {
    /// A barra das áreas que rolam (`None`: não desenha, como o original).
    pub barra: Option<EstiloBarra>,
    /// O menor lado de um controle que se clica (`None`: o tamanho que a tela deu).
    pub alvo_min: Option<Pixels>,
    /// O anel de foco aparece também sem ser pelo teclado.
    pub foco_sempre: bool,
    /// Quem tem `on_click` e a mãozinha ganha papel de botão, entra no Tab e mostra este anel.
    pub anel: Option<Vec<BoxShadow>>,
}

thread_local! {
    static ATUAL: RefCell<Rc<Acesso>> = RefCell::new(Rc::new(Acesso::default()));
    static ORIGEM: Cell<Origem> = const { Cell::new(Origem::Mouse) };
    static PONTO: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
    static ROLAGENS: RefCell<Vec<Rolagem>> = const { RefCell::new(Vec::new()) };
}

/// Troca o que vale para todos os elementos (a partir do próximo quadro).
pub fn definir(a: Acesso) {
    ATUAL.with_borrow_mut(|x| {
        if **x != a {
            *x = Rc::new(a);
        }
    });
}

/// O que vale agora.
pub fn atual() -> Rc<Acesso> {
    ATUAL.with_borrow(Rc::clone)
}

/// De onde veio a mensagem de mouse que a plataforma está entregando. O Windows também manda mensagens de mouse
/// inventadas a partir do toque e da caneta (na barra de título, por exemplo).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origem {
    /// Mouse ou touchpad.
    #[default]
    Mouse,
    /// Inventada a partir do toque.
    Toque,
    /// Inventada a partir da caneta: não muda o modo.
    Caneta,
}

/// Com o que a pessoa mexeu no app por último, em qualquer janela dele.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Entrada {
    /// Mouse, touchpad ou caneta.
    #[default]
    Mouse,
    /// O dedo na tela.
    Toque,
    /// O teclado.
    Teclado,
}

thread_local! {
    static ULTIMA: Cell<Entrada> = const { Cell::new(Entrada::Mouse) };
}

/// A última entrada, valendo para todas as janelas: uma recém-aberta não esquece que a pessoa está no toque.
pub fn ultima_entrada() -> Entrada {
    ULTIMA.get()
}

pub(crate) fn definir_ultima(e: Entrada) {
    ULTIMA.set(e);
}

/// A plataforma diz de onde vem a próxima mensagem de mouse.
pub fn definir_origem(o: Origem) {
    ORIGEM.set(o);
}

pub(crate) fn origem() -> Origem {
    ORIGEM.get()
}

/// O ponto que o sistema está perguntando se é barra de título. Com o dedo, a última posição do mouse é outra, e
/// tocar numa aba arrastava a janela.
pub fn definir_ponto_do_teste(p: Option<Point<Pixels>>) {
    PONTO.set(p);
}

pub(crate) fn ponto_do_teste() -> Option<Point<Pixels>> {
    PONTO.get()
}

/// Distância que o mouse precisa andar para tirar a janela do modo toque (um esbarrão ou um movimento
/// inventado pelo sistema não tira).
const ESBARRAO: f64 = 4.0;

/// O mouse andou de verdade desde o último toque? `ancora` é onde ele estava quando apareceu.
pub(crate) fn mouse_andou(ancora: &mut Option<Point<Pixels>>, agora: Point<Pixels>) -> bool {
    match *ancora {
        None => {
            *ancora = Some(agora);
            false
        }
        Some(a) => (agora - a).magnitude() > ESBARRAO,
    }
}

// ---------------------------------------------------------------------------------------------- a barra

/// Como a área que rola mostra a barra.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModoBarra {
    /// Na borda de dentro; o conteúdo deixa a faixa livre.
    #[default]
    Dentro,
    /// Encostada por fora da borda direita: quem põe garante o espaço (tabelas com cabeçalho alinhado).
    Fora,
    /// Sem barra, com o motivo. A bancada lista as exceções.
    Nenhuma(&'static str),
}

/// Um eixo em que o dedo arrasta um controle em vez de rolar a tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrastoDoDedo {
    /// Só na horizontal (volume, linha do tempo): na vertical a tela rola.
    Horizontal,
    /// Só na vertical (barra de rolagem).
    Vertical,
    /// Nos dois (um ponto num gráfico).
    Livre,
}

/// O que o toque precisa saber de uma área de mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DoToque {
    pub(crate) arrasto: Option<ArrastoDoDedo>,
    pub(crate) menu: bool,
}

/// O estado da barra entre um quadro e outro.
#[derive(Default)]
pub(crate) struct EstadoBarra {
    /// O eixo agarrado e a distância do ponteiro ao começo do polegar.
    agarrada: Option<(Axis, Pixels)>,
    sobre: Option<Axis>,
}

/// Uma barra pronta para pintar.
pub(crate) struct Barra {
    eixo: Axis,
    trilho: Bounds<Pixels>,
    hitbox: Hitbox,
    /// O quanto dá para rolar no eixo.
    max: Pixels,
    rolagem: Rc<RefCell<Point<Pixels>>>,
    estado: Rc<RefCell<EstadoBarra>>,
    estilo: EstiloBarra,
}

/// (comprimento, começo) do polegar num trilho de `trilho` px que mostra `vista` de um conteúdo que rola `max`.
pub fn polegar(trilho: f32, vista: f32, max: f32, rolado: f32, minimo: f32) -> (f32, f32) {
    if trilho <= 0.0 || vista <= 0.0 || max <= 0.0 {
        return (trilho.max(0.0), 0.0);
    }
    let alto = (trilho * vista / (vista + max)).clamp(minimo.min(trilho), trilho);
    (alto, (rolado / max).clamp(0.0, 1.0) * (trilho - alto))
}

/// Quanto rolar para o polegar começar em `inicio`.
pub fn rolagem_de(inicio: f32, trilho: f32, alto: f32, max: f32) -> f32 {
    (inicio / (trilho - alto).max(1.0)).clamp(0.0, 1.0) * max
}

fn ao_longo(p: Point<Pixels>, eixo: Axis) -> Pixels {
    if eixo == Axis::Vertical { p.y } else { p.x }
}

fn comprimento(s: Size<Pixels>, eixo: Axis) -> Pixels {
    if eixo == Axis::Vertical { s.height } else { s.width }
}

/// Põe as áreas de mouse das barras. Fora do recorte da própria área, depois do conteúdo (ficam por cima dele).
pub(crate) fn preparar_barras(
    modo: ModoBarra,
    bounds: Bounds<Pixels>,
    rola: (bool, bool),
    max: Point<Pixels>,
    rolagem: &Rc<RefCell<Point<Pixels>>>,
    estado: &Rc<RefCell<EstadoBarra>>,
    window: &mut Window,
) -> Vec<Barra> {
    let Some(estilo) = atual().barra else {
        return Vec::new();
    };
    let mut v = Vec::new();
    if matches!(modo, ModoBarra::Nenhuma(_)) {
        return v;
    }
    let mut por = |eixo: Axis, trilho: Bounds<Pixels>, max: Pixels, window: &mut Window| {
        let hitbox = window.insert_hitbox(trilho, HitboxBehavior::BlockMouseExceptScroll);
        window.marcar_do_toque(
            hitbox.id,
            DoToque {
                arrasto: Some(if eixo == Axis::Vertical {
                    ArrastoDoDedo::Vertical
                } else {
                    ArrastoDoDedo::Horizontal
                }),
                menu: false,
            },
        );
        v.push(Barra {
            eixo,
            trilho,
            hitbox,
            max,
            rolagem: rolagem.clone(),
            estado: estado.clone(),
            estilo,
        });
    };
    let folga = px(2.0);
    if rola.1 && max.y > px(1.0) && bounds.size.height > px(24.0) {
        let x = if modo == ModoBarra::Fora {
            bounds.right() + folga
        } else {
            bounds.right() - estilo.trilho
        };
        por(
            Axis::Vertical,
            Bounds::new(
                point(x, bounds.top() + folga),
                size(estilo.trilho, bounds.size.height - folga * 2.0),
            ),
            max.y,
            window,
        );
    }
    if rola.0 && max.x > px(1.0) && bounds.size.width > px(24.0) {
        // na horizontal não há faixa reservada: fina, no pé, e só ela pega o mouse
        let alto = (estilo.polegar + folga).min(bounds.size.height);
        por(
            Axis::Horizontal,
            Bounds::new(
                point(bounds.left() + folga, bounds.bottom() - alto),
                size(bounds.size.width - folga * 2.0, alto),
            ),
            max.x,
            window,
        );
    }
    v
}

impl Barra {
    pub(crate) fn area(&self) -> Bounds<Pixels> {
        self.trilho
    }

    pub(crate) fn vertical(&self) -> bool {
        self.eixo == Axis::Vertical
    }

    fn medidas(&self) -> (Pixels, Pixels) {
        let trilho = comprimento(self.trilho.size, self.eixo);
        let rolado = -ao_longo(*self.rolagem.borrow(), self.eixo);
        let (alto, inicio) = polegar(
            trilho.into(),
            trilho.into(),
            self.max.into(),
            rolado.into(),
            self.estilo.polegar_min.into(),
        );
        (px(alto), px(inicio))
    }

    pub(crate) fn pintar(self, window: &mut Window, _cx: &mut App) {
        let eixo = self.eixo;
        let (alto, inicio) = self.medidas();
        let (agarrada, sobre) = {
            let e = self.estado.borrow();
            (e.agarrada.is_some_and(|(x, _)| x == eixo), e.sobre == Some(eixo))
        };
        let e = self.estilo;
        let grosso = if eixo == Axis::Vertical {
            (e.polegar + if agarrada || sobre { px(3.0) } else { px(0.0) }).min(e.trilho)
        } else {
            self.trilho.size.height.min(e.polegar)
        };
        let caixa = if eixo == Axis::Vertical {
            Bounds::new(
                point(self.trilho.right() - (e.trilho + grosso) / 2.0, self.trilho.top() + inicio),
                size(grosso, alto),
            )
        } else {
            Bounds::new(
                point(self.trilho.left() + inicio, self.trilho.bottom() - grosso),
                size(alto, grosso),
            )
        };
        let cor = if agarrada {
            e.cor_agarrada
        } else if sobre {
            e.cor_sobre
        } else {
            e.cor
        };
        window.paint_quad(quad(
            caixa,
            Corners::all(grosso / 2.0),
            cor,
            Edges::default(),
            crate::transparent_black(),
            BorderStyle::default(),
        ));
        window.set_cursor_style(CursorStyle::Arrow, &self.hitbox);

        let vista = window.current_view();
        let max = self.max;
        let origem = ao_longo(self.trilho.origin, eixo);
        let trilho = comprimento(self.trilho.size, eixo);
        let levar = move |rolagem: &Rc<RefCell<Point<Pixels>>>, onde: Pixels| {
            let r = px(rolagem_de(onde.into(), trilho.into(), alto.into(), max.into()));
            let mut o = rolagem.borrow_mut();
            if eixo == Axis::Vertical {
                o.y = -r;
            } else {
                o.x = -r;
            }
        };
        let (estado, rolagem, hitbox) = (self.estado.clone(), self.rolagem.clone(), self.hitbox.clone());
        window.on_mouse_event(move |ev: &MouseDownEvent, fase, window, cx| {
            if fase != DispatchPhase::Bubble || ev.button != MouseButton::Left || !hitbox.is_hovered(window) {
                return;
            }
            let onde = ao_longo(ev.position, eixo) - origem;
            // no polegar, só agarra; fora dele, o polegar vem para baixo do ponteiro
            let dentro = onde >= inicio && onde <= inicio + alto;
            let pega = if dentro { onde - inicio } else { alto / 2.0 };
            if !dentro {
                levar(&rolagem, onde - pega);
            }
            estado.borrow_mut().agarrada = Some((eixo, pega));
            window.prevent_default();
            cx.stop_propagation();
            cx.notify(vista);
        });
        let (estado, rolagem, hitbox) = (self.estado.clone(), self.rolagem.clone(), self.hitbox.clone());
        window.on_mouse_event(move |ev: &MouseMoveEvent, fase, window, cx| {
            if fase != DispatchPhase::Capture {
                return;
            }
            let agarrada = estado.borrow().agarrada;
            if let Some((x, pega)) = agarrada {
                if x != eixo {
                    return;
                }
                if ev.pressed_button == Some(MouseButton::Left) {
                    levar(&rolagem, ao_longo(ev.position, eixo) - origem - pega);
                    cx.stop_propagation();
                } else {
                    // o botão subiu fora da janela
                    estado.borrow_mut().agarrada = None;
                }
                cx.notify(vista);
                return;
            }
            let agora = !window.last_input_was_touch() && hitbox.is_hovered(window);
            let mut e = estado.borrow_mut();
            if agora != (e.sobre == Some(eixo)) {
                e.sobre = agora.then_some(eixo);
                cx.notify(vista);
            }
        });
        let estado = self.estado;
        window.on_mouse_event(move |_: &MouseUpEvent, fase, _, cx| {
            if fase == DispatchPhase::Capture && estado.borrow().agarrada.is_some_and(|(x, _)| x == eixo) {
                estado.borrow_mut().agarrada = None;
                cx.notify(vista);
            }
        });
    }
}

// ---------------------------------------------------------------------------------------------- o estilo

fn em_px(c: DefiniteLength, rem: Pixels) -> Option<Pixels> {
    match c {
        DefiniteLength::Absolute(a) => Some(a.to_pixels(rem)),
        DefiniteLength::Fraction(_) => None,
    }
}

/// Deixa livre, à direita do conteúdo, a faixa da barra. Quem já tinha margem maior não muda.
pub(crate) fn reservar(style: &mut Style, rem: Pixels) {
    if let Some(b) = atual().barra
        && em_px(style.padding.right, rem).is_some_and(|p| p < b.trilho)
    {
        style.padding.right = DefiniteLength::Absolute(AbsoluteLength::Pixels(b.trilho));
    }
}

/// O alvo mínimo de um controle.
pub(crate) fn alvo_minimo(style: &mut Style, rem: Pixels) {
    let Some(alvo) = atual().alvo_min else {
        return;
    };
    let crescer = |c: &mut Length| {
        let ja = match *c {
            Length::Definite(d) => em_px(d, rem).is_none_or(|p| p >= alvo),
            Length::Auto => false,
        };
        if !ja {
            *c = Length::Definite(DefiniteLength::Absolute(AbsoluteLength::Pixels(alvo)));
        }
    };
    crescer(&mut style.min_size.width);
    crescer(&mut style.min_size.height);
}

// ---------------------------------------------------------------------------------------------- o foco à vista

/// Uma área que rola, enquanto o que está dentro dela se prepara.
struct Rolagem {
    area: Bounds<Pixels>,
    offset: Rc<RefCell<Point<Pixels>>>,
    max: Point<Pixels>,
}

pub(crate) fn entrar_na_rolagem(area: Bounds<Pixels>, offset: Rc<RefCell<Point<Pixels>>>, max: Point<Pixels>) {
    ROLAGENS.with_borrow_mut(|v| v.push(Rolagem { area, offset, max }));
}

pub(crate) fn sair_da_rolagem() {
    ROLAGENS.with_borrow_mut(|v| {
        v.pop();
    });
}

/// Quanto somar à rolagem para `alvo` caber em `area` (0: já cabe). O que é maior que a área mostra o começo.
pub fn trazer(area: (f32, f32), alvo: (f32, f32), folga: f32) -> f32 {
    let (a0, a1) = (area.0 + folga, area.1 - folga);
    if alvo.0 < a0 || alvo.1 - alvo.0 > a1 - a0 {
        a0 - alvo.0
    } else if alvo.1 > a1 {
        a1 - alvo.1
    } else {
        0.0
    }
}

/// O elemento com foco aparece inteiro: rola as áreas em volta dele, de dentro para fora. Devolve se mexeu.
pub(crate) fn trazer_para_a_vista(alvo: Bounds<Pixels>) -> bool {
    ROLAGENS.with_borrow(|v| {
        let mut alvo = alvo;
        let mut mexeu = false;
        for r in v.iter().rev() {
            let mut o = r.offset.borrow_mut();
            let dy = trazer(
                (r.area.top().into(), r.area.bottom().into()),
                (alvo.top().into(), alvo.bottom().into()),
                8.0,
            );
            let dx = trazer(
                (r.area.left().into(), r.area.right().into()),
                (alvo.left().into(), alvo.right().into()),
                0.0,
            );
            let novo = point(
                (o.x + px(dx)).clamp(-r.max.x, px(0.0)),
                (o.y + px(dy)).clamp(-r.max.y, px(0.0)),
            );
            let andou = novo - *o;
            if andou.magnitude() > 0.5 {
                *o = novo;
                alvo.origin = alvo.origin + andou;
                mexeu = true;
            }
        }
        mexeu
    })
}

// ---------------------------------------------------------------------------------------------- o dedo

/// O dedo sobre um controle que se arrasta.
pub(crate) struct DedoArrastando {
    id: TouchId,
    inicio: Point<Pixels>,
    eixo: ArrastoDoDedo,
    andando: bool,
}

/// Quanto o dedo anda antes de ser um arrasto (o mesmo do reconhecedor de gestos).
const FOLGA_DO_DEDO: f64 = 8.0;

/// O gesto de `delta` arrasta um controle deste eixo?
pub(crate) fn arrasta(eixo: ArrastoDoDedo, delta: Point<Pixels>) -> bool {
    match eixo {
        ArrastoDoDedo::Livre => true,
        ArrastoDoDedo::Horizontal => delta.x.abs() > delta.y.abs(),
        ArrastoDoDedo::Vertical => delta.y.abs() >= delta.x.abs(),
    }
}

impl Window {
    /// Anota o que o toque faz numa área de mouse deste quadro.
    pub(crate) fn marcar_do_toque(&mut self, id: HitboxId, o_que: DoToque) {
        if let Some(h) = self.next_frame.hitboxes.iter_mut().rev().find(|h| h.id == id) {
            h.do_toque = o_que;
        }
    }

    /// A primeira área debaixo do ponto que diz algo ao toque.
    fn do_toque_em<T>(&self, onde: Point<Pixels>, ler: impl Fn(DoToque) -> Option<T>) -> Option<T> {
        let teste = self.rendered_frame.hit_test(onde);
        teste.ids.iter().take(teste.hover_hitbox_count).find_map(|id| {
            self.rendered_frame
                .hitboxes
                .iter()
                .find(|h| h.id == *id)
                .and_then(|h| ler(h.do_toque))
        })
    }

    fn mouse_do_dedo(&mut self, ev: &dyn std::any::Any, onde: Point<Pixels>, cx: &mut App) {
        self.mouse_position = onde;
        cx.propagate_event = true;
        self.default_prevented = false;
        self.dispatch_mouse_event(ev, cx);
    }

    /// O dedo que arrasta um controle vira mouse (apertar, mover, soltar). Devolve se o evento já foi tratado; o
    /// resto (rolar, tocar, segurar) é do reconhecedor de gestos.
    pub(crate) fn dedo_no_controle(&mut self, ev: &TouchEvent, cx: &mut App) -> bool {
        if ev.phase == TouchPhase::Started {
            if self.dedo.is_none() {
                self.dedo = self
                    .do_toque_em(ev.position, |d| d.arrasto)
                    .map(|eixo| DedoArrastando {
                        id: ev.id,
                        inicio: ev.position,
                        eixo,
                        andando: false,
                    });
            }
            return false;
        }
        let Some(d) = self.dedo.as_mut().filter(|d| d.id == ev.id) else {
            return false;
        };
        let (inicio, andando) = (d.inicio, d.andando);
        let mover = MouseMoveEvent {
            position: ev.position,
            pressed_button: Some(MouseButton::Left),
            modifiers: Default::default(),
        };
        match ev.phase {
            TouchPhase::Moved if andando => {
                self.mouse_do_dedo(&mover, ev.position, cx);
                true
            }
            TouchPhase::Moved => {
                let delta = ev.position - inicio;
                if delta.magnitude() <= FOLGA_DO_DEDO {
                    return false;
                }
                if !arrasta(d.eixo, delta) {
                    // a tela rola: o controle não mexe
                    self.dedo = None;
                    return false;
                }
                d.andando = true;
                self.soltar_reconhecedor(ev.id);
                let apertar = MouseDownEvent {
                    button: MouseButton::Left,
                    position: inicio,
                    modifiers: Default::default(),
                    click_count: 1,
                    first_mouse: false,
                };
                self.mouse_do_dedo(&apertar, inicio, cx);
                self.mouse_do_dedo(&mover, ev.position, cx);
                true
            }
            _ => {
                self.dedo = None;
                if andando {
                    let soltar = MouseUpEvent {
                        button: MouseButton::Left,
                        position: ev.position,
                        modifiers: Default::default(),
                        click_count: 1,
                    };
                    self.mouse_do_dedo(&soltar, ev.position, cx);
                }
                andando
            }
        }
    }

    /// Segurar o dedo onde há menu do botão direito abre o menu. Devolve se havia menu ali.
    pub(crate) fn dedo_segurado(&mut self, onde: Point<Pixels>, cx: &mut App) -> bool {
        if self.do_toque_em(onde, |d| d.menu.then_some(())).is_none() {
            return false;
        }
        let apertar = MouseDownEvent {
            button: MouseButton::Right,
            position: onde,
            modifiers: Default::default(),
            click_count: 1,
            first_mouse: false,
        };
        let soltar = MouseUpEvent {
            button: MouseButton::Right,
            position: onde,
            modifiers: Default::default(),
            click_count: 1,
        };
        self.mouse_do_dedo(&apertar, onde, cx);
        self.mouse_do_dedo(&soltar, onde, cx);
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn polegar_acompanha_a_rolagem() {
        // vista 500, conteúdo 5000: polegar de 50 px, no topo, no meio e no fim
        assert_eq!(polegar(500.0, 500.0, 4500.0, 0.0, 36.0), (50.0, 0.0));
        assert_eq!(polegar(500.0, 500.0, 4500.0, 2250.0, 36.0), (50.0, 225.0));
        assert_eq!(polegar(500.0, 500.0, 4500.0, 4500.0, 36.0), (50.0, 450.0));
        // conteúdo enorme: o polegar não fica menor que o mínimo e ainda chega ao fim
        assert_eq!(polegar(500.0, 500.0, 1_000_000.0, 1_000_000.0, 36.0), (36.0, 464.0));
        assert_eq!(rolagem_de(464.0, 500.0, 36.0, 1_000_000.0), 1_000_000.0);
        assert_eq!(rolagem_de(-20.0, 500.0, 36.0, 1_000_000.0), 0.0);
    }

    #[test]
    fn traz_o_foco_para_dentro_da_area() {
        assert_eq!(trazer((100.0, 300.0), (150.0, 180.0), 8.0), 0.0);
        assert_eq!(trazer((100.0, 300.0), (400.0, 440.0), 8.0), -148.0);
        assert_eq!(trazer((100.0, 300.0), (60.0, 90.0), 8.0), 48.0);
        // maior que a área: mostra o começo
        assert_eq!(trazer((100.0, 300.0), (150.0, 900.0), 8.0), -42.0);
    }

    #[test]
    fn esbarrao_nao_tira_do_modo_toque() {
        let p = |x: f32, y: f32| point(px(x), px(y));
        let mut a = None;
        assert!(!mouse_andou(&mut a, p(300.0, 200.0)), "o primeiro movimento só marca onde o mouse está");
        assert!(!mouse_andou(&mut a, p(302.0, 201.0)));
        // devagar também conta: a distância é desde a âncora
        assert!(!mouse_andou(&mut a, p(303.0, 202.0)));
        assert!(mouse_andou(&mut a, p(306.0, 203.0)));
    }

    #[test]
    fn o_dedo_so_arrasta_no_eixo_do_controle() {
        let p = |x: f32, y: f32| point(px(x), px(y));
        assert!(arrasta(ArrastoDoDedo::Horizontal, p(12.0, 3.0)));
        assert!(!arrasta(ArrastoDoDedo::Horizontal, p(3.0, 12.0)), "na vertical a tela rola");
        assert!(arrasta(ArrastoDoDedo::Vertical, p(3.0, -12.0)));
        assert!(arrasta(ArrastoDoDedo::Livre, p(3.0, 12.0)));
    }
}
