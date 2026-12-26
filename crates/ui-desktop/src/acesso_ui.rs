//! Acessibilidade e toque (Configurações › Acessibilidade): quando o modo toque liga e desliga, o tamanho dos alvos, a
//! barra de rolagem, o alto contraste e o teclado na tela. O que vale para qualquer elemento está em
//! `vendor/gpui-pre/src/acesso.rs`; aqui se decide o quê e quando.

use crate::registro_ui::Ouvir as _;
use std::cell::Cell;
use std::time::{Duration, Instant};

use engine::config::Acessibilidade;
use gpui_kit::acesso::{Acesso, Entrada, EstiloBarra, ultima_entrada};
use gpui_kit::{ClickEvent, Context, FocusHandle, KeyDownEvent, Window, px};

use crate::app::Casca;
use crate::cor::{Cor, com_alfa, contraste as razao, hsla};
use crate::tokens::{Papeis, t};

thread_local! {
    static TOQUE: Cell<bool> = const { Cell::new(false) };
    static REVELAR: Cell<bool> = const { Cell::new(false) };
    static ALVO: Cell<f32> = const { Cell::new(0.0) };
    static CONTRASTE: Cell<bool> = const { Cell::new(false) };
    static TRILHO: Cell<f32> = const { Cell::new(14.0) };
    static PIOR: Cell<Cor> = const { Cell::new([0.0, 0.0, 0.0, 1.0]) };
}

/// O modo toque depois desta entrada. No automático o teclado não muda nada: digitar com um teclado de verdade ao lado
/// de uma tela de toque não encolhe os botões.
pub fn modo_toque(opcao: &str, antes: bool, entrada: Entrada) -> bool {
    match (opcao, entrada) {
        ("sempre", _) => true,
        ("nunca", _) => false,
        (_, Entrada::Toque) => true,
        (_, Entrada::Mouse) => false,
        (_, Entrada::Teclado) => antes,
    }
}

/// O modo toque está ligado?
pub fn toque() -> bool {
    TOQUE.get()
}

/// A altura (ou largura) de um controle ou de uma linha que se toca: nunca menos que o alvo mínimo em uso.
pub fn alvo(medida: f32) -> f32 {
    medida.max(ALVO.get())
}

/// A opacidade do que só aparece com o mouse em cima: no toque e no teclado não há mouse, então fica à vista.
pub fn revelar(h: f32) -> f32 {
    if REVELAR.get() { 1.0 } else { h }
}

/// Alto contraste ligado?
pub fn contraste() -> bool {
    CONTRASTE.get()
}

/// O alto contraste pela opção e pelo Windows.
pub fn quer_contraste(opcao: &str, do_windows: bool) -> bool {
    match opcao {
        "sim" => true,
        "nao" => false,
        _ => do_windows,
    }
}

/// A largura que a barra de rolagem ocupa.
pub fn trilho() -> f32 {
    TRILHO.get()
}

/// O que sobra para o conteúdo de uma página que rola, com a barra (a comum ou a larga) ao lado dele.
pub fn ao_lado_da_barra(largura: f32) -> f32 {
    largura - trilho() - 2.0
}

/// O contraste mínimo do texto no acento: AA, com folga para o texto sobre uma etiqueta tingida com o próprio acento,
/// ou AAA no alto contraste.
pub fn minimo_do_texto() -> f32 {
    if contraste() { 7.0 } else { t().contraste_texto + 0.9 }
}

/// Os papéis do tema em alto contraste: fundo puro, texto puro e contornos que se veem.
pub fn contrastar(p: Papeis) -> Papeis {
    let cinza = |x: f32| -> Cor { [x, x, x, 1.0] };
    if crate::cor::luminancia(p.bg) < 0.2 {
        Papeis {
            bg: cinza(0.0),
            surface: cinza(0.0),
            surface_raised: cinza(0.07),
            surface_overlay: cinza(0.05),
            outline: cinza(0.80),
            text: cinza(1.0),
            text_muted: cinza(0.92),
            text_faint: cinza(0.85),
            scrim: p.scrim,
        }
    } else {
        Papeis {
            bg: cinza(1.0),
            surface: cinza(1.0),
            surface_raised: cinza(0.95),
            surface_overlay: cinza(1.0),
            outline: cinza(0.25),
            text: cinza(0.0),
            text_muted: cinza(0.12),
            text_faint: cinza(0.20),
            scrim: p.scrim,
        }
    }
}

/// Os papéis do tema como estão em uso (com o alto contraste, se ligado).
pub fn papeis(p: Papeis) -> Papeis {
    if contraste() { contrastar(p) } else { legiveis(p) }
}

/// Uma cor de aviso (erro, atenção, sucesso, estado) como texto ou ícone: o mesmo tom, legível no tema em uso, também
/// sobre uma etiqueta tingida com a própria cor.
pub fn tom(c: Cor) -> gpui_kit::Hsla {
    let minimo = if contraste() { 7.0 } else { 5.5 };
    hsla(crate::cor::legivel(c, PIOR.get(), minimo))
}

/// A superfície do tema que dá menos contraste com o texto.
pub fn pior_superficie(p: &Papeis) -> Cor {
    [p.bg, p.surface, p.surface_raised, p.surface_overlay]
        .into_iter()
        .min_by(|a, b| razao(p.text, *a).total_cmp(&razao(p.text, *b)))
        .unwrap_or(p.surface)
}

/// Os textos secundários com o contraste AA sobre a pior superfície do tema, com folga para o fundo que clareia no
/// passar do mouse. Vale também para os temas prontos e os da pessoa.
pub fn legiveis(mut p: Papeis) -> Papeis {
    let superficies = [p.bg, p.surface, p.surface_raised, p.surface_overlay];
    for (c, minimo) in [(&mut p.text_muted, 6.2), (&mut p.text_faint, 5.4)] {
        for f in superficies {
            *c = crate::cor::legivel(*c, f, minimo);
        }
    }
    p
}

/// O maior tamanho de texto feito só pelas letras; daí em diante a interface cresce junto, para nada ser cortado.
pub const TEXTO_MAX: f32 = 1.4;

/// (escala das letras, escala da interface) para o tamanho de texto pedido.
pub fn partes_do_texto(k: f32) -> (f32, f32) {
    let k = if k.is_finite() { k.clamp(0.8, 2.0) } else { 1.0 };
    let letras = k.min(TEXTO_MAX);
    (letras, k / letras)
}

/// O Windows está em alto contraste?
#[cfg(windows)]
pub fn contraste_do_windows() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    /// `HIGHCONTRASTW` (winuser.h)
    #[repr(C)]
    struct AltoContraste {
        tamanho: u32,
        marcas: u32,
        esquema: *mut u16,
    }
    let mut x = AltoContraste {
        tamanho: std::mem::size_of::<AltoContraste>() as u32,
        marcas: 0,
        esquema: std::ptr::null_mut(),
    };
    // SAFETY: a estrutura tem o tamanho que informa e vive até a chamada voltar
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            x.tamanho,
            Some((&raw mut x).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && x.marcas & 1 != 0
}

#[cfg(not(windows))]
pub fn contraste_do_windows() -> bool {
    false
}

/// Um passo num controle de valor pelas setas do teclado.
pub fn passo_da_tecla(ev: &KeyDownEvent) -> Option<f32> {
    if ev.keystroke.modifiers.modified() {
        return None;
    }
    match ev.keystroke.key.as_str() {
        "right" | "up" => Some(1.0),
        "left" | "down" => Some(-1.0),
        _ => None,
    }
}

/// O que a janela guarda de um quadro para o outro.
pub struct Estado {
    /// O menu aberto e o diálogo aberto: o Tab não sai deles.
    pub foco_menu: FocusHandle,
    pub foco_dialogo: FocusHandle,
    /// Quem tinha o foco quando o menu e o diálogo abriram, para devolver ao fechar.
    antes_do_menu: Option<FocusHandle>,
    /// O foco do quadro anterior: o diálogo já abre com o cursor num campo dele.
    antes: Option<FocusHandle>,
    antes_do_dialogo: Option<FocusHandle>,
    menu_visto: bool,
    dialogo_visto: bool,
    /// O pé do botão apertado pelo teclado: o menu dele abre ali, não onde o mouse ficou.
    pub botao_do_teclado: Option<(f32, f32)>,
    windows_visto: Option<(Instant, bool)>,
    aplicado: Option<(bool, bool, f32, bool, f32, bool)>,
    /// O teclado na tela foi pedido.
    teclado: bool,
    /// Quanto dele cobre a janela (px lógicos).
    pub coberto: f32,
    /// O último toque no miniplayer: sem mouse para sair de cima, a gaveta fecha depois de um tempo sem toque.
    pub mini_toque: Option<Instant>,
    /// O mini levado pelo dedo: onde a janela estava e onde o dedo pegou, na tela.
    pub mini_levado: Option<(crate::telas::mini::Ret, (f32, f32))>,
}

impl Estado {
    /// A opção mudou: pergunta de novo ao Windows no próximo quadro.
    pub fn reler_windows(&mut self) {
        self.windows_visto = None;
    }

    pub fn novo(cx: &gpui_kit::App) -> Self {
        Self {
            foco_menu: cx.focus_handle(),
            foco_dialogo: cx.focus_handle(),
            antes_do_menu: None,
            antes: None,
            antes_do_dialogo: None,
            menu_visto: false,
            dialogo_visto: false,
            botao_do_teclado: None,
            windows_visto: None,
            aplicado: None,
            teclado: false,
            coberto: 0.0,
            mini_toque: None,
            mini_levado: None,
        }
    }
}

impl Casca {
    /// Um botão foi acionado: guarda de onde abrir o menu dele, se foi pelo teclado.
    pub fn anotar_clique(&mut self, ev: &ClickEvent) {
        let p = ev.position();
        let ponto = (f32::from(p.x), f32::from(p.y));
        self.acesso.botao_do_teclado = ev.is_keyboard().then_some(ponto);
        if ev.is_keyboard() {
            self.ponto_menu = ponto;
        }
    }

    fn menu_aberto(&self) -> bool {
        self.menu.is_some() || (self.dialogos.suspenso.is_some() && !self.dialogos.suspenso_fechando)
    }

    fn dialogo_aberto(&self) -> bool {
        self.dialogos.dialogo.is_some() && !self.dialogos.dialogo_fechando
    }

    /// Tab, Shift Tab e as setas de um menu: o próximo controle, sem sair do menu ou do diálogo aberto.
    pub fn andar_foco(&mut self, tras: bool, window: &mut Window, cx: &mut Context<Self>) {
        let dentro = if self.menu_aberto() {
            Some(self.acesso.foco_menu.clone())
        } else if self.dialogo_aberto() {
            Some(self.acesso.foco_dialogo.clone())
        } else {
            None
        };
        // a volta inteira sem achar nada (um diálogo sem controles) termina no limite
        for _ in 0..2000 {
            if tras {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            if dentro.as_ref().is_none_or(|d| d.contains_focused(window, cx)) {
                break;
            }
        }
        cx.notify();
    }

    /// Setas dentro de um menu aberto. Devolve se a tecla era do menu.
    pub fn tecla_no_menu(&mut self, tecla: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.menu_aberto() || !matches!(tecla, "up" | "down") {
            return false;
        }
        self.andar_foco(tecla == "up", window, cx);
        true
    }

    /// Menus e diálogos: guarda o foco quando abrem, põe o primeiro item em foco se a pessoa está no teclado, e devolve
    /// o foco quando fecham.
    pub fn quadro_foco(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let teclado = window.last_input_was_keyboard();
        let atual = window.focused(cx).filter(|f| *f != self.foco);
        let (menu, dialogo) = (self.menu_aberto(), self.dialogo_aberto());
        let mut devolver = None;
        if dialogo != std::mem::replace(&mut self.acesso.dialogo_visto, dialogo) {
            if dialogo {
                // aberto por um item de menu: quem volta a ter o foco é o botão que abriu o menu
                self.acesso.antes_do_dialogo = self.acesso.antes_do_menu.take().or(self.acesso.antes.clone());
            } else {
                devolver = self.acesso.antes_do_dialogo.take();
            }
        }
        if menu != std::mem::replace(&mut self.acesso.menu_visto, menu) {
            if menu {
                self.acesso.antes_do_menu = self.acesso.antes.clone();
                if teclado {
                    let casca = cx.entity().downgrade();
                    // depois do desenho, quando os itens já existem
                    window.on_next_frame(move |w, cx| {
                        let _ = casca.update(cx, |me, cx| me.andar_foco(false, w, cx));
                    });
                    cx.notify();
                }
            } else if !dialogo || devolver.is_none() {
                devolver = self.acesso.antes_do_menu.take().or(devolver);
            }
        }
        if !menu && !dialogo {
            self.acesso.antes = atual;
        }
        if teclado && let Some(f) = devolver {
            window.defer(cx, move |w, cx| w.focus(&f, cx));
        }
    }

    fn opcoes_acesso(&self) -> Acessibilidade {
        self.motor.config().acessibilidade.clone()
    }

    /// No começo de cada quadro: decide o modo toque e o que vale para todos os elementos.
    pub fn quadro_acesso(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let op = self.opcoes_acesso();
        let entrada = ultima_entrada();
        // com o dedo na tela nada muda de tamanho: o toque cairia fora do botão que a pessoa mirou
        if !window.dedo_na_tela() {
            TOQUE.set(modo_toque(&op.toque, toque(), entrada));
        }
        let toque = toque();
        REVELAR.set(toque || entrada == Entrada::Teclado);
        ALVO.set(if toque || op.alvos_maiores { t().alvo_toque } else { 0.0 });

        let agora = Instant::now();
        let do_windows = match self.acesso.windows_visto {
            Some((quando, v)) if agora.duration_since(quando) < Duration::from_secs(1) => v,
            _ => {
                let v = op.alto_contraste == "sistema" && contraste_do_windows();
                self.acesso.windows_visto = Some((agora, v));
                v
            }
        };
        let alto = quer_contraste(&op.alto_contraste, do_windows);
        if alto != CONTRASTE.replace(alto) {
            let m = self.aparencia.modo_tema;
            self.mudar_tema(m, window);
            self.recalcular_acento(cx);
        }

        let papeis = self.papeis();
        PIOR.set(pior_superficie(&papeis));
        let (trilho, polegar) = if op.barra_larga {
            (t().medida("scrollbar-wide"), t().medida("scrollbar-wide-thumb"))
        } else {
            (t().medida("scrollbar"), t().medida("scrollbar-thumb"))
        };
        TRILHO.set(trilho);
        let forca = if alto { 0.85 } else { 0.38 };
        gpui_kit::acesso::definir(Acesso {
            barra: Some(EstiloBarra {
                trilho: px(trilho),
                polegar: px(polegar),
                polegar_min: px(alvo(t().medida("scrollbar-thumb-min"))),
                cor: hsla(com_alfa(papeis.text, forca)),
                cor_sobre: hsla(com_alfa(papeis.text, (forca + 0.2).min(1.0))),
                cor_agarrada: hsla(self.acento()),
            }),
            alvo_min: (ALVO.get() > 0.0).then(|| px(ALVO.get())),
            foco_sempre: op.foco_sempre,
            anel: Some(crate::render::anel_de_foco()),
        });
        // as cores mudam em mola a cada quadro; só o que muda o tamanho das coisas refaz as partes guardadas
        let agora = (toque, REVELAR.get(), ALVO.get(), op.foco_sempre, trilho, alto);
        if self.acesso.aplicado.replace(agora).is_some_and(|antes| antes != agora) {
            window.refresh();
            cx.notify();
        }
    }

    /// O teclado na tela: aparece quando um campo ganha o foco pelo toque, e o app se encolhe para o campo não ficar
    /// embaixo dele.
    pub fn quadro_teclado(&mut self, digitando: bool, window: &mut Window, cx: &mut Context<Self>) {
        let quer = toque() && digitando;
        if quer == self.acesso.teclado {
            return;
        }
        self.acesso.teclado = quer;
        let hwnd = self.integracao.hwnd;
        if !quer {
            self.acesso.coberto = 0.0;
        }
        // numa tarefa: as chamadas ao sistema podem entregar mensagens à janela, com o app já livre
        cx.tarefa_em(window, async move |este, cx| {
            crate::sistema::teclado_na_tela(hwnd, quer);
            if !quer {
                return;
            }
            loop {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                let cobre = crate::sistema::teclado_cobre(hwnd);
                let segue = este.update_in(cx, |me, w, cx| {
                    if !me.acesso.teclado {
                        return false;
                    }
                    let c = (cobre / w.scale_factor()).max(0.0);
                    if (c - me.acesso.coberto).abs() > 0.5 {
                        me.acesso.coberto = c;
                        w.mostrar_o_foco();
                        cx.notify();
                    }
                    true
                });
                if !matches!(segue, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_pagina_deixa_o_lugar_da_barra() {
        for (barra, sobra) in [("scrollbar", 1000.0 - 16.0), ("scrollbar-wide", 1000.0 - 24.0)] {
            TRILHO.set(t().medida(barra));
            assert_eq!(ao_lado_da_barra(1000.0), sobra, "{barra}");
        }
        TRILHO.set(t().medida("scrollbar"));
    }

    #[test]
    fn o_modo_toque_segue_a_ultima_entrada() {
        let auto = |antes, e| modo_toque("auto", antes, e);
        assert!(auto(false, Entrada::Toque));
        assert!(!auto(true, Entrada::Mouse));
        assert!(auto(true, Entrada::Teclado), "o teclado não tira do modo toque");
        assert!(!auto(false, Entrada::Teclado), "nem põe");
        assert!(modo_toque("sempre", false, Entrada::Mouse));
        assert!(!modo_toque("nunca", true, Entrada::Toque));
    }

    #[test]
    fn texto_a_200_por_cento_divide_entre_letras_e_interface() {
        assert_eq!(partes_do_texto(1.0), (1.0, 1.0));
        assert_eq!(
            partes_do_texto(1.2),
            (1.2, 1.0),
            "os tamanhos de antes não mexem na interface"
        );
        let (a, b) = partes_do_texto(2.0);
        assert!((a * b - 2.0).abs() < 0.001 && a <= TEXTO_MAX);
        assert_eq!(partes_do_texto(f32::NAN), (1.0, 1.0));
    }

    #[test]
    fn textos_secundarios_passam_no_aa_nos_tres_temas() {
        let tk = crate::tokens::padrao();
        assert!(
            razao(tk.escuro.text_faint, tk.escuro.surface_overlay) < 4.5,
            "o tema puro não passa"
        );
        for p in [tk.escuro, tk.claro, tk.preto].map(legiveis) {
            for fundo in [p.bg, p.surface, p.surface_raised, p.surface_overlay] {
                for texto in [p.text, p.text_muted, p.text_faint] {
                    assert!(razao(texto, fundo) >= 4.5, "{texto:?} sobre {fundo:?}");
                }
            }
        }
    }

    #[test]
    fn alto_contraste_passa_no_aaa_nos_tres_temas() {
        let tk = crate::tokens::padrao();
        for p in [tk.escuro, tk.claro, tk.preto].map(contrastar) {
            for fundo in [p.bg, p.surface, p.surface_raised, p.surface_overlay] {
                for texto in [p.text, p.text_muted, p.text_faint] {
                    assert!(razao(texto, fundo) >= 7.0, "{texto:?} sobre {fundo:?}");
                }
                assert!(razao(p.outline, fundo) >= 4.5);
            }
        }
        assert!(quer_contraste("sistema", true) && !quer_contraste("sistema", false));
        assert!(quer_contraste("sim", false) && !quer_contraste("nao", true));
    }
}
