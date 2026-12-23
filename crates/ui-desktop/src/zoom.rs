//! Tamanho da interface (retorno R9, item 20): um zoom por cima da escala do Windows. Em `auto`, a
//! interface cresce um pouco em telas largas (num 4K a 150% o Windows dá 2560 px lógicos, e tudo
//! ficava pequeno e espalhado). O fator entra no DPI lido pela plataforma (vendor/gpui-pre-windows),
//! então layout, texto e mouse continuam na mesma escala.

/// O fator para a opção `cfg` numa tela com `largura` px lógicos (na escala do Windows, sem zoom).
pub fn fator(cfg: &str, largura: f32) -> f32 {
    match cfg.trim().parse::<f32>() {
        Ok(p) => (p / 100.0).clamp(0.75, 2.0),
        Err(_) => {
            // até 1920 px: 100%; daí cresce meio ponto por ponto, até 130% (2560 px → 115%)
            let z = 1.0 + ((largura - 1920.0) / 1920.0 * 0.5).max(0.0);
            ((z * 20.0).round() / 20.0).min(1.3)
        }
    }
}

/// Largura lógica (na escala do Windows) da tela principal.
#[cfg(windows)]
pub fn largura_da_tela() -> f32 {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN};
    // SAFETY: consultas simples, sem ponteiros
    let (px, dpi) = unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN),
            windows::Win32::UI::HiDpi::GetDpiForSystem(),
        )
    };
    if px <= 0 || dpi == 0 {
        return 1920.0;
    }
    px as f32 * 96.0 / dpi as f32
}

#[cfg(not(windows))]
pub fn largura_da_tela() -> f32 {
    1920.0
}

/// Põe o zoom da configuração antes de abrir janelas. `texto` é o tamanho do texto: acima de 140% a interface cresce
/// junto, para nada ser cortado.
pub fn aplicar(cfg: &str, texto: f32) -> f32 {
    let z = (fator(cfg, largura_da_tela()) * crate::acesso_ui::partes_do_texto(texto).1).min(2.5);
    #[cfg(windows)]
    gpui_windows::definir_zoom(z);
    z
}

/// Troca o zoom com a janela aberta: grava o fator e pede à janela que releia o DPI (mensagem
/// postada, tratada depois do clique, fora do laço em que estamos).
#[cfg(windows)]
pub fn reaplicar(cfg: &str, texto: f32, hwnd: isize) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
    aplicar(cfg, texto);
    if hwnd != 0 {
        // SAFETY: a janela é do próprio programa; a mensagem não leva ponteiros
        let _ = unsafe {
            PostMessageW(
                Some(HWND(hwnd as *mut _)),
                gpui_windows::WM_GPUI_ZOOM,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

#[cfg(not(windows))]
pub fn reaplicar(cfg: &str, texto: f32, _hwnd: isize) {
    aplicar(cfg, texto);
}

#[cfg(test)]
mod testes {
    use super::fator;

    #[test]
    fn auto_cresce_em_tela_larga() {
        assert_eq!(fator("auto", 1366.0), 1.0);
        assert_eq!(fator("auto", 1920.0), 1.0);
        assert_eq!(fator("auto", 2560.0), 1.15);
        assert_eq!(fator("auto", 3840.0), 1.3);
        assert_eq!(fator("125", 2560.0), 1.25);
        assert_eq!(fator("lixo", 1920.0), 1.0);
        assert_eq!(fator("400", 1920.0), 2.0);
    }
}
