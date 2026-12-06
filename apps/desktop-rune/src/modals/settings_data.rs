//! Data settings: connection defaults, query history, and backups/exports.

use super::settings_sections::{readonly, section_block, separator, setting_row};
use super::*;

pub(super) fn connections(p: &CellarPalette) -> El {
    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block(
            "Defaults for new connections",
            vec![
                setting_row("Read-only by default", None, readonly("Off", p), p),
                setting_row("Connection timeout", None, readonly("30 s", p), p),
                setting_row("Keep-alive interval", None, readonly("60 s", p), p),
                setting_row("Application name", None, readonly("Cellar", p), p),
            ],
            p,
        ))
        .child(separator(p))
        .child(section_block(
            "Production safety",
            vec![
                setting_row("Confirm DML on prod", None, readonly("Always on", p), p),
                setting_row(
                    "Confirm DROP / TRUNCATE on prod",
                    None,
                    readonly("Always on", p),
                    p,
                ),
                setting_row("Block UPDATE without WHERE", None, readonly("Warn", p), p),
                setting_row("Block DELETE without WHERE", None, readonly("Warn", p), p),
            ],
            p,
        ))
}

pub(super) fn history(app: &CellarApp, p: &CellarPalette) -> El {
    let count = app.history.as_ref().map_or(0, |_| 0);
    col().w_full().gap(p.px(8.)).child(section_block(
        "Query history",
        vec![
            setting_row("Retain history for", None, readonly("90 days", p), p),
            setting_row(
                "Store query results",
                None,
                readonly("Off — SQL only", p),
                p,
            ),
            setting_row(
                "Storage summary",
                Some("local SQLite, never uploaded"),
                readonly(format!("{count} rows loaded this session"), p),
                p,
            ),
        ],
        p,
    ))
}

pub(super) fn backups(_app: &CellarApp, p: &CellarPalette) -> El {
    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block(
            "Export defaults",
            vec![
                setting_row("Format", None, readonly("CSV", p), p),
                setting_row("CSV delimiter", None, readonly(", (comma)", p), p),
                setting_row("NULL as", None, readonly("empty", p), p),
                setting_row("Include headers", None, readonly("On", p), p),
            ],
            p,
        ))
        .child(separator(p))
        .child(section_block(
            "Setup transfer",
            vec![
                setting_row(
                    "Move your setup",
                    Some("connections, preferences, and table layouts in one bundle"),
                    ui::button(
                        "settings-setup-transfer",
                        "Export or import…",
                        ButtonKind::Secondary,
                        true,
                        p,
                    )
                    .on_press(|app: &mut CellarApp| {
                        app.modals.setup_transfer =
                            Some(crate::state::modals::SetupTransferState::export());
                    }),
                    p,
                ),
                setting_row(
                    "Import from another client",
                    Some("DataGrip and TablePlus connection files"),
                    ui::button(
                        "settings-import-connections",
                        "Import connections…",
                        ButtonKind::Secondary,
                        true,
                        p,
                    )
                    .on_press(|app: &mut CellarApp| {
                        app.modals.connection_import =
                            Some(crate::state::modals::ConnectionImportState {
                                source: crate::state::modals::ImportSource::DataGrip,
                                candidates: Vec::new(),
                                skipped: Vec::new(),
                                message: None,
                                importing: false,
                            });
                    }),
                    p,
                ),
                setting_row(
                    "Snapshots",
                    Some("~/.cellar/snapshots"),
                    readonly("Saved by the schema comparison dialog", p),
                    p,
                ),
            ],
            p,
        ))
}
