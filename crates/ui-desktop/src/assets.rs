//! Ícones (Lucide, licença ISC em `assets/icons/LICENSE-LUCIDE`) e a fonte Inter (OFL, em
//! `assets/fonts/Inter-LICENSE`), embutidos no binário. O que não está aqui vem do pacote de ícones
//! do `gpui-component` (os componentes usam os dele).

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

const ICONES: &[(&str, &[u8])] = &[
    (
        "icons/audio-lines.svg",
        include_bytes!("../assets/icons/audio-lines.svg"),
    ),
    (
        "icons/audio-waveform.svg",
        include_bytes!("../assets/icons/audio-waveform.svg"),
    ),
    ("icons/bell.svg", include_bytes!("../assets/icons/bell.svg")),
    ("icons/bell-off.svg", include_bytes!("../assets/icons/bell-off.svg")),
    ("icons/check.svg", include_bytes!("../assets/icons/check.svg")),
    (
        "icons/chevron-right.svg",
        include_bytes!("../assets/icons/chevron-right.svg"),
    ),
    (
        "icons/circle-alert.svg",
        include_bytes!("../assets/icons/circle-alert.svg"),
    ),
    ("icons/command.svg", include_bytes!("../assets/icons/command.svg")),
    ("icons/contrast.svg", include_bytes!("../assets/icons/contrast.svg")),
    (
        "icons/corner-down-left.svg",
        include_bytes!("../assets/icons/corner-down-left.svg"),
    ),
    ("icons/disc-3.svg", include_bytes!("../assets/icons/disc-3.svg")),
    (
        "icons/folder-open.svg",
        include_bytes!("../assets/icons/folder-open.svg"),
    ),
    ("icons/house.svg", include_bytes!("../assets/icons/house.svg")),
    ("icons/keyboard.svg", include_bytes!("../assets/icons/keyboard.svg")),
    ("icons/library.svg", include_bytes!("../assets/icons/library.svg")),
    ("icons/list.svg", include_bytes!("../assets/icons/list.svg")),
    ("icons/list-music.svg", include_bytes!("../assets/icons/list-music.svg")),
    ("icons/mic-vocal.svg", include_bytes!("../assets/icons/mic-vocal.svg")),
    ("icons/moon.svg", include_bytes!("../assets/icons/moon.svg")),
    ("icons/palette.svg", include_bytes!("../assets/icons/palette.svg")),
    ("icons/pause.svg", include_bytes!("../assets/icons/pause.svg")),
    ("icons/play.svg", include_bytes!("../assets/icons/play.svg")),
    ("icons/repeat.svg", include_bytes!("../assets/icons/repeat.svg")),
    ("icons/repeat-1.svg", include_bytes!("../assets/icons/repeat-1.svg")),
    ("icons/search.svg", include_bytes!("../assets/icons/search.svg")),
    ("icons/settings.svg", include_bytes!("../assets/icons/settings.svg")),
    (
        "icons/shield-check.svg",
        include_bytes!("../assets/icons/shield-check.svg"),
    ),
    ("icons/shuffle.svg", include_bytes!("../assets/icons/shuffle.svg")),
    ("icons/skip-back.svg", include_bytes!("../assets/icons/skip-back.svg")),
    (
        "icons/skip-forward.svg",
        include_bytes!("../assets/icons/skip-forward.svg"),
    ),
    (
        "icons/sliders-horizontal.svg",
        include_bytes!("../assets/icons/sliders-horizontal.svg"),
    ),
    ("icons/sparkles.svg", include_bytes!("../assets/icons/sparkles.svg")),
    ("icons/speaker.svg", include_bytes!("../assets/icons/speaker.svg")),
    ("icons/sun.svg", include_bytes!("../assets/icons/sun.svg")),
    ("icons/tags.svg", include_bytes!("../assets/icons/tags.svg")),
    ("icons/volume-1.svg", include_bytes!("../assets/icons/volume-1.svg")),
    ("icons/volume-2.svg", include_bytes!("../assets/icons/volume-2.svg")),
    ("icons/volume-x.svg", include_bytes!("../assets/icons/volume-x.svg")),
    ("icons/x.svg", include_bytes!("../assets/icons/x.svg")),
];

/// Inter estática (3.19) em dois pesos. A Inter variável foi tentada primeiro, mas o GPUI no Windows
/// (coleção DirectWrite em memória) ignora o eixo de peso dela: tudo saía Regular.
pub const INTER: [&[u8]; 2] = [
    include_bytes!("../assets/fonts/Inter-Regular.otf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.otf"),
];
/// O nome de família (tipográfica) dentro dos arquivos.
pub const FAMILIA: &str = "Inter";

pub struct Recursos;

impl AssetSource for Recursos {
    fn load(&self, caminho: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, b)) = ICONES.iter().find(|(c, _)| *c == caminho) {
            return Ok(Some(Cow::Borrowed(b)));
        }
        gpui_kit::assets::Assets.load(caminho)
    }

    fn list(&self, caminho: &str) -> Result<Vec<SharedString>> {
        let mut v: Vec<SharedString> = ICONES
            .iter()
            .filter(|(c, _)| c.starts_with(caminho))
            .map(|(c, _)| SharedString::from(*c))
            .collect();
        v.extend(gpui_kit::assets::Assets.list(caminho)?);
        v.sort();
        v.dedup();
        Ok(v)
    }
}

/// Caminho de um ícone nosso. Entra em pânico nos testes se o ícone não foi embutido.
pub fn icone(nome: &str) -> SharedString {
    debug_assert!(
        ICONES
            .iter()
            .any(|(c, _)| c.strip_prefix("icons/").and_then(|c| c.strip_suffix(".svg")) == Some(nome)),
        "ícone {nome} não embutido"
    );
    SharedString::from(format!("icons/{nome}.svg"))
}
