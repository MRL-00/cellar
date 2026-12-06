//! The update-available toast: a 280 point card in the window's bottom-right
//! corner, pushed into the overlay layer while the updater has a release to
//! offer.

use rune::{El, TextStyle, col, el, icon, row, text};

use crate::assets::{BOT, CLOSE, DOWNLOAD};
use crate::state::CellarApp;
use crate::theme::CellarPalette;

pub fn render(app: &CellarApp, p: &CellarPalette) -> Option<El> {
    if !app.modals.updater.visible() {
        return None;
    }
    let k = &app.theme.kit;
    let version = app
        .modals
        .updater
        .available()
        .map(|update| update.version.clone());
    let label = app.modals.updater.status.label();
    let installing = app.modals.updater.installing
        || matches!(
            app.modals.updater.status,
            cellar_app_core::domain::updater_core::UpdateStatus::Installing
        );

    let mut card = col()
        .key("update-toast")
        .pin(None, None, Some(p.px(16.)), Some(p.px(16.)))
        .w(p.px(280.))
        .padding(p.px(12.))
        .gap(p.px(8.))
        .radius(p.px(7.))
        .border(1.0, p.border)
        .fill(p.panel)
        .shadow(2.0, p.px(18.), p.overlay)
        .child(
            row()
                .w_full()
                .items_start()
                .gap(p.px(8.))
                .child(icon(&BOT, p.px(14.)).color(p.accent).a11y_hidden())
                .child(
                    col()
                        .min_w(0.0)
                        .grow(1.0)
                        .gap(p.px(2.))
                        .child(
                            text("Update available")
                                .font(TextStyle::new(p.px(12.), 600.))
                                .color(p.fg),
                        )
                        .child(
                            text(match &version {
                                Some(version) => format!("Version {version} is ready to download."),
                                None => label.clone(),
                            })
                            .font(k.ty.small)
                            .color(p.fg_secondary)
                            .wrap(),
                        ),
                )
                .child(
                    row()
                        .key("update-toast-dismiss")
                        .size(p.px(22.), p.px(22.))
                        .center()
                        .radius(p.px(4.))
                        .hover_fill(p.menu_hover)
                        .cursor(rune::Cursor::Pointer)
                        .help("Dismiss")
                        .on_press(|app: &mut CellarApp| app.dismiss_update())
                        .child(icon(&CLOSE, p.px(12.)).color(p.fg_muted).a11y_hidden()),
                ),
        );

    let progress = match app.modals.updater.status {
        cellar_app_core::domain::updater_core::UpdateStatus::Downloading(fraction) => {
            Some(fraction)
        }
        _ => None,
    };
    if let Some(fraction) = progress {
        card = card.child(
            el().w_full()
                .h(p.px(3.))
                .radius(p.px(2.))
                .fill(p.panel_muted)
                .child(
                    el().w(p.px(256. * fraction.clamp(0.0, 1.0)))
                        .h(p.px(3.))
                        .radius(p.px(2.))
                        .fill(p.accent),
                ),
        );
    }

    let view = row()
        .key("update-toast-view")
        .w_full()
        .h(p.px(26.))
        .center()
        .gap(p.px(4.))
        .radius(p.px(4.))
        .fill(if installing { p.panel_raised } else { p.accent })
        .child(
            icon(&DOWNLOAD, p.px(11.))
                .color(if installing { p.fg_muted } else { p.accent_fg })
                .a11y_hidden(),
        )
        .child(
            text(if installing {
                "Installing…"
            } else {
                "Update"
            })
            .font(TextStyle::new(p.px(11.5), 500.))
            .color(if installing { p.fg_muted } else { p.accent_fg }),
        );
    let view = if installing {
        view
    } else {
        view.cursor(rune::Cursor::Pointer)
            .help("Open Settings → Updates")
            .on_press(|app: &mut CellarApp| {
                app.dismiss_update();
                app.open_settings(
                    cellar_app_core::domain::settings_search::SettingsCategory::Appearance,
                );
            })
    };
    Some(card.child(view))
}
