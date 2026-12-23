//! Ícones (Lucide, licença ISC em `assets/icons/LICENSE-LUCIDE`) e a fonte Figtree (OFL, em
//! `assets/fonts/Figtree-LICENSE`), embutidos no binário. O que não está aqui vem do pacote de ícones
//! do `gpui-component` (os componentes usam os dele).

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

pub(crate) const ICONES: &[(&str, &[u8])] = &[
    ("icons/smartphone.svg", include_bytes!("../assets/icons/smartphone.svg")),
    ("icons/laptop.svg", include_bytes!("../assets/icons/laptop.svg")),
    ("icons/qr-code.svg", include_bytes!("../assets/icons/qr-code.svg")),
    ("icons/copy.svg", include_bytes!("../assets/icons/copy.svg")),
    ("icons/wifi.svg", include_bytes!("../assets/icons/wifi.svg")),
    ("icons/wifi-off.svg", include_bytes!("../assets/icons/wifi-off.svg")),
    ("icons/unplug.svg", include_bytes!("../assets/icons/unplug.svg")),
    (
        "icons/circle-check.svg",
        include_bytes!("../assets/icons/circle-check.svg"),
    ),
    (
        "icons/message-square.svg",
        include_bytes!("../assets/icons/message-square.svg"),
    ),
    (
        "icons/folder-clock.svg",
        include_bytes!("../assets/icons/folder-clock.svg"),
    ),
    ("icons/network.svg", include_bytes!("../assets/icons/network.svg")),
    ("icons/server.svg", include_bytes!("../assets/icons/server.svg")),
    (
        "icons/external-link.svg",
        include_bytes!("../assets/icons/external-link.svg"),
    ),
    ("icons/ban.svg", include_bytes!("../assets/icons/ban.svg")),
    ("icons/user-x.svg", include_bytes!("../assets/icons/user-x.svg")),
    ("icons/terminal.svg", include_bytes!("../assets/icons/terminal.svg")),
    ("icons/timer.svg", include_bytes!("../assets/icons/timer.svg")),
    ("icons/bell-ring.svg", include_bytes!("../assets/icons/bell-ring.svg")),
    ("icons/inbox.svg", include_bytes!("../assets/icons/inbox.svg")),
    ("icons/workflow.svg", include_bytes!("../assets/icons/workflow.svg")),
    ("icons/file-text.svg", include_bytes!("../assets/icons/file-text.svg")),
    ("icons/image-plus.svg", include_bytes!("../assets/icons/image-plus.svg")),
    ("icons/star-plus.svg", include_bytes!("../assets/icons/star-plus.svg")),
    ("icons/moon-star.svg", include_bytes!("../assets/icons/moon-star.svg")),
    ("icons/chart-bar.svg", include_bytes!("../assets/icons/chart-bar.svg")),
    ("icons/zap.svg", include_bytes!("../assets/icons/zap.svg")),
    ("icons/heart-off.svg", include_bytes!("../assets/icons/heart-off.svg")),
    ("icons/thumbs-up.svg", include_bytes!("../assets/icons/thumbs-up.svg")),
    (
        "icons/thumbs-down.svg",
        include_bytes!("../assets/icons/thumbs-down.svg"),
    ),
    ("icons/hash.svg", include_bytes!("../assets/icons/hash.svg")),
    (
        "icons/messages-square.svg",
        include_bytes!("../assets/icons/messages-square.svg"),
    ),
    ("icons/send.svg", include_bytes!("../assets/icons/send.svg")),
    ("icons/user-plus.svg", include_bytes!("../assets/icons/user-plus.svg")),
    ("icons/door-open.svg", include_bytes!("../assets/icons/door-open.svg")),
    ("icons/compass.svg", include_bytes!("../assets/icons/compass.svg")),
    ("icons/at-sign.svg", include_bytes!("../assets/icons/at-sign.svg")),
    ("icons/megaphone.svg", include_bytes!("../assets/icons/megaphone.svg")),
    (
        "icons/arrow-right.svg",
        include_bytes!("../assets/icons/arrow-right.svg"),
    ),
    ("icons/pin.svg", include_bytes!("../assets/icons/pin.svg")),
    ("icons/pin-off.svg", include_bytes!("../assets/icons/pin-off.svg")),
    ("icons/lock.svg", include_bytes!("../assets/icons/lock.svg")),
    ("icons/lock-open.svg", include_bytes!("../assets/icons/lock-open.svg")),
    ("icons/eye-off.svg", include_bytes!("../assets/icons/eye-off.svg")),
    (
        "icons/party-popper.svg",
        include_bytes!("../assets/icons/party-popper.svg"),
    ),
    ("icons/waves.svg", include_bytes!("../assets/icons/waves.svg")),
    ("icons/flame.svg", include_bytes!("../assets/icons/flame.svg")),
    (
        "icons/chart-no-axes-column.svg",
        include_bytes!("../assets/icons/chart-no-axes-column.svg"),
    ),
    ("icons/columns-3.svg", include_bytes!("../assets/icons/columns-3.svg")),
    ("icons/rows-3.svg", include_bytes!("../assets/icons/rows-3.svg")),
    (
        "icons/spell-check.svg",
        include_bytes!("../assets/icons/spell-check.svg"),
    ),
    ("icons/copy-minus.svg", include_bytes!("../assets/icons/copy-minus.svg")),
    ("icons/copy-check.svg", include_bytes!("../assets/icons/copy-check.svg")),
    ("icons/file-down.svg", include_bytes!("../assets/icons/file-down.svg")),
    ("icons/package.svg", include_bytes!("../assets/icons/package.svg")),
    ("icons/languages.svg", include_bytes!("../assets/icons/languages.svg")),
    ("icons/type.svg", include_bytes!("../assets/icons/type.svg")),
    ("icons/droplet.svg", include_bytes!("../assets/icons/droplet.svg")),
    ("icons/monitor.svg", include_bytes!("../assets/icons/monitor.svg")),
    ("icons/file-plus.svg", include_bytes!("../assets/icons/file-plus.svg")),
    ("icons/wrench.svg", include_bytes!("../assets/icons/wrench.svg")),
    ("icons/search-x.svg", include_bytes!("../assets/icons/search-x.svg")),
    ("icons/paintbrush.svg", include_bytes!("../assets/icons/paintbrush.svg")),
    ("icons/wind.svg", include_bytes!("../assets/icons/wind.svg")),
    ("icons/split.svg", include_bytes!("../assets/icons/split.svg")),
    (
        "icons/arrow-down-a-z.svg",
        include_bytes!("../assets/icons/arrow-down-a-z.svg"),
    ),
    ("icons/gauge.svg", include_bytes!("../assets/icons/gauge.svg")),
    ("icons/activity.svg", include_bytes!("../assets/icons/activity.svg")),
    ("icons/blend.svg", include_bytes!("../assets/icons/blend.svg")),
    ("icons/history.svg", include_bytes!("../assets/icons/history.svg")),
    ("icons/equal.svg", include_bytes!("../assets/icons/equal.svg")),
    ("icons/shield.svg", include_bytes!("../assets/icons/shield.svg")),
    (
        "icons/mouse-pointer.svg",
        include_bytes!("../assets/icons/mouse-pointer.svg"),
    ),
    ("icons/square.svg", include_bytes!("../assets/icons/square.svg")),
    (
        "icons/text-cursor.svg",
        include_bytes!("../assets/icons/text-cursor.svg"),
    ),
    (
        "icons/a-large-small.svg",
        include_bytes!("../assets/icons/a-large-small.svg"),
    ),
    ("icons/file-pen.svg", include_bytes!("../assets/icons/file-pen.svg")),
    ("icons/folder-x.svg", include_bytes!("../assets/icons/folder-x.svg")),
    ("icons/refresh-cw.svg", include_bytes!("../assets/icons/refresh-cw.svg")),
    ("icons/rotate-ccw.svg", include_bytes!("../assets/icons/rotate-ccw.svg")),
    ("icons/eye.svg", include_bytes!("../assets/icons/eye.svg")),
    (
        "icons/scroll-text.svg",
        include_bytes!("../assets/icons/scroll-text.svg"),
    ),
    ("icons/info.svg", include_bytes!("../assets/icons/info.svg")),
    ("icons/arrow-down.svg", include_bytes!("../assets/icons/arrow-down.svg")),
    (
        "icons/arrow-up-right.svg",
        include_bytes!("../assets/icons/arrow-up-right.svg"),
    ),
    (
        "icons/loader-circle.svg",
        include_bytes!("../assets/icons/loader-circle.svg"),
    ),
    ("icons/radio.svg", include_bytes!("../assets/icons/radio.svg")),
    ("icons/headphones.svg", include_bytes!("../assets/icons/headphones.svg")),
    (
        "icons/clipboard-paste.svg",
        include_bytes!("../assets/icons/clipboard-paste.svg"),
    ),
    (
        "icons/message-circle.svg",
        include_bytes!("../assets/icons/message-circle.svg"),
    ),
    ("icons/image.svg", include_bytes!("../assets/icons/image.svg")),
    ("icons/database.svg", include_bytes!("../assets/icons/database.svg")),
    ("icons/app-window.svg", include_bytes!("../assets/icons/app-window.svg")),
    ("icons/link.svg", include_bytes!("../assets/icons/link.svg")),
    ("icons/log-out.svg", include_bytes!("../assets/icons/log-out.svg")),
    ("icons/plug.svg", include_bytes!("../assets/icons/plug.svg")),
    ("icons/globe.svg", include_bytes!("../assets/icons/globe.svg")),
    ("icons/arrow-left.svg", include_bytes!("../assets/icons/arrow-left.svg")),
    // retorno R9, item 25: o "a" do Monograma âmbar (não é Lucide)
    ("icons/marca.svg", include_bytes!("../assets/icons/marca.svg")),
    ("icons/arrow-up.svg", include_bytes!("../assets/icons/arrow-up.svg")),
    (
        "icons/arrow-up-down.svg",
        include_bytes!("../assets/icons/arrow-up-down.svg"),
    ),
    ("icons/calendar.svg", include_bytes!("../assets/icons/calendar.svg")),
    (
        "icons/chevron-down.svg",
        include_bytes!("../assets/icons/chevron-down.svg"),
    ),
    (
        "icons/chevron-left.svg",
        include_bytes!("../assets/icons/chevron-left.svg"),
    ),
    ("icons/chevron-up.svg", include_bytes!("../assets/icons/chevron-up.svg")),
    ("icons/circle-x.svg", include_bytes!("../assets/icons/circle-x.svg")),
    ("icons/clock.svg", include_bytes!("../assets/icons/clock.svg")),
    ("icons/disc-album.svg", include_bytes!("../assets/icons/disc-album.svg")),
    ("icons/folder.svg", include_bytes!("../assets/icons/folder.svg")),
    ("icons/hard-drive.svg", include_bytes!("../assets/icons/hard-drive.svg")),
    ("icons/heart.svg", include_bytes!("../assets/icons/heart.svg")),
    (
        "icons/layout-grid.svg",
        include_bytes!("../assets/icons/layout-grid.svg"),
    ),
    (
        "icons/list-filter.svg",
        include_bytes!("../assets/icons/list-filter.svg"),
    ),
    ("icons/music.svg", include_bytes!("../assets/icons/music.svg")),
    ("icons/star.svg", include_bytes!("../assets/icons/star.svg")),
    ("icons/star-fill.svg", include_bytes!("../assets/icons/star-fill.svg")),
    ("icons/heart-fill.svg", include_bytes!("../assets/icons/heart-fill.svg")),
    ("icons/plus.svg", include_bytes!("../assets/icons/plus.svg")),
    ("icons/trash-2.svg", include_bytes!("../assets/icons/trash-2.svg")),
    ("icons/pencil.svg", include_bytes!("../assets/icons/pencil.svg")),
    (
        "icons/folder-plus.svg",
        include_bytes!("../assets/icons/folder-plus.svg"),
    ),
    ("icons/download.svg", include_bytes!("../assets/icons/download.svg")),
    ("icons/upload.svg", include_bytes!("../assets/icons/upload.svg")),
    ("icons/ellipsis.svg", include_bytes!("../assets/icons/ellipsis.svg")),
    (
        "icons/circle-minus.svg",
        include_bytes!("../assets/icons/circle-minus.svg"),
    ),
    (
        "icons/file-question.svg",
        include_bytes!("../assets/icons/file-question.svg"),
    ),
    ("icons/user-round.svg", include_bytes!("../assets/icons/user-round.svg")),
    ("icons/users.svg", include_bytes!("../assets/icons/users.svg")),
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
    (
        "icons/picture-in-picture-2.svg",
        include_bytes!("../assets/icons/picture-in-picture-2.svg"),
    ),
    ("icons/maximize-2.svg", include_bytes!("../assets/icons/maximize-2.svg")),
    ("icons/minimize-2.svg", include_bytes!("../assets/icons/minimize-2.svg")),
    ("icons/power.svg", include_bytes!("../assets/icons/power.svg")),
    (
        "icons/grip-vertical.svg",
        include_bytes!("../assets/icons/grip-vertical.svg"),
    ),
    ("icons/list-plus.svg", include_bytes!("../assets/icons/list-plus.svg")),
    ("icons/list-end.svg", include_bytes!("../assets/icons/list-end.svg")),
    ("icons/list-start.svg", include_bytes!("../assets/icons/list-start.svg")),
    (
        "icons/folder-search.svg",
        include_bytes!("../assets/icons/folder-search.svg"),
    ),
    (
        "icons/chevrons-down.svg",
        include_bytes!("../assets/icons/chevrons-down.svg"),
    ),
    (
        "icons/locate-fixed.svg",
        include_bytes!("../assets/icons/locate-fixed.svg"),
    ),
    ("icons/text-quote.svg", include_bytes!("../assets/icons/text-quote.svg")),
    ("icons/user-check.svg", include_bytes!("../assets/icons/user-check.svg")),
    ("icons/user-minus.svg", include_bytes!("../assets/icons/user-minus.svg")),
    ("icons/funnel.svg", include_bytes!("../assets/icons/funnel.svg")),
    ("icons/circle.svg", include_bytes!("../assets/icons/circle.svg")),
    ("icons/pen-line.svg", include_bytes!("../assets/icons/pen-line.svg")),
    ("icons/bookmark.svg", include_bytes!("../assets/icons/bookmark.svg")),
    (
        "icons/bookmark-check.svg",
        include_bytes!("../assets/icons/bookmark-check.svg"),
    ),
    ("icons/share-2.svg", include_bytes!("../assets/icons/share-2.svg")),
    (
        "icons/circle-user-round.svg",
        include_bytes!("../assets/icons/circle-user-round.svg"),
    ),
    ("icons/book-open.svg", include_bytes!("../assets/icons/book-open.svg")),
    ("icons/layers-2.svg", include_bytes!("../assets/icons/layers-2.svg")),
    ("icons/panel-left.svg", include_bytes!("../assets/icons/panel-left.svg")),
    ("icons/tag.svg", include_bytes!("../assets/icons/tag.svg")),
    (
        "icons/radio-tower.svg",
        include_bytes!("../assets/icons/radio-tower.svg"),
    ),
    (
        "icons/monitor-speaker.svg",
        include_bytes!("../assets/icons/monitor-speaker.svg"),
    ),
    ("icons/file-music.svg", include_bytes!("../assets/icons/file-music.svg")),
    (
        "icons/check-check.svg",
        include_bytes!("../assets/icons/check-check.svg"),
    ),
    (
        "icons/circle-plus.svg",
        include_bytes!("../assets/icons/circle-plus.svg"),
    ),
    (
        "icons/arrow-down-wide-narrow.svg",
        include_bytes!("../assets/icons/arrow-down-wide-narrow.svg"),
    ),
    (
        "icons/shield-alert.svg",
        include_bytes!("../assets/icons/shield-alert.svg"),
    ),
    ("icons/shield-x.svg", include_bytes!("../assets/icons/shield-x.svg")),
    (
        "icons/scan-search.svg",
        include_bytes!("../assets/icons/scan-search.svg"),
    ),
    ("icons/bug.svg", include_bytes!("../assets/icons/bug.svg")),
    ("icons/lightbulb.svg", include_bytes!("../assets/icons/lightbulb.svg")),
    (
        "icons/message-square-heart.svg",
        include_bytes!("../assets/icons/message-square-heart.svg"),
    ),
    (
        "icons/graduation-cap.svg",
        include_bytes!("../assets/icons/graduation-cap.svg"),
    ),
    (
        "icons/circle-question-mark.svg",
        include_bytes!("../assets/icons/circle-question-mark.svg"),
    ),
    (
        "icons/list-checks.svg",
        include_bytes!("../assets/icons/list-checks.svg"),
    ),
    ("icons/minus.svg", include_bytes!("../assets/icons/minus.svg")),
    ("icons/cloud.svg", include_bytes!("../assets/icons/cloud.svg")),
    ("icons/cloud-off.svg", include_bytes!("../assets/icons/cloud-off.svg")),
    (
        "icons/circle-arrow-down.svg",
        include_bytes!("../assets/icons/circle-arrow-down.svg"),
    ),
    (
        "icons/replace-all.svg",
        include_bytes!("../assets/icons/replace-all.svg"),
    ),
    ("icons/circle-dot.svg", include_bytes!("../assets/icons/circle-dot.svg")),
    ("icons/undo-2.svg", include_bytes!("../assets/icons/undo-2.svg")),
    (
        "icons/arrow-right-left.svg",
        include_bytes!("../assets/icons/arrow-right-left.svg"),
    ),
    (
        "icons/text-search.svg",
        include_bytes!("../assets/icons/text-search.svg"),
    ),
    (
        "icons/accessibility.svg",
        include_bytes!("../assets/icons/accessibility.svg"),
    ),
    ("icons/pointer.svg", include_bytes!("../assets/icons/pointer.svg")),
    ("icons/focus.svg", include_bytes!("../assets/icons/focus.svg")),
    ("icons/maximize.svg", include_bytes!("../assets/icons/maximize.svg")),
    (
        "icons/panel-right.svg",
        include_bytes!("../assets/icons/panel-right.svg"),
    ),
];

/// Figtree estática em quatro pesos (R7.1: a fonte geométrica do dicionário de design), tirada da
/// variável do google/fonts com o `fonttools varLib.instancer`. A variável não serve: o GPUI no Windows
/// (coleção DirectWrite em memória) ignora o eixo de peso, e tudo sai Regular (visto com a Inter na R2).
pub const FONTE: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/Figtree-Regular.ttf"),
    include_bytes!("../assets/fonts/Figtree-Medium.ttf"),
    include_bytes!("../assets/fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
];

pub struct Recursos;

impl AssetSource for Recursos {
    fn load(&self, caminho: &str) -> Result<Option<Cow<'static, [u8]>>> {
        // `icons/x.svg#3`: a geração do pacote só serve para o cache do GPUI
        let caminho = caminho.split_once('#').map_or(caminho, |(c, _)| c);
        // o pacote de tema vem primeiro
        if let Some(nome) = caminho.strip_prefix("icons/")
            && let Some(arq) = crate::pacote::arquivo(&format!("icones/{nome}"))
            && let Ok(b) = std::fs::read(arq)
        {
            return Ok(Some(Cow::Owned(b)));
        }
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
    match crate::pacote::geracao() {
        0 => SharedString::from(format!("icons/{nome}.svg")),
        g => SharedString::from(format!("icons/{nome}.svg#{g}")),
    }
}
