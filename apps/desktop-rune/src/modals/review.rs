//! Commit review, CSV and connection import, setup transfer, and the schema
//! compare/visibility dialogs.

use super::*;

pub(super) fn commit_review(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let Some(review) = app.modals.commit_review.as_ref() else {
        return el();
    };
    let preview = review.preview.as_ref();
    let sql = preview
        .map(|preview| preview.sql.clone())
        .unwrap_or_default();
    let statement_count = preview.map_or(0, |preview| preview.statement_count);
    let expected = preview.map_or(0, |preview| preview.expected_rows);
    let committing = review.committing;
    let tab_id = review.tab_id;

    dialog(
        "commit",
        "Review changes",
        p,
        760.0,
        col()
            .gap(p.px(8.))
            .child(
                text(format!(
                    "{statement_count} statement(s) · {expected} row(s) affected"
                ))
                .font(TextStyle::new(p.px(11.5), 500.))
                .color(p.fg_secondary),
            )
            .child(
                col()
                    .w_full()
                    .h(p.px(300.))
                    .padding(p.px(8.))
                    .radius(p.px(4.))
                    .fill(p.inset)
                    .scroll(rune::ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(text(sql).font(k.ty.mono).color(p.fg)),
            )
            .children(review.error.as_ref().map(|error| {
                text(error.clone())
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.prod)
                    .wrap()
            })),
        row()
            .gap(p.px(8.))
            .child(label("Return commits · Esc cancels", p))
            .child(el().grow(1.0))
            .child(
                row()
                    .key("commit-cancel")
                    .h(p.px(22.))
                    .px(p.px(10.))
                    .center()
                    .radius(p.px(4.))
                    .border(1.0, p.border)
                    .hover_fill(p.menu_hover)
                    .on_press(move |app: &mut CellarApp| {
                        app.discard_pending_edits(tab_id);
                        app.modals.commit_review = None;
                    })
                    .child(
                        text("Discard edits")
                            .font(TextStyle::new(p.px(11.5), 400.))
                            .color(p.fg_secondary),
                    ),
            )
            .child(
                row()
                    .key("commit-accept")
                    .h(p.px(22.))
                    .px(p.px(12.))
                    .center()
                    .radius(p.px(4.))
                    .fill(p.accent)
                    .on_press(|app: &mut CellarApp| app.execute_commit())
                    .child(
                        text(if committing {
                            "Committing…"
                        } else {
                            "Commit"
                        })
                        .font(TextStyle::new(p.px(11.5), 500.))
                        .color(p.accent_fg),
                    ),
            ),
    )
}

pub(super) fn csv_import(app: &CellarApp, p: &CellarPalette) -> El {
    let Some(import) = app.modals.csv_import.as_ref() else {
        return el();
    };
    let rows = import.csv.as_ref().map_or(0, |csv| csv.rows.len());
    dialog(
        "csv-import",
        "Import CSV",
        p,
        560.0,
        col()
            .gap(p.px(6.))
            .child(label(
                import
                    .path
                    .as_ref()
                    .map(|path| format!("File: {}", path.display()))
                    .unwrap_or_else(|| "No file selected".into()),
                p,
            ))
            .child(label(format!("{rows} parsed row(s)"), p))
            .child(label(
                "Matching, insert-only, and upsert modes run through the reviewed commit path.",
                p,
            ))
            .children(import.error.as_ref().map(|error| {
                text(error.clone())
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.prod)
            })),
        row()
            .child(el().grow(1.0))
            .child(close_button("csv-import-close", p)),
    )
}

pub(super) fn connection_import(app: &CellarApp, p: &CellarPalette) -> El {
    let Some(import) = app.modals.connection_import.as_ref() else {
        return el();
    };
    let mut list = col().gap(p.px(2.));
    for candidate in import.candidates.iter().take(40) {
        list = list.child(
            row()
                .h(p.px(22.))
                .items_center()
                .gap(p.px(6.))
                .child(icon(&CHECK, p.px(10.)).color(if candidate.selected {
                    p.insert
                } else {
                    p.fg_disabled
                }))
                .child(
                    text(candidate.config.name.clone())
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg),
                )
                .children(candidate.conflict.then(|| {
                    text("exists")
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.warn)
                })),
        );
    }
    if import.candidates.is_empty() {
        list = list.child(label("No importable connections found yet.", p));
    }
    dialog(
        "connection-import",
        format!("Import from {}", import.source.label()).as_str(),
        p,
        600.0,
        col()
            .gap(p.px(8.))
            .child(label(import.source.hint(), p))
            .child(
                col()
                    .max_h(p.px(320.))
                    .scroll(rune::ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(list),
            )
            .children(import.skipped.first().map(|skipped| {
                text(format!("Skipped: {skipped}"))
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_muted)
            })),
        row()
            .child(el().grow(1.0))
            .child(close_button("connection-import-close", p)),
    )
}

pub(super) fn setup_transfer(app: &CellarApp, p: &CellarPalette) -> El {
    let Some(state) = app.modals.setup_transfer.as_ref() else {
        return el();
    };
    let title = match state.mode {
        SetupTransferMode::Export => "Export setup",
        SetupTransferMode::Import => "Import setup",
    };
    let summary = match state.mode {
        SetupTransferMode::Export => format!(
            "{} connection(s) selected · settings {} · layouts {}",
            state.export.connection_ids.len(),
            state
                .export
                .selected
                .contains(&cellar_app_core::domain::setup_transfer::SetupSection::Settings),
            state
                .export
                .selected
                .contains(&cellar_app_core::domain::setup_transfer::SetupSection::TableLayouts),
        ),
        SetupTransferMode::Import => state
            .plan
            .as_ref()
            .map(|plan| {
                format!(
                    "{} incoming connection(s) · {} layout(s)",
                    plan.connections.len(),
                    plan.layouts.len()
                )
            })
            .unwrap_or_else(|| "Choose a .cellar file".into()),
    };
    dialog(
        title,
        title,
        p,
        560.0,
        col()
            .gap(p.px(6.))
            .child(label(summary, p))
            .child(label(
                "Connection metadata only: passwords and keys never leave the keychain.",
                p,
            ))
            .children(state.message.as_ref().map(|message| {
                match message {
                    Ok(text) => label(text.clone(), p),
                    Err(error) => text(error.clone())
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.prod),
                }
            })),
        row()
            .child(el().grow(1.0))
            .child(close_button("setup-close", p)),
    )
}

// ---------------------------------------------------------------------------------------------
// Schema compare / visibility dialogs, save template, menus, toast
// ---------------------------------------------------------------------------------------------

pub(super) fn schema_compare_dialog(app: &CellarApp, p: &CellarPalette) -> El {
    let Some(state) = app.modals.schema_compare.as_ref() else {
        return el();
    };
    let side = state.side;
    let draft = match side {
        CompareSide::Source => &state.source,
        CompareSide::Target => &state.target,
    };
    dialog(
        "schema-compare",
        "Compare schemas",
        p,
        640.0,
        col()
            .gap(p.px(8.))
            .child(
                row()
                    .gap(p.px(6.))
                    .children([CompareSide::Source, CompareSide::Target].map(|value| {
                        let active = side == value;
                        row()
                            .key(format!("compare-side-{value:?}"))
                            .h(p.px(22.))
                            .px(p.px(8.))
                            .center()
                            .radius(p.px(4.))
                            .fill(if active {
                                p.accent_soft
                            } else {
                                p.panel_raised
                            })
                            .on_press(move |app: &mut CellarApp| {
                                if let Some(state) = app.modals.schema_compare.as_mut() {
                                    state.side = value;
                                }
                            })
                            .child(
                                text(format!("{value:?}"))
                                    .font(TextStyle::new(p.px(11.), 500.))
                                    .color(if active { p.fg } else { p.fg_muted }),
                            )
                    })),
            )
            .child(label(
                format!(
                    "{} · {}/{} · snapshot {:?}",
                    if draft.kind == crate::state::modals::CompareSourceKind::Live {
                        "Live"
                    } else {
                        "Snapshot"
                    },
                    draft.database,
                    draft.schema,
                    draft.snapshot_id.text
                ),
                p,
            ))
            .child(label(
                "Both sides must resolve before the comparison starts.",
                p,
            ))
            .children(state.error.as_ref().map(|error| {
                text(error.clone())
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.prod)
            })),
        row()
            .gap(p.px(8.))
            .child(el().grow(1.0))
            .child(close_button("schema-compare-close", p)),
    )
}

pub(super) fn schema_visibility(app: &CellarApp, p: &CellarPalette) -> El {
    let Some(state) = app.modals.schema_visibility.as_ref() else {
        return el();
    };
    dialog(
        "schema-visibility",
        "Choose schemas",
        p,
        520.0,
        col()
            .gap(p.px(6.))
            .child(label(
                format!(
                    "{}/{} · {} hidden · show hidden {}",
                    state.connection_id,
                    state.database,
                    state.hidden.len(),
                    state.show_hidden
                ),
                p,
            ))
            .child(label(
                "Hidden schemas stay out of the sidebar; nothing is dropped.",
                p,
            )),
        row()
            .child(el().grow(1.0))
            .child(close_button("schema-visibility-close", p)),
    )
}

pub(super) fn save_template(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let Some(state) = app.modals.save_template.as_ref() else {
        return el();
    };
    dialog(
        "save-template",
        "Save query as template",
        p,
        560.0,
        col()
            .gap(p.px(6.))
            .child(label("Name", p))
            .child(
                text(state.name.text.clone())
                    .font(TextStyle::new(p.px(11.5), 400.))
                    .color(p.fg)
                    .w_full()
                    .px(p.px(6.))
                    .py(p.px(3.))
                    .radius(p.px(4.))
                    .fill(p.inset),
            )
            .child(label("SQL", p))
            .child(
                col()
                    .h(p.px(200.))
                    .w_full()
                    .padding(p.px(8.))
                    .radius(p.px(4.))
                    .fill(p.inset)
                    .scroll(rune::ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(text(state.sql.clone()).font(k.ty.mono).color(p.fg)),
            )
            .children(state.error.as_ref().map(|error| {
                text(error.clone())
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.prod)
            })),
        row()
            .child(el().grow(1.0))
            .child(close_button("save-template-close", p)),
    )
}
