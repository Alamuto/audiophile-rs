//! Miniplayer (R2.4): uma janela pequena, sem moldura, sempre por cima das outras, que se arrasta
//! pela capa. Abrir minimiza a janela principal; o botão de expandir fecha o mini e a traz de volta.
//!
//! São duas janelas. A do mini (a capa, ou a barra) fica parada: nada a cobre, e ela não muda de tamanho.
//! A da gaveta ([`Gaveta`]) tem tamanho fixo e mora escondida atrás dela: com o mouse em cima, desliza
//! para o lado que tiver espaço no monitor, e volta quando o mouse sai. Mover uma janela pronta não
//! desenha nada no tamanho errado nem deixa restos, como redimensionar a janela viva deixava.
//!
//! O mini não tem estado próprio: desenha a partir da `Casca` (que ele observa) e manda as ações para
//! ela, então a fila, o volume e a faixa são sempre os mesmos em todas as janelas.

pub(crate) mod desenho;

use crate::registro_ui::Ouvir as _;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, IntoElement, Render, Subscription, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, point, px, size,
};

use crate::app::Casca;
use crate::mola::Mola;
use crate::sistema;

/// O miniplayer aberto e a janela principal, para voltar a ela.
#[derive(Default)]
pub struct MiniUi {
    pub janela: Option<AnyWindowHandle>,
    /// a janela principal (para voltar a ela ao fechar o mini)
    pub principal: Option<AnyWindowHandle>,
    /// O painel que desliza de trás do mini (`mini::Gaveta`), enquanto o mini está aberto.
    pub gaveta: Option<crate::telas::mini::Gaveta>,
    /// Onde o botão desceu na capa do mini: vira arrasto da janela quando o mouse anda.
    pub pega: Option<gpui_kit::Point<gpui_kit::Pixels>>,
    /// A linha do tempo do mini sendo arrastada (0 a 1) e onde ela está na janela.
    pub arrasto: Option<f32>,
    pub trilha: Rc<std::cell::Cell<gpui_kit::Bounds<gpui_kit::Pixels>>>,
    /// A opção do mini sob o mouse (a gaveta escreve o nome dela).
    pub dica: Option<&'static str>,
    /// O "por cima" já aplicado à janela do mini (None: ainda não, logo depois de abrir).
    pub topo: Option<bool>,
    /// Formato do mini já aplicado à janela (true: capa).
    pub formato: Option<(bool, bool)>,
    /// o mini travado foi puxado: o cadeado acende por um instante, mostrando por que não andou
    pub pisca_trava: bool,
}

pub const LARGURA: f32 = 380.0;
pub const ALTURA: f32 = 112.0;
/// Lado da janela no formato capa.
pub const LADO_CAPA: f32 = 288.0;
/// Quanto da gaveta aberta continua atrás do mini: os cantos redondos dele pousam nela, sem fresta.
pub const ABA: f32 = 12.0;
/// No formato capa com a música sempre à vista, quanto da gaveta fica para fora em repouso.
pub const REPOUSO: f32 = 88.0;
/// Distância da borda da tela ao abrir.
const MARGEM: f32 = 24.0;
/// Quanto o mouse precisa andar, com o botão apertado, para a capa virar alça.
pub const FOLGA_ARRASTO: f32 = 4.0;
/// O mouse pode ficar fora por este tempo antes de a gaveta fechar.
const TOLERANCIA: Duration = Duration::from_millis(280);
/// No toque não há mouse que saia de cima: a gaveta fecha depois deste tempo sem toque.
const SEM_TOQUE: Duration = Duration::from_secs(5);

/// Tamanho da janela do mini (lógico) para o formato.
pub fn tamanho(capa: bool) -> (f32, f32) {
    if capa {
        (LADO_CAPA, LADO_CAPA)
    } else {
        (LARGURA, ALTURA)
    }
}

/// Tamanho da gaveta (lógico), com a aba. No toque os botões são maiores: no formato capa eles vão em duas linhas.
pub fn tamanho_gaveta(capa: bool) -> (f32, f32) {
    let toque = crate::acesso_ui::alvo(0.0) > 0.0;
    match (capa, toque) {
        (true, false) => (LADO_CAPA, 156.0 + ABA),
        (true, true) => (LADO_CAPA, 196.0 + ABA),
        (false, false) => (332.0, 42.0 + ABA),
        (false, true) => (332.0, 52.0 + ABA),
    }
}

// ---------------------------------------------------------------------- geometria

/// Um retângulo da tela. No Windows em pixels físicos (cada monitor tem a sua escala).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ret {
    pub x: i32,
    pub y: i32,
    pub l: i32,
    pub a: i32,
}

impl Ret {
    pub fn entre(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self {
            x: x0,
            y: y0,
            l: x1 - x0,
            a: y1 - y0,
        }
    }
    pub(crate) fn dir(&self) -> i32 {
        self.x + self.l
    }
    pub(crate) fn base(&self) -> i32 {
        self.y + self.a
    }
    /// O mesmo tamanho, empurrado para dentro de `area` (o canto de cima à esquerda vence se não couber).
    fn dentro(mut self, area: Ret) -> Self {
        self.x = self.x.min(area.dir() - self.l).max(area.x);
        self.y = self.y.min(area.base() - self.a).max(area.y);
        self
    }
    fn ate(self, outro: Ret, f: f32) -> Self {
        let m = |a: i32, b: i32| a + ((b - a) as f32 * f).round() as i32;
        Self {
            x: m(self.x, outro.x),
            y: m(self.y, outro.y),
            ..self
        }
    }
}

/// O lado do mini para onde a gaveta abre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LadoGaveta {
    Cima,
    Baixo,
    Esquerda,
    Direita,
}

/// Para que lado a gaveta abre, e onde ela fica aberta e fechada (toda atrás do mini).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encaixe {
    pub lado: LadoGaveta,
    pub aberta: Ret,
    pub fechada: Ret,
}

/// O lado com espaço: na vertical o maior (mini embaixo abre para cima, em cima abre para baixo); sem
/// espaço nela, o lado maior na horizontal; sem espaço em nenhum, o menos ruim, empurrado para a tela.
pub fn encaixar(mini: Ret, area: Ret, gaveta: (i32, i32), aba: i32) -> Encaixe {
    use LadoGaveta::{Baixo, Cima, Direita, Esquerda};
    let (l, a) = gaveta;
    let livre = |s| match s {
        Cima => mini.y - area.y,
        Baixo => area.base() - mini.base(),
        Esquerda => mini.x - area.x,
        Direita => area.dir() - mini.dir(),
    };
    let sobra = |s| livre(s) - if matches!(s, Cima | Baixo) { a - aba } else { l - aba };
    let maior = |p, q| if livre(q) > livre(p) { q } else { p };
    let (v, h) = (maior(Baixo, Cima), maior(Direita, Esquerda));
    let lado = if sobra(v) >= 0 || (sobra(h) < 0 && sobra(v) >= sobra(h)) {
        v
    } else {
        h
    };
    encaixar_em(lado, mini, area, gaveta, aba)
}

fn encaixar_em(lado: LadoGaveta, mini: Ret, area: Ret, (l, a): (i32, i32), aba: i32) -> Encaixe {
    // na direção em que não anda, centrada no mini
    let (cx, cy) = (mini.x + (mini.l - l) / 2, mini.y + (mini.a - a) / 2);
    let em = |x, y| Ret { x, y, l, a };
    let (aberta, fechada) = match lado {
        LadoGaveta::Cima => (em(cx, mini.y - a + aba), em(cx, mini.y)),
        LadoGaveta::Baixo => (em(cx, mini.base() - aba), em(cx, mini.base() - a)),
        LadoGaveta::Esquerda => (em(mini.x - l + aba, cy), em(mini.x, cy)),
        LadoGaveta::Direita => (em(mini.dir() - aba, cy), em(mini.dir() - l, cy)),
    };
    Encaixe {
        lado,
        aberta: aberta.dentro(area),
        fechada,
    }
}

/// A gaveta presa ao mini: com isto o lugar dela sai só de onde o mini está, a cada movimento dele.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Presa {
    pub lado: LadoGaveta,
    pub gaveta: (i32, i32),
    pub aba: i32,
    /// 0: toda atrás do mini; 1: toda à vista
    pub quanto: f32,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Presa {
    pub fn lugar(&self, mini: Ret, area: Ret) -> Ret {
        let e = encaixar_em(self.lado, mini, area, self.gaveta, self.aba);
        e.fechada.ate(e.aberta, self.quanto)
    }
}

/// O mini com outro tamanho (a troca de formato): o canto mais perto da borda da tela fica no lugar.
pub fn ancorar(velho: Ret, (l, a): (i32, i32), area: Ret) -> Ret {
    let esquerda = velho.x + velho.l / 2 < area.x + area.l / 2;
    let cima = velho.y + velho.a / 2 < area.y + area.a / 2;
    Ret {
        x: if esquerda { velho.x } else { velho.dir() - l },
        y: if cima { velho.y } else { velho.base() - a },
        l,
        a,
    }
    .dentro(area)
}

// ---------------------------------------------------------------------- janelas

pub struct Mini {
    casca: Entity<Casca>,
    _observa: [Subscription; 2],
}

impl Render for Mini {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.casca.update(cx, |me, cx| me.mini_vista(window, cx))
    }
}

/// A janela da gaveta.
struct VistaGaveta {
    casca: Entity<Casca>,
    _observa: Subscription,
}

impl Render for VistaGaveta {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.casca.update(cx, |me, cx| me.mini_gaveta_vista(window, cx))
    }
}

/// O painel do mini: a janela dele, para que lado abre e quanto está aberto.
pub struct Gaveta {
    janela: Option<AnyWindowHandle>,
    hwnd: isize,
    hwnd_mini: isize,
    mini: Ret,
    area: Ret,
    escala: f32,
    encaixe: Encaixe,
    /// 0: toda atrás do mini; 1: toda à vista
    mola: Mola,
    quadro: Instant,
    animando: bool,
    /// com o mouse em cima (ou ainda na tolerância)
    pub aberta: bool,
    vigiando: bool,
    /// o mouse está no mini, na gaveta (só onde o sistema não diz: fora do Windows)
    pub sobre: [bool; 2],
}

impl Gaveta {
    pub fn lado(&self) -> LadoGaveta {
        self.encaixe.lado
    }
    fn a_vista(&self) -> bool {
        self.aberta || self.mola.pos > 0.0
    }
}

/// Abre o mini (e minimiza a principal) ou fecha (e devolve a principal).
pub fn alternar(me: &mut Casca, window: &mut Window, cx: &mut Context<Casca>) {
    if let Some(h) = me.mini.janela.take() {
        let principal = me.mini.principal;
        let gaveta = largar(me);
        // fora do evento atual: o clique pode ter vindo da própria janela do mini
        cx.defer(move |cx| {
            fechar([gaveta, Some(h)], cx);
            if let Some(p) = principal {
                let _ = p.update(cx, |_, w, _| w.activate_window());
            }
        });
        cx.notify();
        return;
    }
    me.mini.principal = Some(window.window_handle());
    abrir(me, None, cx);
}

/// O formato mudou: a janela é refeita no tamanho novo, com o canto mais perto da borda da tela no mesmo
/// lugar (mudar o tamanho da janela viva deixava o GPUI desenhando no tamanho antigo).
pub fn reabrir(me: &mut Casca, window: &Window, cx: &mut Context<Casca>) {
    let Some(h) = me.mini.janela.take() else { return };
    let (mini, area, _) = medidas(window, cx);
    let gaveta = largar(me);
    cx.defer(move |cx| fechar([gaveta, Some(h)], cx));
    abrir(me, Some((mini, area)), cx);
}

/// Zera o que era do mini aberto; devolve a janela da gaveta, para fechar.
fn largar(me: &mut Casca) -> Option<AnyWindowHandle> {
    me.mini.topo = None;
    me.mini.formato = None;
    me.mini.pega = None;
    me.mini.arrasto = None;
    me.mini.dica = None;
    me.mini.gaveta.take().and_then(|g| g.janela)
}

fn fechar(janelas: [Option<AnyWindowHandle>; 2], cx: &mut App) {
    for h in janelas.into_iter().flatten() {
        let _ = h.update(cx, |_, w, _| w.remove_window());
    }
}

/// (mini, área útil do monitor dele, escala). No Windows, físicos; nos outros, as medidas lógicas do GPUI.
fn medidas(window: &Window, cx: &App) -> (Ret, Ret, f32) {
    let hwnd = crate::integracao::hwnd_de(window);
    if let (Some(m), Some(a)) = (sistema::ret_janela(hwnd), sistema::area_util(hwnd)) {
        return (m, a, window.scale_factor());
    }
    let mini = logico(window.bounds());
    let area = window.display(cx).map_or(mini, |d| logico(d.visible_bounds()));
    (mini, area, 1.0)
}

fn logico(b: Bounds<gpui_kit::Pixels>) -> Ret {
    let n = |p: gpui_kit::Pixels| f32::from(p).round() as i32;
    Ret {
        x: n(b.origin.x),
        y: n(b.origin.y),
        l: n(b.size.width),
        a: n(b.size.height),
    }
}

fn em_pixels((l, a): (f32, f32), escala: f32) -> (i32, i32) {
    ((l * escala).round() as i32, (a * escala).round() as i32)
}

fn opcoes(r: Ret, escala: f32) -> WindowOptions {
    let p = |v: i32| px(v as f32 / escala);
    WindowOptions {
        titlebar: None,
        kind: WindowKind::PopUp,
        is_resizable: false,
        is_movable: true,
        focus: false,
        // o mini quase nunca tem o foco: sem isto o GPUI o desenha a 30 quadros por segundo, e o deslize engasga
        inactive_frame_interval: None,
        // no Windows nasce escondida e aparece já no lugar exato (`sistema::posicionar`)
        show: !cfg!(windows),
        // opaca: a transparência do Windows (SetWindowCompositionAttribute) cortava a sombra num retângulo e
        // deixava restos da tela de trás nos cantos; os cantos redondos vêm do próprio DWM (`sistema::moldura_mini`)
        window_background: WindowBackgroundAppearance::Opaque,
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(p(r.x), p(r.y)),
            size: size(p(r.l), p(r.a)),
        })),
        ..Default::default()
    }
}

/// Abre a janela do mini: no lugar da anterior (`de`: onde ela estava e a área útil dali), ou no canto de
/// baixo à direita da tela, minimizando a principal.
fn abrir(me: &Casca, de: Option<(Ret, Ret)>, cx: &mut Context<Casca>) {
    // lido daqui (a casca está no meio de uma atualização: ler a entidade de novo entraria em pânico)
    let capa = me.motor.config().tocando.mini_estilo == "capa";
    let casca = cx.entity();
    let principal = me.mini.principal;
    // fora da atualização da casca: abrir a janela já desenha o mini, que lê a casca
    cx.defer(move |cx| {
        let tela = cx
            .primary_display()
            .map_or(Ret::entre(0, 0, 1280, 720), |d| logico(d.visible_bounds()));
        let provisorio = no_lugar(de, tela, capa, 1.0);
        let alvo = casca.clone();
        let aberta = cx.open_window(opcoes(provisorio, 1.0), move |window, cx| {
            cx.new(|cx| Mini {
                _observa: [
                    cx.observe(&alvo, |_, _, cx| cx.notify()),
                    cx.observe_window_bounds(window, |m: &mut Mini, w, cx| {
                        m.casca.update(cx, |me, cx| me.mini_moveu(w, cx));
                    }),
                ],
                casca: alvo,
            })
        });
        let h: AnyWindowHandle = match aberta {
            Ok(h) => h.into(),
            Err(e) => {
                casca.update(cx, |me, cx| {
                    me.avisar(trf!("Não consegui abrir o miniplayer: {e}", e = e), true);
                    cx.notify();
                });
                return;
            }
        };
        let _ = h.update(cx, |_, window, cx| {
            let hwnd_mini = crate::integracao::hwnd_de(window);
            let escala = if cfg!(windows) { window.scale_factor() } else { 1.0 };
            let area = de.map_or_else(|| sistema::area_util(0).unwrap_or(tela), |d| d.1);
            let mini = no_lugar(de, area, capa, escala);
            sistema::posicionar(hwnd_mini, 0, mini, true);
            let gaveta = em_pixels(tamanho_gaveta(capa), escala);
            casca.update(cx, |me, cx| {
                me.mini.janela = Some(h);
                me.mini.gaveta = Some(Gaveta {
                    janela: None,
                    hwnd: 0,
                    hwnd_mini,
                    mini,
                    area,
                    escala,
                    encaixe: encaixar(mini, area, gaveta, (ABA * escala).round() as i32),
                    mola: Mola::de("smooth", 0.0),
                    quadro: Instant::now(),
                    animando: false,
                    aberta: false,
                    vigiando: false,
                    sobre: [false; 2],
                });
                cx.notify();
            });
        });
        if cfg!(windows) {
            abrir_gaveta(&casca, cx);
        }
        casca.update(cx, |me, cx| me.mini_animar(cx));
        if de.is_none()
            && let Some(p) = principal
        {
            let _ = p.update(cx, |_, w, _| w.minimize_window());
        }
    });
}

/// Onde o mini abre: ancorado na janela anterior, ou no canto de baixo à direita de `area`.
fn no_lugar(de: Option<(Ret, Ret)>, area: Ret, capa: bool, escala: f32) -> Ret {
    let m = (MARGEM * escala).round() as i32;
    let (x, y) = (area.dir() - m, area.base() - m);
    let (velho, area) = de.unwrap_or((Ret::entre(x, y, x, y), area));
    ancorar(velho, em_pixels(tamanho(capa), escala), area)
}

/// Cria a janela da gaveta. No Windows uma vez só, escondida atrás do mini (dali em diante ela só anda);
/// nos outros sistemas uma janela aberta não muda de lugar, então ela nasce aberta e fecha ao sair.
fn abrir_gaveta(casca: &Entity<Casca>, cx: &mut App) {
    let Some((r, escala, dono)) = casca.read(cx).mini.gaveta.as_ref().map(|g| {
        let r = if cfg!(windows) {
            g.encaixe.fechada
        } else {
            g.encaixe.aberta
        };
        (r, g.escala, g.hwnd_mini)
    }) else {
        return;
    };
    let alvo = casca.clone();
    let aberta = cx.open_window(opcoes(r, escala), move |_, cx| {
        cx.new(|cx| VistaGaveta {
            // escondida, não gasta quadros
            _observa: cx.observe(&alvo, |_, c, cx| {
                if c.read(cx).mini.gaveta.as_ref().is_some_and(Gaveta::a_vista) {
                    cx.notify();
                }
            }),
            casca: alvo,
        })
    });
    let Ok(h) = aberta else { return };
    let h: AnyWindowHandle = h.into();
    let hwnd = h
        .update(cx, |_, w, _| crate::integracao::hwnd_de(w))
        .unwrap_or_default();
    sistema::sem_ativar(hwnd);
    sistema::prender_gaveta(dono);
    casca.update(cx, |me, cx| {
        let Some(g) = me.mini.gaveta.as_mut().filter(|g| g.hwnd_mini == dono) else {
            return;
        };
        g.janela = Some(h);
        g.hwnd = hwnd;
        // a moldura e o "por cima" valem também para ela
        me.mini.topo = None;
        cx.notify();
    });
}

// ---------------------------------------------------------------------- abrir, fechar e andar

impl Casca {
    /// As janelas do mini e da gaveta, para o Windows (0: ainda não existe).
    pub(crate) fn mini_hwnds(&self) -> [isize; 2] {
        self.mini.gaveta.as_ref().map_or([0; 2], |g| [g.hwnd_mini, g.hwnd])
    }

    /// Quanto da gaveta aparece agora: toda com o mouse em cima; o nome e o progresso com a música sempre à
    /// vista (na vertical basta uma fatia; de lado, toda); senão nada.
    fn mini_alvo(&self, g: &Gaveta) -> f32 {
        let c = &self.motor.config().tocando;
        if g.aberta {
            1.0
        } else if c.mini_estilo == "capa" && c.mini_sempre_musica {
            match g.lado() {
                LadoGaveta::Cima | LadoGaveta::Baixo => REPOUSO / (tamanho_gaveta(true).1 - ABA),
                LadoGaveta::Esquerda | LadoGaveta::Direita => 1.0,
            }
        } else {
            0.0
        }
    }

    /// O mouse chegou no mini ou na gaveta (ou o cadeado precisa ser visto): abre e passa a vigiar a saída.
    pub(crate) fn mini_abrir_gaveta(&mut self, cx: &mut Context<Self>) {
        let Some(g) = self.mini.gaveta.as_mut() else { return };
        if g.aberta {
            return;
        }
        g.aberta = true;
        let vigiando = std::mem::replace(&mut g.vigiando, true);
        let dono = g.hwnd_mini;
        cx.notify();
        self.mini_animar(cx);
        if vigiando {
            return;
        }
        cx.tarefa(async move |me, cx| {
            let mut fora: Option<Instant> = None;
            loop {
                cx.background_executor().timer(Duration::from_millis(60)).await;
                let segue = me.update(cx, |me, cx| {
                    let segurar = sistema::mouse_apertado() || me.mini.arrasto.is_some() || me.mini.pisca_trava;
                    let tocado = me.acesso.mini_toque.map(|q| q.elapsed() < SEM_TOQUE);
                    let Some(g) = me.mini.gaveta.as_mut().filter(|g| g.hwnd_mini == dono) else {
                        return false;
                    };
                    let dentro = match tocado {
                        Some(sim) if crate::acesso_ui::toque() => sim,
                        _ => sistema::mouse_em(&[g.hwnd_mini, g.hwnd]).unwrap_or(g.sobre[0] || g.sobre[1]),
                    };
                    if dentro || segurar {
                        fora = None;
                        return true;
                    }
                    if fora.get_or_insert_with(Instant::now).elapsed() < TOLERANCIA {
                        return true;
                    }
                    g.aberta = false;
                    g.vigiando = false;
                    me.mini.dica = None;
                    cx.notify();
                    me.mini_animar(cx);
                    false
                });
                if !segue.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Um toque no mini ou na gaveta: abre a gaveta e conta o tempo de novo.
    pub(crate) fn mini_tocou(&mut self, cx: &mut Context<Self>) {
        if gpui_kit::acesso::ultima_entrada() == gpui_kit::acesso::Entrada::Toque {
            self.acesso.mini_toque = Some(Instant::now());
            self.mini_abrir_gaveta(cx);
        }
    }

    /// O dedo leva o mini: a janela anda o mesmo que ele. (O laço de mover do Windows só segue o mouse.)
    pub(crate) fn mini_levar(&mut self, dedo: (f32, f32), window: &Window, cx: &App) {
        let (agora, area, escala) = medidas(window, cx);
        let tela = (agora.x as f32 + dedo.0 * escala, agora.y as f32 + dedo.1 * escala);
        let (de, pega) = *self.acesso.mini_levado.get_or_insert((agora, tela));
        let anda = |v: i32, d: f32, min: i32, max: i32| (v + d.round() as i32).clamp(min, max.max(min));
        let r = Ret {
            x: anda(de.x, tela.0 - pega.0, area.x, area.dir() - de.l),
            y: anda(de.y, tela.1 - pega.1, area.y, area.base() - de.a),
            ..de
        };
        if let Some(g) = &self.mini.gaveta {
            sistema::posicionar(g.hwnd_mini, 0, r, true);
        }
    }

    /// O mini andou (arrastado, ou o Windows mudou a tela): a gaveta vai junto, e o lado é refeito.
    pub(crate) fn mini_moveu(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (mini, area, escala) = medidas(window, cx);
        let (tam, aba) = self.mini_medidas_gaveta(escala);
        let Some(g) = self.mini.gaveta.as_mut() else { return };
        if (g.mini, g.area, g.escala) == (mini, area, escala) {
            return;
        }
        (g.mini, g.area, g.escala) = (mini, area, escala);
        // no mesmo lado por enquanto: quem troca é `mini_passo`, com ela escondida
        g.encaixe = encaixar_em(g.encaixe.lado, mini, area, tam, aba);
        self.mini_por_gaveta();
        self.mini_animar(cx);
    }

    fn mini_medidas_gaveta(&self, escala: f32) -> ((i32, i32), i32) {
        let capa = self.motor.config().tocando.mini_estilo == "capa";
        (em_pixels(tamanho_gaveta(capa), escala), (ABA * escala).round() as i32)
    }

    /// Faz a gaveta andar até o alvo de agora, nos quadros da janela do mini (a principal está minimizada).
    pub(crate) fn mini_animar(&mut self, cx: &mut Context<Self>) {
        let (Some(h), Some(g)) = (self.mini.janela, self.mini.gaveta.as_mut()) else {
            return;
        };
        if std::mem::replace(&mut g.animando, true) {
            return;
        }
        g.quadro = Instant::now();
        let casca = cx.entity();
        cx.defer(move |cx| {
            let _ = h.update(cx, |_, w, _| agendar(w, casca));
        });
    }

    /// Um quadro do deslize. Devolve se ainda falta andar.
    fn mini_passo(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(g) = self.mini.gaveta.as_ref() else {
            return false;
        };
        let (tam, aba) = self.mini_medidas_gaveta(g.escala);
        let certo = encaixar(g.mini, g.area, tam, aba);
        // para trocar de lado ela recolhe primeiro, e sai pelo outro
        let trocar = certo.lado != g.encaixe.lado;
        let alvo = if trocar { 0.0 } else { self.mini_alvo(g) };
        let saltar = self.aparencia.reduzido || !cfg!(windows);
        let Some(g) = self.mini.gaveta.as_mut() else {
            return false;
        };
        let dt = g.quadro.elapsed().as_secs_f32();
        g.quadro = Instant::now();
        g.mola.ir(alvo);
        if saltar {
            g.mola.saltar();
        } else {
            g.mola.avancar(dt);
        }
        let parou = g.mola.repousou();
        let trocou = parou && trocar;
        if trocou {
            g.encaixe = certo;
            // a ordem das linhas e a margem da aba dependem do lado
            cx.notify();
        }
        let segue = !parou || trocou;
        g.animando = segue;
        self.mini_por_gaveta();
        if !cfg!(windows) && !segue {
            self.mini_gaveta_sem_mover(cx);
        }
        segue
    }

    /// Põe a janela da gaveta onde a mola está, logo atrás do mini. Dali em diante ela anda junto com ele
    /// sozinha (`sistema::por_gaveta`).
    pub(crate) fn mini_por_gaveta(&self) {
        let Some(g) = &self.mini.gaveta else { return };
        if g.hwnd == 0 {
            return;
        }
        let (gaveta, aba) = self.mini_medidas_gaveta(g.escala);
        let presa = Presa {
            lado: g.lado(),
            gaveta,
            aba,
            quanto: g.mola.pos.clamp(0.0, 1.0),
        };
        sistema::por_gaveta(g.hwnd_mini, g.hwnd, presa);
    }

    /// Fora do Windows: a janela da gaveta existe só enquanto aberta.
    fn mini_gaveta_sem_mover(&mut self, cx: &mut Context<Self>) {
        let Some(g) = self.mini.gaveta.as_mut() else { return };
        let mostrar = g.mola.pos > 0.0;
        let velha = g.janela.take();
        let casca = cx.entity();
        cx.defer(move |cx| {
            fechar([velha, None], cx);
            if mostrar {
                abrir_gaveta(&casca, cx);
            }
        });
    }
}

fn agendar(w: &Window, casca: Entity<Casca>) {
    w.on_next_frame(move |w, cx| {
        if casca.update(cx, |me, cx| me.mini_passo(cx)) {
            agendar(w, casca);
        }
    });
}

#[cfg(test)]
mod testes {
    use super::LadoGaveta::{Baixo, Cima, Direita, Esquerda};
    use super::*;

    const TELA: Ret = Ret {
        x: 0,
        y: 0,
        l: 1920,
        a: 1040,
    };
    const GAVETA: (i32, i32) = (288, 168);

    fn mini(x: i32, y: i32) -> Ret {
        Ret { x, y, l: 288, a: 288 }
    }

    fn contem(fora: Ret, r: Ret) -> bool {
        r.x >= fora.x && r.y >= fora.y && r.dir() <= fora.dir() && r.base() <= fora.base()
    }

    /// Quanto a gaveta alcança por trás do mini.
    fn sobreposto(a: Ret, b: Ret) -> i32 {
        let l = a.dir().min(b.dir()) - a.x.max(b.x);
        let h = a.base().min(b.base()) - a.y.max(b.y);
        l.max(0) * h.max(0)
    }

    #[test]
    fn abre_para_o_lado_com_mais_espaco_na_vertical() {
        for x in [0, 816, 1632] {
            assert_eq!(encaixar(mini(x, 752), TELA, GAVETA, 12).lado, Cima);
            assert_eq!(encaixar(mini(x, 0), TELA, GAVETA, 12).lado, Baixo);
        }
        // no meio exato, para baixo
        assert_eq!(encaixar(mini(816, 376), TELA, GAVETA, 12).lado, Baixo);
        assert_eq!(encaixar(mini(816, 377), TELA, GAVETA, 12).lado, Cima);
    }

    #[test]
    fn nunca_sai_da_tela_e_so_a_aba_fica_atras() {
        for x in (0..=1632).step_by(48) {
            for y in (0..=752).step_by(47) {
                let m = mini(x, y);
                let e = encaixar(m, TELA, GAVETA, 12);
                assert!(contem(TELA, e.aberta), "{m:?} {e:?}");
                assert!(contem(m, e.fechada), "{m:?} {e:?}");
                assert_eq!(sobreposto(m, e.aberta), 288 * 12, "{m:?} {e:?}");
            }
        }
    }

    #[test]
    fn sem_espaco_na_vertical_abre_de_lado() {
        // um monitor baixo: nem em cima nem embaixo cabem 156
        let baixa = Ret { a: 420, ..TELA };
        let e = encaixar(mini(1632, 60), baixa, GAVETA, 12);
        assert_eq!(e.lado, Esquerda);
        assert_eq!((e.aberta.x, e.aberta.y), (1356, 120));
        let e = encaixar(mini(0, 60), baixa, GAVETA, 12);
        assert_eq!(e.lado, Direita);
        assert!(contem(baixa, e.aberta) && contem(mini(0, 60), e.fechada));
        // encostado em cima sobram 132 embaixo: ainda de lado
        assert_eq!(encaixar(mini(0, 0), baixa, GAVETA, 12).lado, Direita);
    }

    #[test]
    fn segundo_monitor_com_origem_negativa_e_outra_escala() {
        // à esquerda do principal, a 200%
        let area = Ret::entre(-3840, -700, 0, 1380);
        let m = Ret::entre(-576, 804, 0, 1380);
        let e = encaixar(m, area, (576, 336), 24);
        assert_eq!(e.lado, Cima);
        assert!(contem(area, e.aberta));
        assert_eq!(e.aberta.base(), m.y + 24);
    }

    #[test]
    fn mini_meio_fora_da_tela_nao_leva_a_gaveta_junto() {
        for (x, y) in [(1800, 300), (-150, 900), (900, -100)] {
            assert!(contem(TELA, encaixar(mini(x, y), TELA, GAVETA, 12).aberta));
        }
        // numa tela em que nada cabe, ainda assim dentro dela
        let toco = Ret::entre(0, 0, 300, 300);
        assert!(contem(toco, encaixar(mini(6, 6), toco, GAVETA, 12).aberta));
    }

    #[test]
    fn presa_a_gaveta_anda_o_mesmo_que_o_mini() {
        for lado in [Cima, Baixo, Esquerda, Direita] {
            for quanto in [0.0, 0.35, 0.56, 1.0] {
                let p = Presa {
                    lado,
                    gaveta: GAVETA,
                    aba: 12,
                    quanto,
                };
                let ini = p.lugar(mini(500, 300), TELA);
                // um arrasto rápido, de saltos grandes e desiguais, longe das bordas
                for (dx, dy) in [(1, 0), (130, -40), (-77, 211), (600, 90)] {
                    let r = p.lugar(mini(500 + dx, 300 + dy), TELA);
                    assert_eq!((r.x - ini.x, r.y - ini.y), (dx, dy), "{lado:?} {quanto}");
                }
            }
        }
    }

    #[test]
    fn a_troca_de_formato_prende_o_canto_mais_perto_da_borda() {
        let r = ancorar(mini(1608, 728), (380, 112), TELA);
        assert_eq!((r.dir(), r.base()), (1896, 1016));
        let r = ancorar(mini(24, 24), (380, 112), TELA);
        assert_eq!((r.x, r.y), (24, 24));
        // e volta sem sair do lugar
        assert_eq!(ancorar(r, (288, 288), TELA), mini(24, 24));
        assert!(contem(TELA, ancorar(mini(1700, 900), (380, 112), TELA)));
    }
}
