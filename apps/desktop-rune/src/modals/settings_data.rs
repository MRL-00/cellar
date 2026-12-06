//! Data settings: connection defaults, query history, and backups/exports.
//!
//! Mirrors the GPUI data sections: a labelled sub-line per section, a value
//! field with a unit beside it, and switches drawn disabled at the value this
//! build actually uses. Nothing here pretends to be editable, because these
//! preferences have no field in [`cellar_app_core::preferences`] yet.

use super::settings_sections::{readonly, rows_block, section_block, separator, setting_row};
use super::*;

pub(super) fn connections(p: &CellarPalette) -> El {
    let mut rows = vec![
        setting_row(
            "Read-only by default",
            None,
            disabled_toggle("settings-default-read-only", true, p),
            p,
        ),
        setting_row("Connection timeout", None, unit("10", "seconds", p), p),
        setting_row("Keep-alive interval", None, unit("30", "seconds", p), p),
        setting_row(
            "Application name",
            None,
            readonly("cellar (this machine)", p),
            p,
        ),
    ];
    let mut block = section_block("Defaults for new connections", std::mem::take(&mut rows), p);
    block = block.child(ui::hint(
        "Applied when you create a connection. Per-connection overrides win.",
        p,
    ));

    col()
        .w_full()
        .gap(p.px(8.))
        .child(block)
        .child(separator(p))
        .child(section_intro(
            "Production safety",
            "Cellar asks for an explicit confirmation before running these against any \
             connection tagged prod.",
            p,
        ))
        .child(rows_block(
            vec![
                setting_row(
                    "Confirm DML on prod",
                    None,
                    forced_toggle("settings-prod-confirm-dml", p),
                    p,
                ),
                setting_row(
                    "Confirm DROP / TRUNCATE on prod",
                    None,
                    forced_toggle("settings-prod-confirm-ddl", p),
                    p,
                ),
                setting_row(
                    "Block UPDATE without WHERE",
                    None,
                    disabled_toggle("settings-prod-block-update", true, p),
                    p,
                ),
                setting_row(
                    "Block DELETE without WHERE",
                    None,
                    disabled_toggle("settings-prod-block-delete", true, p),
                    p,
                ),
                setting_row(
                    "Max rows affected before warn",
                    None,
                    unit("100", "rows", p),
                    p,
                ),
            ],
            p,
        ))
}

pub(super) fn history(_app: &CellarApp, p: &CellarPalette) -> El {
    // Retained for 90 days: the third of GPUI's four choices.
    let mut retention = ui::segment_track(p).key("settings-history-retain");
    for (index, label_text) in ["7 days", "30 days", "90 days", "forever"]
        .into_iter()
        .enumerate()
    {
        retention = retention.child(ui::segment(
            format!("settings-history-retain-{index}"),
            label_text,
            index == 2,
            p,
        ));
    }
    col().w_full().gap(p.px(8.)).child(section_block(
        "Query history",
        vec![
            setting_row("Retain history for", None, retention, p),
            setting_row(
                "Store query results",
                None,
                disabled_toggle("settings-history-results", false, p),
                p,
            ),
        ],
        p,
    ))
}

pub(super) fn backups(_app: &CellarApp, p: &CellarPalette) -> El {
    let mut format = ui::segment_track(p).key("settings-export-format");
    for (index, label_text) in ["CSV", "JSON", "Parquet", "SQL INSERT"]
        .into_iter()
        .enumerate()
    {
        format = format.child(ui::segment(
            format!("settings-export-format-{index}"),
            label_text,
            index == 0,
            p,
        ));
    }

    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_intro(
            "Transfer setup",
            "Export your connections, appearance, and grid layouts to a file you can share or \
             restore on another machine. Passwords are never included.",
            p,
        ))
        .child(rows_block(
            vec![setting_row(
                "Share or move your setup",
                Some("Import lets you review each item and skip duplicates before applying."),
                row()
                    .w_full()
                    .items_center()
                    .gap(p.px(8.))
                    .child(
                        ui::button(
                            "settings-setup-transfer",
                            "Export setup…",
                            ButtonKind::Secondary,
                            true,
                            p,
                        )
                        .on_press(|app: &mut CellarApp| {
                            app.modals.setup_transfer =
                                Some(crate::state::modals::SetupTransferState::export());
                        }),
                    )
                    .child(
                        ui::button(
                            "settings-import-setup",
                            "Import setup…",
                            ButtonKind::Secondary,
                            true,
                            p,
                        )
                        .on_press(|app: &mut CellarApp| {
                            app.modals.setup_transfer =
                                Some(crate::state::modals::SetupTransferState::import());
                        }),
                    )
                    .child(
                        ui::button(
                            "settings-import-connections",
                            "Import connections…",
                            ButtonKind::Ghost,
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
                    ),
                p,
            )],
            p,
        ))
        .child(separator(p))
        .child(section_block(
            "Backups",
            vec![
                setting_row(
                    "Auto-snapshot before commits",
                    Some("pg_dump --schema-only + affected rows"),
                    disabled_toggle("settings-backup-auto", true, p),
                    p,
                ),
                setting_row(
                    "Snapshot location",
                    None,
                    row()
                        .w_full()
                        .items_center()
                        .gap(p.px(8.))
                        .child(
                            row()
                                .w(p.px(260.))
                                .shrink_by(0.0)
                                .child(readonly("~/.cellar/snapshots", p)),
                        )
                        .child(
                            ui::button(
                                "settings-snapshot-browse",
                                "Browse",
                                ButtonKind::Secondary,
                                false,
                                p,
                            )
                            .opacity(0.7),
                        ),
                    p,
                ),
                setting_row("Retain snapshots for", None, unit("30", "days", p), p),
            ],
            p,
        ))
        .child(separator(p))
        .child(section_block(
            "Export defaults",
            vec![
                setting_row("Format", None, format, p),
                setting_row("NULL as", None, unit("\\N", "", p), p),
                setting_row(
                    "Include headers",
                    None,
                    disabled_toggle("settings-export-headers", true, p),
                    p,
                ),
            ],
            p,
        ))
}

/// A section title with the one-line explanation GPUI puts under it.
fn section_intro(title: &'static str, sub: &'static str, p: &CellarPalette) -> El {
    col()
        .w_full()
        .gap(p.px(2.))
        .child(
            text(title)
                .font(TextStyle::new(p.px(12.5), 600.))
                .color(p.fg),
        )
        .child(ui::hint(sub, p))
}

/// A value field with its unit beside it: `10 seconds`.
fn unit(value: &'static str, suffix: &'static str, p: &CellarPalette) -> El {
    let mut line = row()
        .items_center()
        .gap(p.px(8.))
        .child(row().w(p.px(70.)).shrink_by(0.0).child(readonly(value, p)));
    if !suffix.is_empty() {
        line = line.child(ui::hint(suffix, p));
    }
    line
}

/// A switch at a fixed value the build enforces, drawn dimmed and inert.
fn disabled_toggle(key: &'static str, on: bool, p: &CellarPalette) -> El {
    ui::toggle(key, on, p).opacity(0.85)
}

/// A forced-on safety switch: amber, as GPUI paints the prod confirmations.
fn forced_toggle(key: &'static str, p: &CellarPalette) -> El {
    ui::toggle(key, true, p).fill(p.warn).opacity(0.85)
}
