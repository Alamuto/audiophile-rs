#![cfg(target_os = "windows")]

mod clipboard;
mod destination_list;
mod dialog;
mod direct_manipulation;
mod direct_write;
mod directx_atlas;
mod directx_devices;
mod directx_renderer;
mod dispatcher;
mod display;
mod events;
mod keyboard;
mod platform;
mod system_notifications;
mod system_settings;
mod util;
mod vsync;
mod window;
mod wrapper;

// ---- zoom da interface (Audiophile, retorno R9 item 20) -------------------------------------------
// Um fator por cima do DPI do Windows: layout, texto e mouse usam a mesma escala, então a interface
// inteira cresce sem que o app mude uma medida. Vale para janelas novas e a cada WM_DPICHANGED.

static ZOOM_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000); // 1.0

/// O zoom em uso (1.0 = o do Windows).
pub fn zoom() -> f32 {
    f32::from_bits(ZOOM_BITS.load(std::sync::atomic::Ordering::Relaxed))
}

pub use events::WM_GPUI_ZOOM;

/// Muda o zoom (0,5 a 3). Janelas abertas só pegam o novo valor no próximo WM_DPICHANGED.
pub fn definir_zoom(z: f32) {
    let z = if z.is_finite() { z.clamp(0.5, 3.0) } else { 1.0 };
    ZOOM_BITS.store(z.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

pub(crate) use clipboard::*;
pub(crate) use destination_list::*;
pub(crate) use direct_write::*;
pub(crate) use directx_atlas::*;
pub(crate) use directx_devices::*;
pub(crate) use directx_renderer::*;
pub(crate) use dispatcher::*;
pub(crate) use display::*;
pub(crate) use events::*;
pub(crate) use keyboard::*;
pub(crate) use platform::*;
pub(crate) use system_notifications::*;
pub(crate) use system_settings::*;
pub(crate) use util::*;
pub(crate) use vsync::*;
pub(crate) use window::*;
pub(crate) use wrapper::*;

pub use platform::WindowsPlatform;

/// Bancada de testes do Audiophile: o sistema de texto do Windows (DirectWrite), para rodar a interface sem
/// janela com as medidas de texto de verdade.
pub fn sistema_de_texto() -> anyhow::Result<std::sync::Arc<dyn gpui::PlatformTextSystem>> {
    Ok(std::sync::Arc::new(DirectWriteTextSystem::new()?))
}

pub(crate) use windows::Win32::Foundation::HWND;
