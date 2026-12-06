//! System settings: the AI assistant, privacy, updates, and about.

use super::settings_sections::{readonly, section_block, section_intro, separator, setting_row};
use super::*;

pub(super) fn privacy(app: &CellarApp, p: &CellarPalette) -> El {
    let connections = app.model.connections().len();
    let plural = if connections == 1 {
        "connection"
    } else {
        "connections"
    };
    let storage = row()
        .w_full()
        .h(p.px(34.))
        .items_center()
        .gap(p.px(8.))
        .px(p.px(8.))
        .radius(p.px(5.))
        .border(1.0, p.border)
        .fill(p.panel_muted)
        .child(
            text("Connections")
                .font(TextStyle::new(p.px(12.), 500.))
                .color(p.fg)
                .w(p.px(160.)),
        )
        .child(
            text(format!("{connections} {plural}"))
                .font(TextStyle::new(p.px(12.), 400.))
                .color(p.fg_secondary)
                .grow(1.0),
        )
        .child(
            text("~/.cellar".to_owned())
                .font(TextStyle::new(p.px(11.5), 400.).mono())
                .color(p.fg_muted),
        );

    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block(
            "Telemetry",
            vec![
                setting_row(
                    "Send anonymous usage stats",
                    Some("counts of feature use, no query content"),
                    ui::toggle("settings-privacy-usage", false, p).opacity(0.85),
                    p,
                ),
                setting_row(
                    "Send crash reports",
                    Some("stack traces only, never DB contents"),
                    ui::toggle("settings-privacy-crashes", false, p).opacity(0.85),
                    p,
                ),
            ],
            p,
        ))
        .child(separator(p))
        .child(section_intro(
            "Stored locally only",
            "Cellar never uploads any of these. Open ~/.cellar to inspect.",
            p,
        ))
        .child(storage)
}

pub(super) fn updates(app: &CellarApp, p: &CellarPalette) -> El {
    let status = &app.modals.updater.status;
    let installing = app.modals.updater.installing;
    let last_checked = app
        .modals
        .updater
        .last_checked
        .clone()
        .unwrap_or_else(|| "never".to_owned());

    // The version, its status, and the one action that can run here.
    let banner = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(p.px(12.))
        .px(p.px(12.))
        .py(p.px(8.))
        .radius(p.px(5.))
        .border(1.0, p.border)
        .fill(p.inset)
        .child(
            row()
                .items_center()
                .gap(p.px(8.))
                .child(
                    text(concat!("v", env!("CARGO_PKG_VERSION")).to_owned())
                        .font(TextStyle::new(p.px(12.), 600.).mono())
                        .color(p.fg),
                )
                .child(
                    text(status.label().to_owned())
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_secondary),
                )
                .child(ui::hint(format!("last checked {last_checked}"), p)),
        )
        .child(ui::button(
            "settings-check-updates",
            if installing {
                "Working…"
            } else {
                "Check now"
            },
            ButtonKind::Secondary,
            !installing,
            p,
        ));

    let mut channel = ui::segment_track(p).key("settings-update-channel");
    for (index, label_text) in ["stable", "beta", "nightly"].into_iter().enumerate() {
        channel = channel.child(ui::segment(
            format!("settings-update-channel-{label_text}"),
            label_text,
            index == 0,
            p,
        ));
    }

    let mut rows = vec![
        setting_row("Release", None, banner, p),
        setting_row("Channel", None, channel, p),
        setting_row(
            "Auto-install on quit",
            None,
            ui::toggle("settings-update-auto-install", false, p).opacity(0.85),
            p,
        ),
    ];

    if let Some(update) = app.modals.updater.available() {
        let version = update.version.clone();
        rows.push(setting_row("Available", None, readonly(version, p), p));
        rows.push(setting_row(
            "Install",
            None,
            ui::button(
                "settings-install-update",
                "Install and restart",
                ButtonKind::Primary,
                !installing,
                p,
            )
            .on_press(|app: &mut CellarApp| app.install_update()),
            p,
        ));
    }
    if let cellar_app_core::domain::updater_core::UpdateStatus::Downloading(fraction) = status {
        rows.push(setting_row(
            "Progress",
            None,
            readonly(format!("{:.0}%", fraction * 100.0), p),
            p,
        ));
    }

    let notes = app
        .modals
        .updater
        .available()
        .and_then(|update| update.notes.clone())
        .unwrap_or_else(|| {
            "No release notes were published for this build; check the GitHub releases page."
                .to_owned()
        });

    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block("Updates", rows, p))
        .child(separator(p))
        .child(section_intro(
            "What's new",
            concat!("Recent changes in v", env!("CARGO_PKG_VERSION")),
            p,
        ))
        .child(ui::code_block(notes, Some(160.0), p, &app.theme.kit))
}

pub(super) fn about(app: &CellarApp, p: &CellarPalette) -> El {
    let connections = app.model.connections().len();
    let header = row()
        .w_full()
        .items_start()
        .gap(p.px(16.))
        .child(
            text("C".to_owned())
                .font(TextStyle::new(p.px(34.), 700.))
                .color(p.accent),
        )
        .child(
            col()
                .grow(1.0)
                .gap(p.px(4.))
                .child(
                    text("Cellar")
                        .font(TextStyle::new(p.px(19.), 600.))
                        .color(p.fg),
                )
                .child(ui::label(
                    "A fast, native database client with AI built in.",
                    p,
                ))
                .child(
                    text(format!(
                        "v{} · MIT licensed · {} connection(s) saved",
                        env!("CARGO_PKG_VERSION"),
                        connections
                    ))
                    .font(TextStyle::new(p.px(11.5), 400.).mono())
                    .color(p.fg_secondary),
                )
                .child(ui::hint("built by Matt List", p)),
        );

    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block("About", vec![header], p))
        .child(separator(p))
        .child(section_block(
            "Links",
            vec![setting_row(
                "Source & releases",
                None,
                row()
                    .items_center()
                    .gap(p.px(8.))
                    .child(
                        ui::button("about-github", "GitHub", ButtonKind::Secondary, true, p)
                            .on_press_tx(|_: &mut CellarApp, tx: &mut rune::Tx| {
                                let _ = tx.open_url("https://github.com/MRL-00/cellar");
                            }),
                    )
                    .child(
                        ui::button(
                            "about-changelog",
                            "Changelog",
                            ButtonKind::Secondary,
                            true,
                            p,
                        )
                        .on_press_tx(
                            |_: &mut CellarApp, tx: &mut rune::Tx| {
                                let _ = tx.open_url("https://github.com/MRL-00/cellar/releases");
                            },
                        ),
                    )
                    .child(
                        ui::button("about-license", "MIT licence", ButtonKind::Ghost, true, p)
                            .on_press_tx(|_: &mut CellarApp, tx: &mut rune::Tx| {
                                let _ = tx
                                    .open_url("https://github.com/MRL-00/cellar/blob/main/LICENSE");
                            }),
                    ),
                p,
            )],
            p,
        ))
        .child(ui::hint(
            "Cellar runs entirely on this machine. No telemetry, no hosted proxy, no cloud sync.",
            p,
        ))
}
