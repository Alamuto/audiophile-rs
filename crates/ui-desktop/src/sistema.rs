// fora do Windows a bandeja e os ícones dela não existem; o resto do módulo fica
#![cfg_attr(not(windows), allow(dead_code))]
//! Integração com o sistema (R2.6): controles de mídia do Windows (SMTC: teclas de mídia, painel de
//! volume, tela de bloqueio), ícone na área de notificação e atalhos globais.
//!
//! Cada parte roda na sua linha de execução, com o próprio laço de mensagens, e conversa com a janela
//! só por canais: a interface nunca espera o sistema, e o sistema nunca segura a interface.
//! Fora do Windows, por enquanto, tudo aqui é vazio (MPRIS e o Now Playing do macOS entram quando
//! esses sistemas forem alvo de uso).

use std::path::PathBuf;

/// O que o sistema pede ao programa.
#[derive(Debug, Clone, PartialEq)]
pub enum ComandoSistema {
    TocarPausar,
    Tocar,
    Pausar,
    Parar,
    Proxima,
    Anterior,
    VolumeMais,
    VolumeMenos,
    Amei,
    /// Mostra a janela (traz para a frente).
    Mostrar,
    /// Clique no ícone: mostra se escondida, esconde se à vista.
    AlternarJanela,
    Sair,
    /// Barra de progresso do painel de mídia arrastada (segundos).
    Buscar(f64),
    /// Atalhos que outro programa já usa.
    AtalhosOcupados(Vec<String>),
    /// Clicaram numa notificação do Windows: o alvo que ela levava ("privada:nome", "sala:nome", ...).
    Aviso(String),
    /// Outra cópia do app recebeu um arquivo ("Abrir com"): toca aqui, com a pasta dele na fila.
    Abrir(std::path::PathBuf),
}

/// Texto seguro dentro do XML da notificação.
pub fn escapar_xml(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

/// O XML de uma notificação simples (título e texto), muda: o app já toca o próprio som.
pub fn xml_aviso(titulo: &str, corpo: &str, alvo: &str) -> String {
    trf!(
        "<toast launch=\"{a0}\"><visual><binding template=\"ToastGeneric\"><text>{a1}</text><text>{a2}</text></binding></visual><audio silent=\"true\"/></toast>",
        a0 = escapar_xml(alvo),
        a1 = escapar_xml(titulo),
        a2 = escapar_xml(corpo)
    )
}

/// A faixa e o estado, para o sistema mostrar.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InfoMidia {
    pub titulo: String,
    pub artista: String,
    pub album: String,
    pub artista_album: String,
    pub capa: Option<PathBuf>,
    pub duracao_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoMidia {
    Tocando,
    Pausado,
    Parado,
}

/// Opções que o sistema usa (vêm de `[sistema]` na configuração).
#[derive(Debug, Clone, PartialEq)]
pub struct OpcoesSistema {
    pub midia: bool,
    pub icone: bool,
    pub icone_invertido: bool,
    pub atalhos: Vec<(String, ComandoSistema)>,
}

impl OpcoesSistema {
    pub fn de(c: &engine::config::Sistema) -> Self {
        let a = &c.atalhos;
        let atalhos = if c.atalhos_globais {
            vec![
                (a.tocar_pausar.clone(), ComandoSistema::TocarPausar),
                (a.proxima.clone(), ComandoSistema::Proxima),
                (a.anterior.clone(), ComandoSistema::Anterior),
                (a.volume_mais.clone(), ComandoSistema::VolumeMais),
                (a.volume_menos.clone(), ComandoSistema::VolumeMenos),
                (a.amei.clone(), ComandoSistema::Amei),
                (a.mostrar.clone(), ComandoSistema::Mostrar),
            ]
            .into_iter()
            .filter(|(s, _)| !s.trim().is_empty())
            .collect()
        } else {
            Vec::new()
        };
        Self {
            midia: c.midia_do_sistema,
            icone: c.icone_na_bandeja,
            icone_invertido: c.inverter_icone,
            atalhos,
        }
    }
}

pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

/// `Ctrl+Alt+Espaço` → (modificadores, tecla virtual do Windows). Aceita nomes em português e em
/// inglês. Exige ao menos um modificador (um atalho global sem modificador roubaria a tecla de todos
/// os programas).
/// Identidade do app para o Windows (AUMID). O painel de mídia, as notificações e a barra de tarefas
/// mostram "Audiophile" e o disco roxo em vez do nome do executável.
pub const AUMID: &str = "Audiophile.Desktop";

/// Diz ao Windows quem é este processo. `icone_em`: onde gravar o ícone e registrar o nome em
/// `HKCU\Software\Classes\AppUserModelId` (nada no modo portátil, para não apontar o registro
/// para uma pasta que pode sumir).
#[cfg(windows)]
pub fn registrar_identidade(icone_em: Option<&std::path::Path>) {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW,
        RegSetValueExW,
    };
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::core::{HSTRING, PCWSTR};
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(AUMID));
    }
    let Some(pasta) = icone_em else { return };
    // o Monograma âmbar (o mesmo do .exe). Até a 1.0.8 era o disco violeta antigo em "audiophile.png",
    // gravado uma vez e nunca trocado: nome novo, para o Windows não ficar com o antigo do cache
    let _ = std::fs::remove_file(pasta.join("audiophile.png"));
    let icone = pasta.join("audiophile-monograma.png");
    if !icone.exists() {
        let img =
            simbolo_do_app().map(|i| image::imageops::resize(&i, 256, 256, image::imageops::FilterType::Lanczos3));
        if let Some(img) = img {
            let _ = std::fs::create_dir_all(pasta);
            if let Err(e) = img.save(&icone) {
                tracing::warn!("ícone do app: {e}");
            }
        }
    }
    let chave = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{AUMID}"));
    let mut h = HKEY::default();
    unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(chave.as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut h,
            None,
        )
        .is_err()
        {
            return;
        }
        let gravar = |nome: &str, valor: &str| {
            let n = HSTRING::from(nome);
            let v: Vec<u16> = valor.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
            let _ = RegSetValueExW(h, PCWSTR(n.as_ptr()), None, REG_SZ, Some(bytes));
        };
        gravar("DisplayName", "Audiophile");
        gravar("IconUri", &icone.to_string_lossy());
        gravar("IconBackgroundColor", "FF1E1B2E");
        let _ = RegCloseKey(h);
    }
}

#[cfg(not(windows))]
pub fn registrar_identidade(_: Option<&std::path::Path>) {}

// R8.6: o nome final do valor na chave Run é "Audiophile", o mesmo do app antigo; enquanto o antigo
// ainda estiver lá (antes da troca da migração), o novo usa o provisório "AudiophileDesktop".
#[cfg(windows)]
use engine::migracao::troca::{CHAVE_RUN, Registro, RegistroWindows, VALOR_RUN, VALOR_RUN_PROVISORIO, e_do_app_novo};
/// Cache do estado lido do registro (lido uma vez; muda só por `iniciar_com_windows`).
static INICIA: std::sync::OnceLock<std::sync::atomic::AtomicBool> = std::sync::OnceLock::new();
/// Modo portátil: a opção não aparece ligada nem grava (a pasta pode sumir).
pub static PORTATIL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A pasta do `--portatil` (repassada ao recomeçar para instalar ou atualizar nos testes).
pub static PASTA_PORTATIL: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// "Iniciar com o Windows" (R7.14, o `autostart` do app antigo): um valor na chave Run do usuário,
/// sem administrador; desmarcar apaga o valor.
pub fn inicia_com_windows() -> bool {
    INICIA
        .get_or_init(|| std::sync::atomic::AtomicBool::new(ler_run()))
        .load(std::sync::atomic::Ordering::Relaxed)
}

/// Liga ou desliga. O comando abre o app minimizado (`--minimizado`).
pub fn iniciar_com_windows(ligar: bool) -> Result<(), String> {
    if PORTATIL.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(tr!("não vale no modo portátil").to_owned());
    }
    gravar_run(ligar)?;
    INICIA
        .get_or_init(|| std::sync::atomic::AtomicBool::new(ligar))
        .store(ligar, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// O comando gravado: o próprio executável, minimizado.
pub fn comando_run(exe: &std::path::Path) -> String {
    format!("\"{}\" --minimizado", exe.display())
}

#[cfg(windows)]
fn ler_run() -> bool {
    let r = RegistroWindows;
    r.ler(CHAVE_RUN, VALOR_RUN).is_some_and(|c| e_do_app_novo(&c)) || r.ler(CHAVE_RUN, VALOR_RUN_PROVISORIO).is_some()
}

#[cfg(windows)]
fn gravar_run(ligar: bool) -> Result<(), String> {
    let mut r = RegistroWindows;
    let do_antigo = r.ler(CHAVE_RUN, VALOR_RUN).is_some_and(|c| !e_do_app_novo(&c));
    let e = |x: std::io::Error| format!("registro: {x}");
    if !ligar {
        r.apagar(CHAVE_RUN, VALOR_RUN_PROVISORIO).map_err(e)?;
        if !do_antigo {
            r.apagar(CHAVE_RUN, VALOR_RUN).map_err(e)?;
        }
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|x| x.to_string())?;
    if do_antigo {
        // o app antigo ainda inicia com o Windows: os dois convivem até a troca
        r.gravar(CHAVE_RUN, VALOR_RUN_PROVISORIO, &comando_run(&exe)).map_err(e)
    } else {
        r.gravar(CHAVE_RUN, VALOR_RUN, &comando_run(&exe)).map_err(e)?;
        r.apagar(CHAVE_RUN, VALOR_RUN_PROVISORIO).map_err(e)
    }
}

#[cfg(not(windows))]
fn ler_run() -> bool {
    false
}
#[cfg(not(windows))]
fn gravar_run(_: bool) -> Result<(), String> {
    Err("só no Windows".into())
}

/// Tira a moldura fina e os cantos arredondados que o Windows 11 põe nas janelas sem borda.
#[cfg(windows)]
pub fn moldura_mini(hwnd: isize, borda: crate::cor::Cor) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    if hwnd == 0 {
        return;
    }
    let h = HWND(hwnd as *mut _);
    // COLORREF é 0x00BBGGRR
    let [r, g, b] = [0, 1, 2].map(|i| (borda[i].clamp(0.0, 1.0) * 255.0).round() as u8);
    let cor: u32 = u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16);
    // SAFETY: atributos de aparência da janela do próprio programa; ponteiros para valores locais
    unsafe {
        let canto = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const canto).cast(),
            size_of_val(&canto) as u32,
        );
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, (&raw const cor).cast(), size_of_val(&cor) as u32);
    }
}

#[cfg(not(windows))]
pub fn moldura_mini(_: isize, _: crate::cor::Cor) {}

/// Mexe numa janela nossa a partir de outra linha de execução, em ordem. Na da interface, `ShowWindow` e
/// `SetWindowPos` chamam de volta o procedimento da janela antes de voltar; chamadas de dentro de um
/// comando do app, o GPUI ainda está emprestado e o evento se perdia ("RefCell already borrowed"). Daqui, a
/// mensagem espera a interface estar livre.
#[cfg(windows)]
fn na_janela(f: impl FnOnce() + Send + 'static) {
    type Tarefa = Box<dyn FnOnce() + Send>;
    static FILA: std::sync::OnceLock<std::sync::mpsc::Sender<Tarefa>> = std::sync::OnceLock::new();
    let fila = FILA.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Tarefa>();
        let _ = engine::trilha::em_fundo("janela", move || {
            while let Ok(f) = rx.recv() {
                f();
            }
        });
        tx
    });
    let _ = fila.send(Box::new(f));
}

/// Põe (ou tira) a janela por cima das outras, sem mexer no tamanho nem no foco.
#[cfg(windows)]
pub fn por_cima(hwnd: isize, sim: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    if hwnd == 0 {
        return;
    }
    let depois = if sim { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let depois = depois.0 as isize;
    na_janela(move || {
        // SAFETY: uma janela que já fechou só faz a chamada falhar
        unsafe {
            let _ = SetWindowPos(
                HWND(hwnd as *mut _),
                Some(HWND(depois as *mut _)),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    });
}

#[cfg(not(windows))]
pub fn por_cima(_: isize, _: bool) {}

/// O que se vê da janela (a área do cliente) na tela, em pixels físicos. A moldura do Windows vai além, com
/// bordas invisíveis dos lados e embaixo.
#[cfg(windows)]
pub fn ret_janela(hwnd: isize) -> Option<crate::telas::mini::Ret> {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    let h = HWND(hwnd as *mut _);
    let (mut r, mut p) = (RECT::default(), POINT::default());
    // SAFETY: só leitura; uma janela que já fechou faz a chamada falhar
    unsafe {
        GetClientRect(h, &raw mut r).ok()?;
        ClientToScreen(h, &raw mut p).ok().ok()?;
    }
    Some(crate::telas::mini::Ret::entre(p.x, p.y, p.x + r.right, p.y + r.bottom))
}

#[cfg(not(windows))]
pub fn ret_janela(_: isize) -> Option<crate::telas::mini::Ret> {
    None
}

/// A área útil (sem a barra de tarefas) do monitor onde a janela está, em pixels físicos; 0: o principal.
#[cfg(windows)]
pub fn area_util(hwnd: isize) -> Option<crate::telas::mini::Ret> {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
        MonitorFromWindow,
    };
    let mut i = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: só leitura, com a estrutura do tamanho declarado
    unsafe {
        let m = if hwnd == 0 {
            MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)
        } else {
            MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTONEAREST)
        };
        GetMonitorInfoW(m, &raw mut i).ok().ok()?;
    }
    let r = i.rcWork;
    Some(crate::telas::mini::Ret::entre(r.left, r.top, r.right, r.bottom))
}

#[cfg(not(windows))]
pub fn area_util(_: isize) -> Option<crate::telas::mini::Ret> {
    None
}

/// Põe o que se vê da janela exatamente em `r`. `atras_de`: logo abaixo dessa outra na pilha (0: não mexe na ordem).
/// Nunca rouba o foco.
#[cfg(windows)]
pub fn posicionar(hwnd: isize, atras_de: isize, r: crate::telas::mini::Ret, visivel: bool) {
    if hwnd != 0 {
        na_janela(move || posicionar_ja(hwnd, atras_de, r, visivel));
    }
}

/// O mesmo, nesta linha de execução: só de fora de uma atualização do GPUI (ver [`na_janela`]).
#[cfg(windows)]
fn posicionar_ja(hwnd: isize, atras_de: isize, r: crate::telas::mini::Ret, visivel: bool) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, IsWindowVisible, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
        SWP_SHOWWINDOW, SetWindowPos,
    };
    // SAFETY: uma janela que já fechou só faz a chamada falhar
    unsafe {
        let h = HWND(hwnd as *mut _);
        let estreia = visivel && !IsWindowVisible(h).as_bool();
        let mut f = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        f |= if visivel { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        if atras_de == 0 {
            f |= SWP_NOZORDER;
        }
        let depois = (atras_de != 0).then_some(HWND(atras_de as *mut _));
        // ao aparecer, o GPUI repõe o lugar em que a janela nasceu: a segunda chamada tem a última palavra
        for _ in 0..=usize::from(estreia) {
            // as bordas invisíveis somam por fora
            let mut j = RECT::default();
            let Some(c) = ret_janela(hwnd).filter(|_| GetWindowRect(h, &raw mut j).is_ok()) else {
                return;
            };
            let (x, y) = (r.x - (c.x - j.left), r.y - (c.y - j.top));
            let (l, a) = (r.l + (j.right - j.left - c.l), r.a + (j.bottom - j.top - c.a));
            let _ = SetWindowPos(h, depois, x, y, l, a, f);
        }
    }
}

#[cfg(not(windows))]
pub fn posicionar(_: isize, _: isize, _: crate::telas::mini::Ret, _: bool) {}

/// A gaveta do miniplayer presa ao mini: quem a põe no lugar é a mensagem do Windows que move o mini, na
/// mesma chamada, e não outra linha de execução nem um quadro seguinte (ela ficava um passo atrás no arrasto).
#[cfg(windows)]
mod preso {
    use std::cell::Cell;

    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, GetWindowRect, PostMessageW, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, WINDOWPOS, WM_APP, WM_NCDESTROY, WM_WINDOWPOSCHANGED,
        WM_WINDOWPOSCHANGING,
    };

    use crate::telas::mini::{Presa, Ret};

    const ID: usize = 0xA0D2;
    /// "refaça o lugar da gaveta": postada, para rodar fora da atualização do GPUI que a pediu
    const MSG_REFAZER: u32 = WM_APP + 0x51;

    thread_local! {
        /// (mini, gaveta, onde ela fica). Só a linha da interface usa.
        static PRESA: Cell<Option<(isize, isize, Presa)>> = const { Cell::new(None) };
        /// dentro de [`mover_juntas`]
        static JUNTAS: Cell<bool> = const { Cell::new(false) };
    }

    pub fn prender(mini: isize) {
        // SAFETY: subclasse na linha de execução dona da janela (a da interface)
        unsafe {
            let _ = SetWindowSubclass(HWND(mini as *mut _), Some(subclasse), ID, 0);
        }
    }

    pub fn por(mini: isize, gaveta: isize, presa: Presa) {
        PRESA.set(Some((mini, gaveta, presa)));
        // SAFETY: uma janela que já fechou só faz a chamada falhar
        unsafe {
            let _ = PostMessageW(Some(HWND(mini as *mut _)), MSG_REFAZER, WPARAM(0), LPARAM(0));
        }
    }

    fn refazer(mini: isize, so_se_visivel: bool) {
        let Some((_, gaveta, p)) = PRESA.get().filter(|p| p.0 == mini) else {
            return;
        };
        if so_se_visivel && p.quanto <= 0.0 {
            return;
        }
        if let (Some(m), Some(area)) = (super::ret_janela(mini), super::area_util(mini)) {
            super::posicionar_ja(gaveta, mini, p.lugar(m, area), p.quanto > 0.0);
        }
    }

    /// O mini vai andar, com a gaveta à vista: as duas janelas mudam de lugar numa chamada só, para o
    /// Windows nunca compor um quadro com uma no lugar novo e a outra no velho. Devolve se moveu.
    fn mover_juntas(hwnd: HWND, w: &WINDOWPOS) -> bool {
        let h = hwnd.0 as isize;
        let Some((_, gaveta, p)) = PRESA.get().filter(|p| p.2.quanto > 0.0) else {
            return false;
        };
        if w.flags & (SWP_NOMOVE | SWP_NOSIZE) != SWP_NOSIZE {
            return false;
        }
        let gav = HWND(gaveta as *mut _);
        let (mut jm, mut jg) = (RECT::default(), RECT::default());
        let (Some(m), Some(area), Some(g)) = (super::ret_janela(h), super::area_util(h), super::ret_janela(gaveta))
        else {
            return false;
        };
        // SAFETY: janelas do próprio programa; as que já fecharam só fazem a chamada falhar
        unsafe {
            if GetWindowRect(hwnd, &raw mut jm).is_err()
                || GetWindowRect(gav, &raw mut jg).is_err()
                || (jm.left, jm.top) == (w.x, w.y)
            {
                return false;
            }
            let novo = Ret {
                x: m.x + w.x - jm.left,
                y: m.y + w.y - jm.top,
                ..m
            };
            let r = p.lugar(novo, area);
            let f = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            JUNTAS.set(true);
            let feito = BeginDeferWindowPos(2)
                .and_then(|d| DeferWindowPos(d, hwnd, None, w.x, w.y, 0, 0, f))
                .and_then(|d| DeferWindowPos(d, gav, None, r.x - g.x + jg.left, r.y - g.y + jg.top, 0, 0, f))
                .and_then(|d| EndDeferWindowPos(d));
            JUNTAS.set(false);
            feito.is_ok()
        }
    }

    unsafe extern "system" fn subclasse(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        _id: usize,
        _dados: usize,
    ) -> LRESULT {
        let h = hwnd.0 as isize;
        let e_mini = PRESA.get().is_some_and(|p| p.0 == h);
        match msg {
            MSG_REFAZER => {
                refazer(h, false);
                return LRESULT(0);
            }
            WM_WINDOWPOSCHANGING if e_mini && !JUNTAS.get() => {
                // SAFETY: nesta mensagem o parâmetro aponta para um WINDOWPOS, que pode ser mudado
                let w = unsafe { &mut *(lp.0 as *mut WINDOWPOS) };
                if mover_juntas(hwnd, w) {
                    w.flags |= SWP_NOMOVE;
                }
            }
            WM_WINDOWPOSCHANGED if e_mini && !JUNTAS.get() => {
                // SAFETY: nesta mensagem o parâmetro aponta para um WINDOWPOS
                let f = unsafe { &*(lp.0 as *const WINDOWPOS) }.flags;
                let nada = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
                if f & nada != nada {
                    refazer(h, true);
                }
            }
            // SAFETY: a janela está acabando; a subclasse sai junto
            WM_NCDESTROY => unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(subclasse), ID);
                if PRESA.get().is_some_and(|p| p.0 == h) {
                    PRESA.set(None);
                }
            },
            _ => {}
        }
        // SAFETY: o resto segue o caminho normal da janela
        unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
    }
}
#[cfg(windows)]
pub use preso::{por as por_gaveta, prender as prender_gaveta};

#[cfg(not(windows))]
pub fn prender_gaveta(_: isize) {}
#[cfg(not(windows))]
pub fn por_gaveta(_: isize, _: isize, _: crate::telas::mini::Presa) {}

/// A janela recebe cliques sem ser ativada (nem subir na pilha).
#[cfg(windows)]
pub fn sem_ativar(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_NOACTIVATE,
    };
    // SAFETY: estilo de uma janela do próprio programa
    unsafe {
        let h = HWND(hwnd as *mut _);
        let e = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, e | WS_EX_NOACTIVATE.0 as isize);
    }
}

#[cfg(not(windows))]
pub fn sem_ativar(_: isize) {}

/// O mouse está sobre uma destas janelas (a que aparece ali, não uma coberta por outra)? `None`: o sistema
/// não diz.
#[cfg(windows)]
pub fn mouse_em(janelas: &[isize]) -> Option<bool> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetCursorPos, WindowFromPoint};
    let mut p = POINT::default();
    // SAFETY: só leitura
    let h = unsafe {
        GetCursorPos(&raw mut p).ok()?;
        GetAncestor(WindowFromPoint(p), GA_ROOT)
    };
    Some(janelas.contains(&(h.0 as isize)))
}

#[cfg(not(windows))]
pub fn mouse_em(_: &[isize]) -> Option<bool> {
    None
}

/// Mostra ou esconde o teclado do Windows na tela. Com um teclado de verdade ligado o próprio Windows não o mostra.
/// Na linha da interface, mas de fora de uma atualização do GPUI: a chamada pode entregar mensagens à janela.
#[cfg(windows)]
pub fn teclado_na_tela(hwnd: isize, mostrar: bool) {
    use windows::UI::ViewManagement::InputPane;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::IInputPaneInterop;
    if hwnd == 0 {
        return;
    }
    let pedir = || -> windows::core::Result<bool> {
        let fabrica = windows::core::factory::<InputPane, IInputPaneInterop>()?;
        // SAFETY: uma janela que já fechou só faz a chamada falhar
        let painel: InputPane = unsafe { fabrica.GetForWindow(HWND(hwnd as *mut _))? };
        if mostrar { painel.TryShow() } else { painel.TryHide() }
    };
    if let Err(e) = pedir() {
        tracing::debug!(erro = %e, "o teclado na tela não atendeu");
    }
}

#[cfg(not(windows))]
pub fn teclado_na_tela(_: isize, _: bool) {}

/// Quanto do pé da janela o teclado na tela cobre (px físicos).
#[cfg(windows)]
pub fn teclado_cobre(hwnd: isize) -> f32 {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{FrameworkInputPane, IFrameworkInputPane};
    let Some(j) = ret_janela(hwnd) else { return 0.0 };
    // SAFETY: só leitura; sem COM na linha a criação falha e a resposta é "nada coberto"
    let t = unsafe {
        CoCreateInstance::<_, IFrameworkInputPane>(&FrameworkInputPane, None, CLSCTX_INPROC_SERVER)
            .and_then(|p| p.Location())
    };
    match t {
        Ok(t) => coberto_por(j, crate::telas::mini::Ret::entre(t.left, t.top, t.right, t.bottom)),
        Err(_) => 0.0,
    }
}

#[cfg(not(windows))]
pub fn teclado_cobre(_: isize) -> f32 {
    0.0
}

/// A altura do pé de `janela` que fica embaixo de `teclado`. Um teclado solto no meio da tela (que não chega ao pé
/// dela) não encolhe nada: a pessoa o arrasta.
fn coberto_por(janela: crate::telas::mini::Ret, teclado: crate::telas::mini::Ret) -> f32 {
    let lado_a_lado = teclado.dir() <= janela.x || teclado.x >= janela.dir();
    if teclado.a <= 0 || lado_a_lado || teclado.base() < janela.base() - 8 {
        return 0.0;
    }
    (janela.base() - teclado.y).clamp(0, janela.a) as f32
}

/// Algum botão do mouse está apertado (a janela ou um controle sendo arrastado)?
#[cfg(windows)]
pub fn mouse_apertado() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    // SAFETY: só leitura
    unsafe { GetAsyncKeyState(VK_LBUTTON.0.into()) < 0 || GetAsyncKeyState(VK_RBUTTON.0.into()) < 0 }
}

#[cfg(not(windows))]
pub fn mouse_apertado() -> bool {
    false
}

/// A capa recortada num quadrado de cantos arredondados, em PNG (o formato que o Windows aceita
/// direto como ícone desde o Vista): uma capa inteira, ou quatro num mosaico 2×2 (a de uma playlist).
/// O selo no canto inferior direito da capa do ícone (`sistema.selo_no_icone`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selo {
    /// Só a capa.
    Nenhum,
    /// Uma bolinha âmbar (a cor do app).
    Ambar,
    /// O símbolo do app.
    App,
}

impl Selo {
    pub fn de(s: &str) -> Self {
        match s {
            "nenhum" => Self::Nenhum,
            "ambar" => Self::Ambar,
            _ => Self::App,
        }
    }
}

/// Âmbar do ícone do app.
const AMBAR: [u8; 3] = [242, 165, 58];
/// O contorno que separa o selo da capa.
const CONTORNO: [u8; 3] = [20, 20, 22];

/// Cobertura (0–1) de um retângulo arredondado no pixel de centro (fx, fy), com borda suavizada.
fn cobre_ret(fx: f32, fy: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = fx.clamp(x0 + r, x1 - r);
    let cy = fy.clamp(y0 + r, y1 - r);
    let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
    if fx < x0 - 1.0 || fx > x1 + 1.0 || fy < y0 - 1.0 || fy > y1 + 1.0 {
        return 0.0;
    }
    let dentro_x = ((fx - x0 + 0.5).min(x1 - fx + 0.5)).clamp(0.0, 1.0);
    let dentro_y = ((fy - y0 + 0.5).min(y1 - fy + 0.5)).clamp(0.0, 1.0);
    (r - d + 0.5).clamp(0.0, 1.0) * dentro_x * dentro_y
}

/// Mistura `cor` por cima do pixel com a cobertura `a` (o pixel fica opaco onde o selo cobre).
fn pintar(p: &mut image::Rgba<u8>, cor: [u8; 3], a: f32) {
    if a <= 0.0 {
        return;
    }
    let base = p.0[3] as f32 / 255.0;
    let sai = a + base * (1.0 - a);
    for c in 0..3 {
        let v = (cor[c] as f32 * a + p.0[c] as f32 * base * (1.0 - a)) / sai.max(1e-6);
        p.0[c] = v.round().clamp(0.0, 255.0) as u8;
    }
    p.0[3] = (sai * 255.0).round() as u8;
}

/// O PNG de 256 px do ícone do app (o `.ico` embutido traz PNGs).
fn simbolo_do_app() -> Option<image::RgbaImage> {
    const ICO: &[u8] = include_bytes!("../recursos/audiophile.ico");
    let n = u16::from_le_bytes([*ICO.get(4)?, *ICO.get(5)?]) as usize;
    let (mut melhor, mut lado_m) = (None, 0u32);
    for i in 0..n {
        let e = ICO.get(6 + 16 * i..22 + 16 * i)?;
        let lado = if e[0] == 0 { 256 } else { e[0] as u32 };
        let tam = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let ini = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        if lado > lado_m {
            (melhor, lado_m) = (ICO.get(ini..ini + tam), lado);
        }
    }
    Some(
        image::load_from_memory_with_format(melhor?, image::ImageFormat::Png)
            .ok()?
            .to_rgba8(),
    )
}

/// Põe o selo no canto inferior direito.
fn aplicar_selo(q: &mut image::RgbaImage, selo: Selo) {
    let n = q.width() as f32;
    match selo {
        Selo::Nenhum => {}
        Selo::Ambar => {
            // bolinha de 30% do lado, com um anel escuro em volta
            let r = n * 0.15;
            let anel = (n * 0.045).max(1.5);
            let (cx, cy) = (n - r - anel - n * 0.02, n - r - anel - n * 0.02);
            for (x, y, p) in q.enumerate_pixels_mut() {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                pintar(p, CONTORNO, (r + anel - d + 0.5).clamp(0.0, 1.0));
                pintar(p, AMBAR, (r - d + 0.5).clamp(0.0, 1.0));
            }
        }
        Selo::App => {
            let Some(s) = simbolo_do_app() else { return };
            // o símbolo com 46% do lado, encostado no canto, com um contorno escuro
            let l = (n * 0.46).round().max(8.0);
            let anel = (n * 0.04).max(1.5);
            let x0 = n - l;
            let s = image::imageops::resize(&s, l as u32, l as u32, image::imageops::FilterType::Lanczos3);
            let raio = l * 0.22;
            for (x, y, p) in q.enumerate_pixels_mut() {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                pintar(p, CONTORNO, cobre_ret(fx, fy, x0 - anel, x0 - anel, n, n, raio + anel));
            }
            image::imageops::overlay(q, &s, x0 as i64, x0 as i64);
        }
    }
}

fn icone_png(capas: &[std::path::PathBuf], lado: u32, selo: Selo) -> Option<Vec<u8>> {
    use image::imageops::{FilterType, resize};
    let quadrada = |p: &std::path::Path, l: u32| -> Option<image::RgbaImage> {
        let i = image::open(p).ok()?.to_rgba8();
        // o miolo quadrado (capas de DVD e fotos não são quadradas)
        let m = i.width().min(i.height());
        let q = image::imageops::crop_imm(&i, (i.width() - m) / 2, (i.height() - m) / 2, m, m).to_image();
        Some(resize(&q, l, l, FilterType::Lanczos3))
    };
    let mut q = if capas.len() >= 4 {
        let meio = lado / 2;
        let mut m = image::RgbaImage::new(lado, lado);
        for (n, p) in capas.iter().take(4).enumerate() {
            let parte = quadrada(p, meio)?;
            let (x, y) = ((n as u32 % 2) * meio, (n as u32 / 2) * meio);
            image::imageops::overlay(&mut m, &parte, i64::from(x), i64::from(y));
        }
        m
    } else {
        quadrada(capas.first()?, lado)?
    };
    // cantos com 18% de raio e borda suavizada (o mesmo jeito das capas na interface)
    let r = lado as f32 * 0.18;
    let n = lado as f32;
    for (x, y, p) in q.enumerate_pixels_mut() {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let cx = fx.clamp(r, n - r);
        let cy = fy.clamp(r, n - r);
        let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
        let a = (r - d + 0.5).clamp(0.0, 1.0);
        p.0[3] = (p.0[3] as f32 * a) as u8;
    }
    aplicar_selo(&mut q, selo);
    let mut out = Vec::new();
    q.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Desenhos dos botões da miniatura da barra de tarefas.
#[derive(Debug, Clone, Copy)]
pub enum Glifo {
    Anterior,
    Tocar,
    Pausar,
    Proxima,
}

/// O glifo branco num quadrado transparente, em PNG. Cada forma é uma lista de polígonos em
/// coordenadas de 0 a 1; a borda é suavizada com 4×4 amostras por pixel.
pub fn glifo_png(g: Glifo, lado: u32) -> Vec<u8> {
    type Poli = Vec<(f32, f32)>;
    let tri_d = |x0: f32, x1: f32| -> Poli { vec![(x0, 0.22), (x1, 0.5), (x0, 0.78)] };
    let tri_e = |x0: f32, x1: f32| -> Poli { vec![(x1, 0.22), (x0, 0.5), (x1, 0.78)] };
    let ret = |x0: f32, x1: f32| -> Poli { vec![(x0, 0.22), (x1, 0.22), (x1, 0.78), (x0, 0.78)] };
    let formas: Vec<Poli> = match g {
        Glifo::Tocar => vec![vec![(0.3, 0.18), (0.8, 0.5), (0.3, 0.82)]],
        Glifo::Pausar => vec![ret(0.27, 0.42), ret(0.58, 0.73)],
        Glifo::Proxima => vec![tri_d(0.2, 0.66), ret(0.68, 0.8)],
        Glifo::Anterior => vec![ret(0.2, 0.32), tri_e(0.34, 0.8)],
    };
    let dentro = |p: &Poli, x: f32, y: f32| -> bool {
        let mut d = false;
        let mut j = p.len() - 1;
        for i in 0..p.len() {
            let (xi, yi) = p[i];
            let (xj, yj) = p[j];
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                d = !d;
            }
            j = i;
        }
        d
    };
    let mut img = image::RgbaImage::new(lado, lado);
    let n = lado as f32;
    for (x, y, p) in img.enumerate_pixels_mut() {
        let mut cob = 0u32;
        for sy in 0..4 {
            for sx in 0..4 {
                let fx = (x as f32 + (sx as f32 + 0.5) / 4.0) / n;
                let fy = (y as f32 + (sy as f32 + 0.5) / 4.0) / n;
                if formas.iter().any(|f| dentro(f, fx, fy)) {
                    cob += 1;
                }
            }
        }
        *p = image::Rgba([255, 255, 255, (cob * 255 / 16) as u8]);
    }
    let mut out = Vec::new();
    let _ = img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

#[cfg(windows)]
static ICONES_NOSSOS: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());

/// Põe a capa como ícone da janela (barra de tarefas e Alt+Tab); `None` devolve o ícone do app.
/// O equivalente no Windows ao `showAlbumArtOnDockIcon` do Dopamine.
#[cfg(windows)]
pub fn icone_da_janela(hwnd: isize, capas: &[std::path::PathBuf], selo: Selo) {
    use core_model::trava::Trava as _;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, DestroyIcon, HICON, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR, SendMessageW, WM_SETICON,
    };
    if hwnd == 0 {
        return;
    }
    let h = HWND(hwnd as *mut _);
    let criar = |lado: u32| -> Option<HICON> {
        let png = icone_png(capas, lado, selo)?;
        unsafe { CreateIconFromResourceEx(&png, true, 0x0003_0000, lado as i32, lado as i32, LR_DEFAULTCOLOR).ok() }
    };
    let (grande, pequeno) = (criar(64), criar(32));
    let mut nossos = ICONES_NOSSOS.trava();
    let antigos = std::mem::take(&mut *nossos);
    unsafe {
        for (tipo, ic) in [(ICON_BIG, grande), (ICON_SMALL, pequeno)] {
            // sem capa: ícone nulo, e o Windows volta ao da classe (o do app)
            let v = ic.map_or(0, |i| i.0 as isize);
            SendMessageW(h, WM_SETICON, Some(WPARAM(tipo as usize)), Some(LPARAM(v)));
            if v != 0 {
                nossos.push(v);
            }
        }
        for a in antigos {
            let _ = DestroyIcon(HICON(a as *mut _));
        }
    }
}

#[cfg(not(windows))]
pub fn icone_da_janela(_: isize, _: &[std::path::PathBuf], _: Selo) {}

pub fn interpretar_atalho(s: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut tecla = None;
    for parte in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let p = parte.to_lowercase();
        match p.as_str() {
            "ctrl" | "control" | "controle" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "super" | "windows" => mods |= MOD_WIN,
            _ => {
                if tecla.is_some() {
                    return None;
                }
                tecla = Some(tecla_virtual(&p)?);
            }
        }
    }
    (mods != 0).then_some(())?;
    Some((mods, tecla?))
}

fn tecla_virtual(p: &str) -> Option<u32> {
    let v = match p {
        "espaço" | "espaco" | "space" => 0x20,
        "direita" | "right" | "→" => 0x27,
        "esquerda" | "left" | "←" => 0x25,
        "cima" | "up" | "↑" => 0x26,
        "baixo" | "down" | "↓" => 0x28,
        "enter" => 0x0D,
        "home" | "início" | "inicio" => 0x24,
        "end" | "fim" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "insert" => 0x2D,
        "delete" | "del" => 0x2E,
        "," | "vírgula" => 0xBC,
        "." | "ponto" => 0xBE,
        "-" => 0xBD,
        "=" => 0xBB,
        _ => {
            let c: Vec<char> = p.chars().collect();
            if c.len() == 1 && (c[0].is_ascii_alphabetic() || c[0].is_ascii_digit()) {
                c[0].to_ascii_uppercase() as u32
            } else if let Some(n) = p.strip_prefix('f').and_then(|n| n.parse::<u32>().ok())
                && (1..=24).contains(&n)
            {
                0x6F + n
            } else {
                return None;
            }
        }
    };
    Some(v)
}

/// Desenha o ícone da bandeja (um disco com sulcos), em RGBA, com borda suavizada. `claro`: branco,
/// para a barra de tarefas escura (o padrão do Windows 11); senão, quase preto.
pub fn desenhar_icone(lado: u32, claro: bool) -> Vec<u8> {
    desenhar_icone_cor(lado, if claro { [255, 255, 255] } else { [24, 24, 28] })
}

/// O mesmo disco numa cor qualquer (o ícone do app no painel de mídia do Windows).
pub fn desenhar_icone_cor(lado: u32, [r, g, b]: [u8; 3]) -> Vec<u8> {
    let c = lado as f32 / 2.0;
    let raio = c - 0.5;
    let mut px = vec![0u8; (lado * lado * 4) as usize];
    for y in 0..lado {
        for x in 0..lado {
            // 4×4 amostras por pixel
            let mut cobre = 0.0f32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let dx = x as f32 + (sx as f32 + 0.5) / 4.0 - c;
                    let dy = y as f32 + (sy as f32 + 0.5) / 4.0 - c;
                    let d = (dx * dx + dy * dy).sqrt() / raio;
                    // disco com furo no meio
                    let dentro = (0.13..=1.0).contains(&d)
                        // rótulo vazado
                        && !(0.22..=0.36).contains(&d)
                        // um sulco
                        && !(0.62..=0.69).contains(&d);
                    if dentro {
                        cobre += 1.0 / 16.0;
                    }
                }
            }
            let i = ((y * lado + x) * 4) as usize;
            px[i] = r;
            px[i + 1] = g;
            px[i + 2] = b;
            px[i + 3] = (cobre * 255.0).round() as u8;
        }
    }
    px
}

#[cfg(windows)]
pub use win::Sistema;

#[cfg(not(windows))]
pub struct Sistema;

#[cfg(not(windows))]
impl Sistema {
    pub fn iniciar(_: &OpcoesSistema, _: async_channel::Sender<ComandoSistema>) -> Self {
        Sistema
    }
    pub fn faixa(&self, _: &InfoMidia) {}
    pub fn estado(&self, _: EstadoMidia, _: f64) {}
    pub fn reconfigurar(&mut self, _: &OpcoesSistema) {}
    pub fn notificar(&self, _: &str, _: &str, _: &str) {}
    pub fn tocando(&self, _: bool, _: String) {}
}

#[cfg(not(windows))]
pub fn em_frente(_: isize) -> bool {
    true
}

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::sync::mpsc;

    use windows::Foundation::{TimeSpan, TypedEventHandler};
    use windows::Media::Playback::MediaPlayer;
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls,
        SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    };
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::RandomAccessStreamReference;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HGDIOBJ,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
    };
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
        DispatchMessageW, EndMenu, GetCursorPos, GetMessageW, HICON, ICONINFO, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
        PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, TPM_BOTTOMALIGN,
        TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WM_APP,
        WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    use super::{ComandoSistema, EstadoMidia, InfoMidia, OpcoesSistema, desenhar_icone, interpretar_atalho};

    // ------------------------------------------------------------------ mídia (SMTC)

    enum PedidoMidia {
        Faixa(InfoMidia),
        Estado(EstadoMidia, f64),
        Ligar(bool),
    }

    fn ts(seg: f64) -> TimeSpan {
        TimeSpan {
            Duration: (seg.max(0.0) * 10_000_000.0) as i64,
        }
    }

    fn rodar_midia(rx: mpsc::Receiver<PedidoMidia>, tx: async_channel::Sender<ComandoSistema>) {
        let r = (|| -> windows::core::Result<()> {
            // MediaPlayer só para pegar o SMTC: o áudio é nosso, então os comandos automáticos saem
            let player = MediaPlayer::new()?;
            player.CommandManager()?.SetIsEnabled(false)?;
            let smtc: SystemMediaTransportControls = player.SystemMediaTransportControls()?;
            smtc.SetIsPlayEnabled(true)?;
            smtc.SetIsPauseEnabled(true)?;
            smtc.SetIsNextEnabled(true)?;
            smtc.SetIsPreviousEnabled(true)?;
            smtc.SetIsStopEnabled(true)?;
            smtc.SetIsEnabled(false)?;
            let t = tx.clone();
            smtc.ButtonPressed(&TypedEventHandler::<
                SystemMediaTransportControls,
                SystemMediaTransportControlsButtonPressedEventArgs,
            >::new(move |_, args| {
                if let Ok(a) = args.ok() {
                    let c = match a.Button()? {
                        SystemMediaTransportControlsButton::Play => Some(ComandoSistema::Tocar),
                        SystemMediaTransportControlsButton::Pause => Some(ComandoSistema::Pausar),
                        SystemMediaTransportControlsButton::Stop => Some(ComandoSistema::Parar),
                        SystemMediaTransportControlsButton::Next => Some(ComandoSistema::Proxima),
                        SystemMediaTransportControlsButton::Previous => Some(ComandoSistema::Anterior),
                        _ => None,
                    };
                    if let Some(c) = c {
                        crate::registro_ui::sistema_diz("teclas_de_midia");
                        let _ = t.send_blocking(c);
                    }
                }
                Ok(())
            }))?;
            let t = tx.clone();
            smtc.PlaybackPositionChangeRequested(&TypedEventHandler::<
                SystemMediaTransportControls,
                PlaybackPositionChangeRequestedEventArgs,
            >::new(move |_, args| {
                if let Ok(a) = args.ok() {
                    let p = a.RequestedPlaybackPosition()?;
                    crate::registro_ui::sistema_diz("teclas_de_midia");
                    let _ = t.send_blocking(ComandoSistema::Buscar(p.Duration as f64 / 10_000_000.0));
                }
                Ok(())
            }))?;
            let mut duracao = 0.0;
            let mut ligado = false;
            let mut tem_faixa = false;
            while let Ok(p) = rx.recv() {
                match p {
                    PedidoMidia::Ligar(l) => {
                        ligado = l;
                        smtc.SetIsEnabled(l && tem_faixa)?;
                    }
                    PedidoMidia::Faixa(f) => {
                        duracao = f.duracao_s;
                        tem_faixa = true;
                        let up = smtc.DisplayUpdater()?;
                        up.SetType(MediaPlaybackType::Music)?;
                        let m = up.MusicProperties()?;
                        m.SetTitle(&HSTRING::from(f.titulo.as_str()))?;
                        m.SetArtist(&HSTRING::from(f.artista.as_str()))?;
                        m.SetAlbumTitle(&HSTRING::from(f.album.as_str()))?;
                        m.SetAlbumArtist(&HSTRING::from(f.artista_album.as_str()))?;
                        let capa = f.capa.as_ref().and_then(|c| {
                            let arq = StorageFile::GetFileFromPathAsync(&HSTRING::from(c.as_os_str()))
                                .ok()?
                                .join()
                                .ok()?;
                            RandomAccessStreamReference::CreateFromFile(&arq).ok()
                        });
                        match capa {
                            Some(c) => up.SetThumbnail(&c)?,
                            None => up.SetThumbnail(None)?,
                        }
                        up.Update()?;
                        smtc.SetIsEnabled(ligado)?;
                    }
                    PedidoMidia::Estado(e, pos) => {
                        smtc.SetPlaybackStatus(match e {
                            EstadoMidia::Tocando => MediaPlaybackStatus::Playing,
                            EstadoMidia::Pausado => MediaPlaybackStatus::Paused,
                            EstadoMidia::Parado => MediaPlaybackStatus::Stopped,
                        })?;
                        if duracao > 0.0 {
                            let tl = SystemMediaTransportControlsTimelineProperties::new()?;
                            tl.SetStartTime(ts(0.0))?;
                            tl.SetEndTime(ts(duracao))?;
                            tl.SetMinSeekTime(ts(0.0))?;
                            tl.SetMaxSeekTime(ts(duracao))?;
                            tl.SetPosition(ts(pos.min(duracao)))?;
                            smtc.UpdateTimelineProperties(&tl)?;
                        }
                    }
                }
            }
            smtc.SetIsEnabled(false)?;
            Ok(())
        })();
        if let Err(e) = r {
            tracing::warn!(erro = %e, "controles de mídia do Windows indisponíveis");
        }
    }

    // ------------------------------------------------------------------ bandeja e atalhos

    enum PedidoBandeja {
        Faixa { dica: String, tocando: bool },
        Opcoes(OpcoesSistema),
    }

    const WM_PEDIDO: u32 = WM_APP + 1;
    const WM_ICONE: u32 = WM_APP + 2;
    const WM_SAIR: u32 = WM_APP + 3;
    const ID_ICONE: u32 = 1;

    const CMD_TOCAR: usize = 10;
    const CMD_PROXIMA: usize = 11;
    const CMD_ANTERIOR: usize = 12;
    const CMD_MOSTRAR: usize = 13;
    const CMD_SAIR: usize = 14;

    struct Bandeja {
        tx: async_channel::Sender<ComandoSistema>,
        rx: mpsc::Receiver<PedidoBandeja>,
        hwnd: HWND,
        icone: Option<HICON>,
        mostrando: bool,
        invertido: bool,
        dica: String,
        tocando: bool,
        atalhos: Vec<(i32, ComandoSistema)>,
        msg_barra_criada: u32,
        /// o menu está na tela: o `TrackPopupMenu` roda o laço de mensagens dele até fechar
        menu_aberto: bool,
        /// pediram para sair com o menu aberto: sai quando ele fechar
        saindo: bool,
    }

    thread_local! {
        static BANDEJA: RefCell<Option<Bandeja>> = const { RefCell::new(None) };
    }

    /// Lê ou muda o estado da bandeja. Nada de chamar o Windows em `f`: o menu, a troca de foco e o
    /// `Shell_NotifyIconW` chamam [`proc_janela`] de novo, nesta mesma linha, e o estado tem de estar solto.
    fn com<R>(f: impl FnOnce(&mut Bandeja) -> R) -> Option<R> {
        BANDEJA.with(|c| c.borrow_mut().as_mut().map(f))
    }

    fn mandar(c: ComandoSistema) {
        if let Some(tx) = com(|b| b.tx.clone()) {
            let _ = tx.send_blocking(c);
        }
    }

    /// Um pânico não pode sair de uma função chamada pelo Windows: ele encerraria o app na hora.
    fn sem_cair<R>(onde: &str, f: impl FnOnce() -> R) -> Option<R> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
            .inspect_err(|_| tracing::error!("falha contida em {onde}"))
            .ok()
    }

    fn largo(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// O ícone da bandeja: o do próprio app (recurso 1 do executável, o monograma), no tamanho pequeno do
    /// sistema (16 px a 100%, 32 a 200%). Só sem o recurso (build sem ícone) volta ao disco desenhado.
    fn criar_icone(claro: bool) -> Option<HICON> {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXSMICON, SM_CYSMICON,
        };
        // SAFETY: o ícone vem dos recursos deste executável; MAKEINTRESOURCE(1) é um ponteiro-inteiro
        let do_app = unsafe {
            let inst = GetModuleHandleW(None).ok()?;
            LoadImageW(
                Some(inst.into()),
                PCWSTR(std::ptr::without_provenance::<u16>(1)),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
            )
            .ok()
            .map(|h| HICON(h.0))
        };
        do_app.or_else(|| criar_disco(claro))
    }

    fn criar_disco(claro: bool) -> Option<HICON> {
        let lado = 32u32;
        let rgba = desenhar_icone(lado, claro);
        // SAFETY: bitmaps e ícone criados e soltos aqui; o buffer do DIB tem lado×lado×4 bytes
        unsafe {
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: lado as i32,
                    biHeight: -(lado as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let cor = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let destino = std::slice::from_raw_parts_mut(bits as *mut u8, (lado * lado * 4) as usize);
            for (d, s) in destino.as_chunks_mut::<4>().0.iter_mut().zip(rgba.as_chunks::<4>().0) {
                // BGRA
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
            let mascara = CreateBitmap(lado as i32, lado as i32, 1, 1, None);
            let info = ICONINFO {
                fIcon: true.into(),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mascara,
                hbmColor: cor,
            };
            let ic = CreateIconIndirect(&info).ok();
            let _ = DeleteObject(HGDIOBJ(cor.0));
            let _ = DeleteObject(HGDIOBJ(mascara.0));
            ic
        }
    }

    fn dados_icone(b: &Bandeja) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: b.hwnd,
            uID: ID_ICONE,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_ICONE,
            hIcon: b.icone.unwrap_or_default(),
            ..Default::default()
        };
        let dica: Vec<u16> = if b.dica.is_empty() {
            tr!("Audiophile").to_owned()
        } else {
            b.dica.clone()
        }
        .encode_utf16()
        .take(127)
        .collect();
        d.szTip[..dica.len()].copy_from_slice(&dica);
        d
    }

    fn mostrar_icone(sim: bool) {
        let Some((mostrando, falta)) = com(|b| (b.mostrando, b.icone.is_none().then_some(!b.invertido))) else {
            return;
        };
        let acao = match (sim, mostrando) {
            (true, false) => NIM_ADD,
            (true, true) => NIM_MODIFY,
            (false, true) => NIM_DELETE,
            (false, false) => return,
        };
        if let Some(claro) = falta.filter(|_| acao == NIM_ADD) {
            let i = criar_icone(claro);
            com(|b| b.icone = i);
        }
        let Some(d) = com(|b| dados_icone(b)) else { return };
        // SAFETY: Shell_NotifyIconW com uma estrutura inteira e válida
        let deu = unsafe { Shell_NotifyIconW(acao, &d) }.as_bool();
        if acao != NIM_MODIFY {
            com(|b| b.mostrando = sim && deu);
        }
    }

    fn registrar_atalhos(lista: &[(String, ComandoSistema)]) -> Vec<String> {
        let Some((hwnd, antigos)) = com(|b| (b.hwnd, std::mem::take(&mut b.atalhos))) else {
            return Vec::new();
        };
        let (mut novos, mut ocupados) = (Vec::new(), Vec::new());
        // SAFETY: atalhos da nossa janela, registrados e soltos nesta linha de execução
        unsafe {
            for (id, _) in antigos {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
            for (i, (texto, cmd)) in lista.iter().enumerate() {
                let Some((mods, vk)) = interpretar_atalho(texto) else {
                    ocupados.push(trf!("{texto} (não entendi)", texto = texto));
                    continue;
                };
                let id = 100 + i as i32;
                if RegisterHotKey(Some(hwnd), id, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, vk).is_ok() {
                    novos.push((id, cmd.clone()));
                } else {
                    ocupados.push(texto.clone());
                }
            }
        }
        com(|b| b.atalhos = novos);
        ocupados
    }

    /// Mostra o menu e espera a escolha. Enquanto ele está aberto, as mensagens da janela continuam sendo
    /// atendidas (por [`proc_janela`], de dentro do `TrackPopupMenu`).
    fn menu() {
        // um menu por vez
        let Some(Some((hwnd, dica, tocando))) =
            com(|b| (!std::mem::replace(&mut b.menu_aberto, true)).then(|| (b.hwnd, b.dica.clone(), b.tocando)))
        else {
            return;
        };
        let escolha = sem_cair("menu da bandeja", || mostrar_menu(hwnd, &dica, tocando)).unwrap_or(0);
        let saindo = com(|b| {
            b.menu_aberto = false;
            b.saindo
        });
        crate::registro_ui::sistema_diz("bandeja");
        match escolha {
            CMD_TOCAR => mandar(ComandoSistema::TocarPausar),
            CMD_PROXIMA => mandar(ComandoSistema::Proxima),
            CMD_ANTERIOR => mandar(ComandoSistema::Anterior),
            CMD_MOSTRAR => mandar(ComandoSistema::Mostrar),
            CMD_SAIR => mandar(ComandoSistema::Sair),
            _ => {}
        }
        if saindo == Some(true) {
            // SAFETY: encerra o laço desta linha de execução
            unsafe { PostQuitMessage(0) };
        }
    }

    /// O comando escolhido (0: nenhum).
    fn mostrar_menu(hwnd: HWND, dica: &str, tocando: bool) -> usize {
        // SAFETY: menu criado, mostrado e destruído aqui, com a nossa janela como dona
        unsafe {
            let Ok(m) = CreatePopupMenu() else { return 0 };
            if !dica.is_empty() {
                let t = largo(dica);
                let _ = AppendMenuW(m, MF_STRING | MF_GRAYED, 0, PCWSTR(t.as_ptr()));
                let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let item = |id: usize, texto: &str| {
                let _ = AppendMenuW(m, MF_STRING, id, &HSTRING::from(texto));
            };
            item(CMD_TOCAR, if tocando { tr!("Pausar") } else { tr!("Tocar") });
            item(CMD_PROXIMA, tr!("Próxima"));
            item(CMD_ANTERIOR, tr!("Anterior"));
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
            item(CMD_MOSTRAR, tr!("Mostrar o Audiophile"));
            item(CMD_SAIR, tr!("Sair"));
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            // sem isto o menu não fecha ao clicar fora (documentado no TrackPopupMenu)
            let _ = SetForegroundWindow(hwnd);
            let escolha = TrackPopupMenu(
                m,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                p.x,
                p.y,
                Some(0),
                hwnd,
                None,
            );
            let _ = DestroyMenu(m);
            escolha.0 as usize
        }
    }

    fn atender_pedidos() {
        while let Some(Some(p)) = com(|b| b.rx.try_recv().ok()) {
            match p {
                PedidoBandeja::Faixa { dica, tocando } => {
                    let mostrando = com(|b| {
                        b.dica = dica;
                        b.tocando = tocando;
                        b.mostrando
                    });
                    if mostrando == Some(true) {
                        mostrar_icone(true);
                    }
                }
                PedidoBandeja::Opcoes(o) => {
                    let mudou = com(|b| std::mem::replace(&mut b.invertido, o.icone_invertido) != o.icone_invertido);
                    if mudou == Some(true) {
                        let novo = criar_icone(!o.icone_invertido);
                        let velho = com(|b| (b.mostrando, std::mem::replace(&mut b.icone, novo)));
                        if let Some((mostrando, velho)) = velho {
                            if mostrando {
                                mostrar_icone(true);
                            }
                            if let Some(i) = velho {
                                // SAFETY: ícone nosso, que a bandeja já trocou pelo novo
                                unsafe {
                                    let _ = DestroyIcon(i);
                                }
                            }
                        }
                    }
                    mostrar_icone(o.icone);
                    let ocupados = registrar_atalhos(&o.atalhos);
                    if !ocupados.is_empty() {
                        mandar(ComandoSistema::AtalhosOcupados(ocupados));
                    }
                }
            }
        }
    }

    /// Atende uma mensagem da janela da bandeja; `false`: não é nossa.
    fn atender(msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
        // sem o estado (a janela nascendo ou acabando), tudo segue o caminho padrão
        let Some(barra_criada) = com(|b| b.msg_barra_criada) else {
            return false;
        };
        match msg {
            WM_PEDIDO => atender_pedidos(),
            WM_ICONE => match lp.0 as u32 {
                WM_LBUTTONUP => {
                    crate::registro_ui::sistema_diz("bandeja");
                    mandar(ComandoSistema::AlternarJanela)
                }
                WM_RBUTTONUP => menu(),
                _ => {}
            },
            WM_HOTKEY => {
                let id = wp.0 as i32;
                let c = com(|b| b.atalhos.iter().find(|(i, _)| *i == id).map(|(_, c)| c.clone()));
                if let Some(Some(c)) = c {
                    crate::registro_ui::sistema_diz("atalho_global");
                    mandar(c);
                }
            }
            WM_SAIR => {
                mostrar_icone(false);
                registrar_atalhos(&[]);
                let aberto = com(|b| {
                    b.saindo = true;
                    b.menu_aberto
                });
                // SAFETY: fecha o nosso menu, ou encerra o laço desta linha de execução
                unsafe {
                    if aberto == Some(true) {
                        // quem abriu o menu encerra o laço quando ele fechar
                        let _ = EndMenu();
                    } else {
                        PostQuitMessage(0);
                    }
                }
            }
            m if m == barra_criada && m != 0 => {
                // o Explorer reiniciou: o ícone some e precisa voltar
                if com(|b| std::mem::replace(&mut b.mostrando, false)) == Some(true) {
                    mostrar_icone(true);
                }
            }
            _ => return false,
        }
        true
    }

    unsafe extern "system" fn proc_janela(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if sem_cair("bandeja", || atender(msg, wp, lp)) != Some(false) {
            return LRESULT(0);
        }
        // SAFETY: o resto vai para o tratamento padrão
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    fn rodar_bandeja(
        rx: mpsc::Receiver<PedidoBandeja>,
        tx: async_channel::Sender<ComandoSistema>,
        hwnd_tx: mpsc::Sender<isize>,
    ) {
        // SAFETY: janela invisível desta linha de execução, com o laço de mensagens logo abaixo
        unsafe {
            let inst = GetModuleHandleW(None).unwrap_or_default();
            let classe = w!("AudiophileSistema");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc_janela),
                hInstance: inst.into(),
                lpszClassName: classe,
                ..Default::default()
            };
            RegisterClassW(&wc);
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                classe,
                w!("Audiophile"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(inst.into()),
                None,
            ) else {
                tracing::warn!("bandeja: janela invisível não abriu");
                return;
            };
            let msg_barra_criada = RegisterWindowMessageW(w!("TaskbarCreated"));
            BANDEJA.with(|c| {
                *c.borrow_mut() = Some(Bandeja {
                    tx,
                    rx,
                    hwnd,
                    icone: None,
                    mostrando: false,
                    invertido: false,
                    dica: String::new(),
                    tocando: false,
                    atalhos: Vec::new(),
                    msg_barra_criada,
                    menu_aberto: false,
                    saindo: false,
                })
            });
            let _ = hwnd_tx.send(hwnd.0 as isize);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            let fim = BANDEJA.with(|c| c.borrow_mut().take());
            if let Some(i) = fim.and_then(|b| b.icone) {
                let _ = DestroyIcon(i);
            }
        }
    }

    /// As linhas de execução do sistema e os canais para elas.
    pub struct Sistema {
        midia: mpsc::Sender<PedidoMidia>,
        avisos: mpsc::Sender<(String, String, String)>,
        bandeja: mpsc::Sender<PedidoBandeja>,
        hwnd_bandeja: isize,
        opcoes: OpcoesSistema,
    }

    impl Sistema {
        pub fn iniciar(o: &OpcoesSistema, tx: async_channel::Sender<ComandoSistema>) -> Self {
            let (mtx, mrx) = mpsc::channel();
            let t = tx.clone();
            let _ = engine::trilha::em_fundo("midia", move || {
                // SAFETY: a linha de execução entra no apartamento multithread do WinRT antes de usá-lo
                unsafe {
                    let _ = windows::Win32::System::WinRT::RoInitialize(
                        windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
                    );
                }
                rodar_midia(mrx, t)
            });
            let (atx, arx) = mpsc::channel();
            let t = tx.clone();
            let _ = engine::trilha::em_fundo("avisos", move || {
                // SAFETY: idem, para as notificações
                unsafe {
                    let _ = windows::Win32::System::WinRT::RoInitialize(
                        windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
                    );
                }
                rodar_avisos(arx, t)
            });
            let (btx, brx) = mpsc::channel();
            let (htx, hrx) = mpsc::channel();
            let _ = engine::trilha::em_fundo("bandeja", move || rodar_bandeja(brx, tx, htx));
            let hwnd_bandeja = hrx.recv_timeout(std::time::Duration::from_secs(3)).unwrap_or(0);
            let s = Self {
                midia: mtx,
                avisos: atx,
                bandeja: btx,
                hwnd_bandeja,
                opcoes: o.clone(),
            };
            let _ = s.midia.send(PedidoMidia::Ligar(o.midia));
            s.pedir(PedidoBandeja::Opcoes(o.clone()));
            s
        }

        fn pedir(&self, p: PedidoBandeja) {
            if self.bandeja.send(p).is_ok() && self.hwnd_bandeja != 0 {
                // SAFETY: só acorda a janela invisível da bandeja
                unsafe {
                    let _ = PostMessageW(Some(HWND(self.hwnd_bandeja as *mut _)), WM_PEDIDO, WPARAM(0), LPARAM(0));
                }
            }
        }

        /// Faixa nova.
        pub fn faixa(&self, f: &InfoMidia) {
            let _ = self.midia.send(PedidoMidia::Faixa(f.clone()));
            let dica = if f.artista.is_empty() {
                f.titulo.clone()
            } else {
                format!("{} — {}", f.titulo, f.artista)
            };
            self.pedir(PedidoBandeja::Faixa { dica, tocando: true });
        }

        /// Tocando, pausado ou parado, e a posição.
        pub fn estado(&self, e: EstadoMidia, posicao_s: f64) {
            let _ = self.midia.send(PedidoMidia::Estado(e, posicao_s));
        }

        /// Avisa a bandeja do estado (para o menu dizer "Tocar" ou "Pausar").
        pub fn tocando(&self, sim: bool, dica: String) {
            self.pedir(PedidoBandeja::Faixa { dica, tocando: sim });
        }

        /// Notificação do Windows (a central de notificações guarda); clicar traz o app para `alvo`.
        pub fn notificar(&self, titulo: &str, corpo: &str, alvo: &str) {
            let _ = self.avisos.send((titulo.to_owned(), corpo.to_owned(), alvo.to_owned()));
        }

        pub fn reconfigurar(&mut self, o: &OpcoesSistema) {
            if *o == self.opcoes {
                return;
            }
            let _ = self.midia.send(PedidoMidia::Ligar(o.midia));
            self.pedir(PedidoBandeja::Opcoes(o.clone()));
            self.opcoes = o.clone();
        }
    }

    impl Drop for Sistema {
        fn drop(&mut self) {
            if self.hwnd_bandeja != 0 {
                // SAFETY: pede à janela da bandeja que tire o ícone e encerre
                unsafe {
                    let _ = PostMessageW(Some(HWND(self.hwnd_bandeja as *mut _)), WM_SAIR, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    // ------------------------------------------------------------------ notificações

    fn rodar_avisos(rx: mpsc::Receiver<(String, String, String)>, tx: async_channel::Sender<ComandoSistema>) {
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
        use windows::core::{HSTRING, IInspectable};
        let notificador = match ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(super::AUMID)) {
            Ok(n) => n,
            Err(e) => {
                tracing::warn!("notificações do Windows: {e}");
                return;
            }
        };
        while let Ok((titulo, corpo, alvo)) = rx.recv() {
            let feito = (|| -> windows::core::Result<()> {
                let doc = XmlDocument::new()?;
                doc.LoadXml(&HSTRING::from(super::xml_aviso(&titulo, &corpo, &alvo)))?;
                let aviso = ToastNotification::CreateToastNotification(&doc)?;
                let t = tx.clone();
                aviso.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
                    move |_, _| {
                        crate::registro_ui::sistema_diz("aviso_do_sistema");
                        let _ = t.send_blocking(ComandoSistema::Aviso(alvo.clone()));
                        Ok(())
                    },
                ))?;
                notificador.Show(&aviso)
            })();
            if let Err(e) = feito {
                tracing::warn!("notificação do Windows: {e}");
            }
        }
    }

    // ------------------------------------------------------------------ janela principal

    /// A janela está na frente (visível, não minimizada e com o foco).
    pub fn em_frente(hwnd: isize) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        // SAFETY: só consulta
        visivel(hwnd) && unsafe { GetForegroundWindow() }.0 as isize == hwnd
    }

    /// Esconde a janela (vai para a bandeja).
    pub fn esconder(hwnd: isize) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
        super::na_janela(move || {
            // SAFETY: a janela é a principal do programa, viva enquanto a interface roda
            unsafe {
                let _ = ShowWindow(HWND(hwnd as *mut _), SW_HIDE);
            }
        });
    }

    /// Mostra e traz para a frente (restaura se minimizada).
    pub fn mostrar(hwnd: isize) {
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, SW_SHOW, ShowWindow};
        super::na_janela(move || {
            // SAFETY: idem
            unsafe {
                let h = HWND(hwnd as *mut _);
                let _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
                let _ = SetForegroundWindow(h);
            }
        });
    }

    pub fn visivel(hwnd: isize) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        // SAFETY: só consulta
        unsafe {
            let h = HWND(hwnd as *mut _);
            IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool()
        }
    }

    /// Tocando: o computador não dorme (a tela pode apagar). Chamar sempre da mesma thread (a da interface).
    pub fn impedir_suspensao(sim: bool) {
        use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
        let f = if sim {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        // SAFETY: só muda o estado de energia pedido por esta thread
        unsafe {
            SetThreadExecutionState(f);
        }
    }

    static MINIMIZAR_PARA_BANDEJA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub fn minimizar_para_bandeja(sim: bool) {
        MINIMIZAR_PARA_BANDEJA.store(sim, std::sync::atomic::Ordering::Relaxed);
    }

    unsafe extern "system" fn subclasse(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        _id: usize,
        _dados: usize,
    ) -> LRESULT {
        use windows::Win32::UI::Shell::DefSubclassProc;
        use windows::Win32::UI::WindowsAndMessaging::{SIZE_MINIMIZED, WM_COMMAND, WM_SIZE};
        if msg != 0 && msg == MSG_BOTAO_CRIADO.load(std::sync::atomic::Ordering::Relaxed) {
            sem_cair("botões da barra de tarefas", || miniatura::criar_botoes(hwnd));
        }
        // THBN_CLICKED: um dos botões da miniatura da barra de tarefas
        if msg == WM_COMMAND && (wp.0 >> 16) & 0xFFFF == 0x1800 {
            if let (Some(c), Some(tx)) = (miniatura::comando((wp.0 & 0xFFFF) as u32), TX_JANELA.get()) {
                crate::registro_ui::sistema_diz("barra_de_tarefas");
                let _ = tx.send_blocking(c);
            }
            return LRESULT(0);
        }
        if msg == WM_SIZE
            && wp.0 as u32 == SIZE_MINIMIZED
            && MINIMIZAR_PARA_BANDEJA.load(std::sync::atomic::Ordering::Relaxed)
        {
            // minimizou: some da barra de tarefas e fica só o ícone
            esconder(hwnd.0 as isize);
        }
        // SAFETY: o resto segue o caminho normal da janela
        unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
    }

    static MSG_BOTAO_CRIADO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static TX_JANELA: std::sync::OnceLock<async_channel::Sender<ComandoSistema>> = std::sync::OnceLock::new();

    /// Escuta o "minimizar" da janela principal (para esconder na bandeja quando pedido) e os
    /// botões da miniatura da barra de tarefas (anterior, tocar/pausar, próxima).
    pub fn vigiar_janela(hwnd: isize, tx: async_channel::Sender<ComandoSistema>) {
        use windows::Win32::UI::Shell::SetWindowSubclass;
        use windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;
        let _ = TX_JANELA.set(tx);
        // SAFETY: subclasse na linha de execução dona da janela (a da interface)
        unsafe {
            let m = RegisterWindowMessageW(windows::core::w!("TaskbarButtonCreated"));
            MSG_BOTAO_CRIADO.store(m, std::sync::atomic::Ordering::Relaxed);
            let _ = SetWindowSubclass(HWND(hwnd as *mut _), Some(subclasse), 0xA0D1, 0);
        }
        // a janela já pode ter o botão na barra (a mensagem veio antes da subclasse)
        miniatura::criar_botoes(HWND(hwnd as *mut _));
    }

    /// Os três botões embaixo da miniatura da janela na barra de tarefas.
    pub mod miniatura {
        use std::cell::RefCell;

        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        };
        use windows::Win32::UI::Shell::{
            ITaskbarList3, THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_ENABLED, THUMBBUTTON, TaskbarList,
        };
        use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, HICON, LR_DEFAULTCOLOR};

        use super::super::ComandoSistema;

        const ANT: u32 = 1;
        const TOCAR: u32 = 2;
        const PROX: u32 = 3;

        #[derive(Clone)]
        struct Estado {
            barra: ITaskbarList3,
            hwnd: HWND,
            icones: [HICON; 4],
            tocando: bool,
        }

        thread_local! {
            static ESTADO: RefCell<Option<Estado>> = const { RefCell::new(None) };
        }

        pub fn comando(id: u32) -> Option<ComandoSistema> {
            Some(match id {
                ANT => ComandoSistema::Anterior,
                TOCAR => ComandoSistema::TocarPausar,
                PROX => ComandoSistema::Proxima,
                _ => return None,
            })
        }

        fn icone(desenho: super::super::Glifo) -> HICON {
            let lado = 32;
            let png = super::super::glifo_png(desenho, lado);
            // SAFETY: bytes de PNG válidos e o tamanho que eles têm
            unsafe {
                CreateIconFromResourceEx(&png, true, 0x0003_0000, lado as i32, lado as i32, LR_DEFAULTCOLOR)
                    .unwrap_or_default()
            }
        }

        fn botao(id: u32, ic: HICON, dica: &str) -> THUMBBUTTON {
            let mut b = THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: id,
                hIcon: ic,
                dwFlags: THBF_ENABLED,
                ..Default::default()
            };
            for (i, c) in dica.encode_utf16().take(259).enumerate() {
                b.szTip[i] = c;
            }
            b
        }

        fn botoes(e: &Estado) -> [THUMBBUTTON; 3] {
            [
                botao(ANT, e.icones[0], tr!("Anterior")),
                if e.tocando {
                    botao(TOCAR, e.icones[2], tr!("Pausar"))
                } else {
                    botao(TOCAR, e.icones[1], tr!("Tocar"))
                },
                botao(PROX, e.icones[3], tr!("Próxima")),
            ]
        }

        // As chamadas à barra de tarefas esperam o Explorer atendendo mensagens, e a janela pode chamar
        // `criar_botoes` de novo no meio: o estado fica solto enquanto elas rodam.

        pub fn criar_botoes(hwnd: HWND) {
            let antes = ESTADO.with(|c| c.borrow().as_ref().map(|e| (e.icones, e.tocando)));
            // SAFETY: COM na linha da interface; a barra só é usada nela
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let Ok(barra) = CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER) else {
                    return;
                };
                if barra.HrInit().is_err() {
                    return;
                }
                let (icones, tocando) = antes.unwrap_or_else(|| {
                    use super::super::Glifo::*;
                    ([icone(Anterior), icone(Tocar), icone(Pausar), icone(Proxima)], false)
                });
                let e = Estado {
                    barra,
                    hwnd,
                    icones,
                    tocando,
                };
                ESTADO.with(|c| *c.borrow_mut() = Some(e.clone()));
                // a segunda vez (Explorer reiniciou) os botões já existem: atualiza
                if e.barra.ThumbBarAddButtons(hwnd, &botoes(&e)).is_err() {
                    let _ = e.barra.ThumbBarUpdateButtons(hwnd, &botoes(&e));
                }
            }
        }

        /// Troca o botão do meio entre tocar e pausar.
        pub fn tocando(sim: bool) {
            let e = ESTADO.with(|c| {
                let mut g = c.borrow_mut();
                let e = g.as_mut().filter(|e| e.tocando != sim)?;
                e.tocando = sim;
                Some(e.clone())
            });
            if let Some(e) = e {
                // SAFETY: a mesma linha que criou os botões
                unsafe {
                    let _ = e.barra.ThumbBarUpdateButtons(e.hwnd, &botoes(&e));
                }
            }
        }
    }

    #[cfg(test)]
    mod testes {
        use std::time::{Duration, Instant};

        use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN};
        use windows::Win32::UI::WindowsAndMessaging::{
            GUI_INMENUMODE, GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId, WM_CANCELMODE, WM_KEYDOWN,
        };

        use super::*;

        /// A bandeja de verdade (a janela e o laço dela), sem ícone na barra de tarefas.
        struct Palco {
            pedidos: mpsc::Sender<PedidoBandeja>,
            comandos: async_channel::Receiver<ComandoSistema>,
            hwnd: isize,
            linha: std::thread::JoinHandle<()>,
        }

        fn ate(o_que: &str, mut f: impl FnMut() -> bool) {
            let t = Instant::now();
            while !f() {
                assert!(t.elapsed() < Duration::from_secs(10), "não aconteceu a tempo: {o_que}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        impl Palco {
            fn novo() -> Self {
                let (pedidos, rx) = mpsc::channel();
                let (tx, comandos) = async_channel::unbounded();
                let (htx, hrx) = mpsc::channel();
                let linha = std::thread::spawn(move || rodar_bandeja(rx, tx, htx));
                let hwnd = hrx.recv_timeout(Duration::from_secs(10)).unwrap();
                Self {
                    pedidos,
                    comandos,
                    hwnd,
                    linha,
                }
            }

            fn postar(&self, msg: u32, wp: usize, lp: u32) {
                // SAFETY: mensagem para a janela deste teste
                unsafe { PostMessageW(Some(HWND(self.hwnd as *mut _)), msg, WPARAM(wp), LPARAM(lp as isize)) }.unwrap();
            }

            fn menu_na_tela(&self) -> bool {
                let mut g = GUITHREADINFO {
                    cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                // SAFETY: só lê o estado da linha dona da janela
                unsafe {
                    let id = GetWindowThreadProcessId(HWND(self.hwnd as *mut _), None);
                    GetGUIThreadInfo(id, &mut g).is_ok() && g.flags.contains(GUI_INMENUMODE)
                }
            }

            fn abrir_menu(&self) {
                self.postar(WM_ICONE, 0, WM_RBUTTONUP);
                ate("o menu abrir", || self.menu_na_tela());
            }

            /// Abre o menu, desce uma vez e dá Enter. O menu abre onde está o mouse de quem usa o PC, e um movimento dele
            /// marca outro item no meio: aí tenta de novo. Devolve o último comando que veio.
            fn escolher_o_primeiro(&self) -> Option<ComandoSistema> {
                let mut veio = None;
                for _ in 0..20 {
                    self.abrir_menu();
                    self.postar(WM_KEYDOWN, VK_DOWN.0 as usize, 0);
                    self.postar(WM_KEYDOWN, VK_RETURN.0 as usize, 0);
                    let t = Instant::now();
                    while self.menu_na_tela() && t.elapsed() < Duration::from_millis(500) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    // o item marcado podia ser um apagado, que não fecha o menu
                    self.postar(WM_CANCELMODE, 0, 0);
                    ate("o menu fechar", || !self.menu_na_tela());
                    // a resposta do atalho vem depois do comando do item, se ele mandou algum
                    self.pedidos.send(PedidoBandeja::Opcoes(Self::opcoes("fim"))).unwrap();
                    self.postar(WM_PEDIDO, 0, 0);
                    while let c = self.comando()
                        && !matches!(c, ComandoSistema::AtalhosOcupados(_))
                    {
                        veio = Some(c);
                    }
                    if veio == Some(ComandoSistema::TocarPausar) {
                        break;
                    }
                }
                veio
            }

            fn opcoes(atalho: &str) -> OpcoesSistema {
                OpcoesSistema {
                    midia: false,
                    icone: false,
                    icone_invertido: false,
                    atalhos: vec![(atalho.to_owned(), ComandoSistema::Amei)],
                }
            }

            /// Um atalho que não existe: a bandeja responde com ele, e assim se sabe que atendeu o pedido.
            fn pedir_e_esperar(&self, atalho: &str) {
                self.pedidos.send(PedidoBandeja::Opcoes(Self::opcoes(atalho))).unwrap();
                self.postar(WM_PEDIDO, 0, 0);
                let c = self.comando();
                assert!(
                    matches!(&c, ComandoSistema::AtalhosOcupados(v) if v[0].contains(atalho)),
                    "{c:?}"
                );
            }

            fn comando(&self) -> ComandoSistema {
                let mut c = None;
                ate("um comando", || {
                    c = self.comandos.try_recv().ok();
                    c.is_some()
                });
                c.unwrap()
            }
        }

        #[test]
        fn o_menu_da_bandeja_abre_atende_pedidos_e_nao_derruba_o_app() {
            let p = Palco::novo();
            p.pedir_e_esperar("antes");
            p.abrir_menu();
            // com o menu na tela, a faixa muda e as opções mudam: atendidas na hora, sem fechar o menu
            let dica = "outra".to_owned();
            p.pedidos.send(PedidoBandeja::Faixa { dica, tocando: true }).unwrap();
            p.pedir_e_esperar("durante");
            p.postar(WM_ICONE, 0, WM_RBUTTONUP);
            p.pedir_e_esperar("outro clique");
            assert!(p.menu_na_tela());
            p.postar(WM_CANCELMODE, 0, 0);
            ate("o menu fechar", || !p.menu_na_tela());
            p.pedir_e_esperar("depois");
            // e escolher um item manda o comando dele (sem a dica, que seria o primeiro item, apagado)
            let dica = String::new();
            p.pedidos.send(PedidoBandeja::Faixa { dica, tocando: false }).unwrap();
            p.pedir_e_esperar("sem dica");
            assert_eq!(p.escolher_o_primeiro(), Some(ComandoSistema::TocarPausar));
            // sair com o menu aberto fecha o menu e encerra a linha
            p.abrir_menu();
            p.postar(WM_SAIR, 0, 0);
            ate("a bandeja encerrar", || p.linha.is_finished());
            p.linha.join().unwrap();
            assert!(p.comandos.is_empty());
        }

        #[test]
        fn um_panico_na_bandeja_fica_nela() {
            assert_eq!(sem_cair("teste", || panic!("de propósito")), None::<()>);
        }
    }
}

#[cfg(windows)]
pub use win::{em_frente, esconder, impedir_suspensao, minimizar_para_bandeja, mostrar, vigiar_janela, visivel};

/// Outro programa do Soulseek aberto neste computador (o nome dele): disputa a conta e a porta.
pub fn outro_soulseek() -> Option<&'static str> {
    programas_abertos().iter().find_map(|n| nome_soulseek(n))
}

/// O nome para mostrar de um executável conhecido da rede Soulseek.
fn nome_soulseek(exe: &str) -> Option<&'static str> {
    match exe.to_lowercase().trim_end_matches(".exe") {
        "soulseekqt" | "soulseek" | "slsk" => Some("Soulseek"),
        "nicotine" | "nicotine+" => Some("Nicotine+"),
        "slskd" => Some("slskd"),
        _ => None,
    }
}

/// Os executáveis rodando agora.
#[cfg(windows)]
fn programas_abertos() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    let mut v = Vec::new();
    // SAFETY: uma foto só de leitura dos processos; o tamanho da estrutura vai preenchido
    unsafe {
        let Ok(foto) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return v;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(foto, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            v.push(String::from_utf16_lossy(&e.szExeFile[..n]));
            ok = Process32NextW(foto, &mut e).is_ok();
        }
        let _ = CloseHandle(foto);
    }
    v
}

#[cfg(not(windows))]
fn programas_abertos() -> Vec<String> {
    // Linux: /proc; nos outros, não sabe
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path().join("comm")).ok())
        .map(|s| s.trim().to_owned())
        .collect()
}

/// Botão do meio da miniatura da barra de tarefas: tocar ou pausar.
#[cfg(windows)]
pub fn miniatura_tocando(sim: bool) {
    win::miniatura::tocando(sim);
}

#[cfg(not(windows))]
pub fn miniatura_tocando(_: bool) {}

#[cfg(not(windows))]
pub fn impedir_suspensao(_: bool) {}

#[cfg(not(windows))]
pub fn esconder(_: isize) {}
#[cfg(not(windows))]
pub fn mostrar(_: isize) {}
#[cfg(not(windows))]
pub fn visivel(_: isize) -> bool {
    true
}
#[cfg(not(windows))]
pub fn minimizar_para_bandeja(_: bool) {}
#[cfg(not(windows))]
pub fn vigiar_janela(_: isize, _: async_channel::Sender<ComandoSistema>) {}

/// A cor de destaque do Windows (Personalização → Cores), lida do registro do usuário.
#[cfg(windows)]
pub fn cor_do_windows() -> Option<crate::cor::Cor> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let mut v: u32 = 0;
    let mut tam = std::mem::size_of::<u32>() as u32;
    // SAFETY: buffer de 4 bytes para um DWORD, tamanho informado
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut v).cast()),
            Some(&raw mut tam),
        )
    };
    if r.is_err() {
        return None;
    }
    // 0xAABBGGRR
    Some([
        (v & 0xff) as f32 / 255.0,
        ((v >> 8) & 0xff) as f32 / 255.0,
        ((v >> 16) & 0xff) as f32 / 255.0,
        1.0,
    ])
}
#[cfg(not(windows))]
pub fn cor_do_windows() -> Option<crate::cor::Cor> {
    None
}

/// R8.7: espera um processo sair (até `ms` milissegundos).
#[cfg(windows)]
pub fn esperar_processo(pid: u32, ms: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(h, ms);
            let _ = CloseHandle(h);
        }
    }
}

#[cfg(not(windows))]
pub fn esperar_processo(_: u32, _: u32) {}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_teclado_na_tela_so_encolhe_quando_cobre_o_pe() {
        use crate::telas::mini::Ret;
        let j = Ret::entre(0, 0, 1920, 1080);
        assert_eq!(coberto_por(j, Ret::entre(0, 680, 1920, 1080)), 400.0);
        assert_eq!(coberto_por(j, Ret::default()), 0.0, "fechado");
        assert_eq!(coberto_por(j, Ret::entre(300, 200, 900, 500)), 0.0, "solto no meio");
        assert_eq!(
            coberto_por(Ret::entre(0, 0, 1920, 600), Ret::entre(0, 680, 1920, 1080)),
            0.0,
            "abaixo da janela"
        );
    }

    #[test]
    fn conhece_os_programas_do_soulseek() {
        assert_eq!(nome_soulseek("SoulseekQt.exe"), Some("Soulseek"));
        assert_eq!(nome_soulseek("Nicotine+.exe"), Some("Nicotine+"));
        assert_eq!(nome_soulseek("audiophile.exe"), None);
        #[cfg(windows)]
        assert!(!programas_abertos().is_empty());
    }

    #[test]
    fn xml_da_notificacao_escapa_tudo() {
        let x = xml_aviso("Ana & <Bia>", "diz \"oi\" 'já'\u{7}", "privada:a&b");
        assert!(x.contains("<text>Ana &amp; &lt;Bia&gt;</text>"));
        assert!(x.contains("<text>diz &quot;oi&quot; &apos;já&apos; </text>"));
        assert!(x.contains("launch=\"privada:a&amp;b\""));
        assert!(x.contains("<audio silent=\"true\"/>"));
    }

    #[test]
    fn atalhos_em_portugues_e_ingles() {
        assert_eq!(
            interpretar_atalho("Ctrl+Alt+Espaço"),
            Some((MOD_CONTROL | MOD_ALT, 0x20))
        );
        assert_eq!(
            interpretar_atalho("ctrl + shift + right"),
            Some((MOD_CONTROL | MOD_SHIFT, 0x27))
        );
        assert_eq!(interpretar_atalho("Win+F12"), Some((MOD_WIN, 0x7B)));
        assert_eq!(
            interpretar_atalho("Ctrl+Alt+L"),
            Some((MOD_CONTROL | MOD_ALT, b'L' as u32))
        );
        assert_eq!(interpretar_atalho("Espaço"), None, "sem modificador não vale");
        assert_eq!(interpretar_atalho("Ctrl+A+B"), None);
        assert_eq!(interpretar_atalho("Ctrl+Coisa"), None);
    }

    #[test]
    fn icone_tem_furo_e_borda_suave() {
        let lado = 32;
        let px = desenhar_icone(lado, true);
        let alfa = |x: u32, y: u32| px[((y * lado + x) * 4 + 3) as usize];
        assert_eq!(alfa(16, 16), 0, "furo no meio");
        assert_eq!(alfa(0, 0), 0, "canto vazio");
        assert_eq!(alfa(16, 3), 255, "disco cheio perto da borda");
        assert!((1..255).contains(&alfa(16, 0)) || alfa(16, 0) == 0, "borda suavizada");
    }
}

#[cfg(test)]
mod testes_selo {
    use super::*;

    #[test]
    fn selo_no_canto_e_so_a_capa_sem_selo() {
        let dir = std::env::temp_dir().join(format!("selo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let capa = dir.join("capa.png");
        image::RgbaImage::from_pixel(300, 300, image::Rgba([30, 60, 200, 255]))
            .save(&capa)
            .unwrap();
        let px = |selo: Selo, x: u32, y: u32| {
            let png = icone_png(std::slice::from_ref(&capa), 64, selo).unwrap();
            if let Some(d) = std::env::var_os("SELO_DUMP") {
                std::fs::write(std::path::Path::new(&d).join(format!("{selo:?}.png")), &png).unwrap();
            }
            image::load_from_memory(&png).unwrap().to_rgba8().get_pixel(x, y).0
        };
        // o meio da capa fica intacto em todos
        for s in [Selo::Nenhum, Selo::Ambar, Selo::App] {
            assert_eq!(px(s, 20, 20), [30, 60, 200, 255], "{s:?}");
        }
        // sem selo, o canto de baixo é a capa
        assert_eq!(px(Selo::Nenhum, 50, 50), [30, 60, 200, 255]);
        // bolinha: âmbar no centro dela
        let c = px(Selo::Ambar, 50, 50);
        assert!(c[0] > 200 && c[1] > 130 && c[2] < 100, "{c:?}");
        // símbolo: o fundo âmbar do ícone perto do canto do selo
        let c = px(Selo::App, 38, 38);
        assert!(c[0] > 200 && c[1] > 130 && c[2] < 100, "{c:?}");
        assert_eq!(Selo::de("ambar"), Selo::Ambar);
        assert_eq!(Selo::de("nenhum"), Selo::Nenhum);
        assert_eq!(Selo::de("qualquer"), Selo::App);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A bancada de testes (docs/BANCADA.md) ligada: nada sai do processo (Explorer, outro programa, instalador).
/// Anota o que seria feito e diz para não fazer. Sempre falso sem a feature `bancada`.
pub fn bancada_bloqueia(o_que: &str) -> bool {
    if gpui_kit::bancada::ligada() {
        gpui_kit::bancada::bloquear(o_que.to_string());
        return true;
    }
    false
}
