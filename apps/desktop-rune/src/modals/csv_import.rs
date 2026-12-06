//! CSV import: pick a file, map its columns onto the open table, and hand the
//! generated change set to the same review dialog grid edits use.

use super::*;
use crate::state::modals::{CommitReviewState, CsvImportState};
use crate::theme::CellarPalette;
use cellar_core::driver::Engine;
use cellar_runtime::csv_import::{
    ImportConfig, ImportMode, build_import_request, default_config, import_counts, parse_csv,
    validate_import,
};
use rune_kit::Checkbox;

/// Refuse a file this large before reading it: the parse is in-memory.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// Refuse more rows than the review can usefully show.
const MAX_ROWS: usize = 100_000;
pub(super) fn csv_import(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let import = app.modals.csv_import.as_ref()?;
    let k = &app.theme.kit;
    let table = app.model.table(&import.target);
    let csv = import.csv.as_ref();
    let rows = csv.map_or(0, |csv| csv.rows.len());
    let headers = csv.map(|csv| csv.headers.clone()).unwrap_or_default();

    let mut body = col()
        .w_full()
        .gap(p.px(8.))
        .child(file_row(import, p))
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .child(
                    text(import.target.schema.clone() + "." + &import.target.table.clone())
                        .font(TextStyle::new(p.px(12.), 500.).mono())
                        .color(p.fg),
                )
                .child(el().grow(1.0))
                .children(csv.map(|csv| {
                    ui::hint(
                        format!("{} column(s) · {rows} row(s)", csv.headers.len()),
                        p,
                    )
                })),
        );

    if rows > MAX_ROWS {
        body =
            body.child(ui::status_line(
                format!(
                    "This file has {rows} rows; the importer stops at {MAX_ROWS}. Split it first.",
                ),
                p.prod,
                p,
            ));
    }

    if let (Some(csv), Some(table), Some(config)) = (csv, table, import.config.as_ref()) {
        let errors = validate_import(csv, table, config);
        let counts = import_counts(csv, config);
        body = body.child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .child(ui::hint("Mode", p))
                .child(ui::segments(
                    "csv-mode",
                    &[
                        ("insert", "Insert only"),
                        ("update", "Update only"),
                        ("upsert", "Upsert"),
                    ],
                    match config.mode {
                        ImportMode::Insert => "insert",
                        ImportMode::Update => "update",
                        ImportMode::Upsert => "upsert",
                    },
                    p,
                    |app, value| {
                        if let Some(state) = app.modals.csv_import.as_mut()
                            && let Some(config) = state.config.as_mut()
                        {
                            config.mode = match value {
                                "insert" => ImportMode::Insert,
                                "update" => ImportMode::Update,
                                _ => ImportMode::Upsert,
                            };
                        }
                    },
                ))
                .child(el().grow(1.0))
                .child(ui::pill(
                    format!("{} to write", counts.to_write),
                    p.insert,
                    p.insert_soft,
                    p,
                ))
                .children((counts.skipped > 0).then(|| {
                    ui::pill(
                        format!("{} skipped", counts.skipped),
                        p.warn,
                        p.warn_soft,
                        p,
                    )
                })),
        );
        if !errors.is_empty() {
            body = body.child(ui::status_line(errors.join(" · "), p.prod, p));
        }

        let mut mapping = col().w_full().gap(p.px(2.)).key("csv-mapping");
        mapping = mapping.child(
            row()
                .w_full()
                .px(p.px(6.))
                .items_center()
                .gap(p.px(8.))
                .child(ui::hint("Target column", p).grow(1.0))
                .child(ui::hint("CSV field", p))
                .child(ui::hint("KEY", p))
                .child(ui::hint("UPDATE", p)),
        );
        for column in &table.columns {
            mapping = mapping.child(column_row(column.name.clone(), &headers, config, p, k));
        }
        body = body.child(ui::list(300.0, p, mapping));
    } else if csv.is_some() {
        body = body.child(ui::label(
            "The target table is no longer loaded, so its columns cannot be mapped.",
            p,
        ));
    } else if import.loading {
        body = body.child(ui::hint("Reading the file…", p));
    } else {
        body = body.child(ui::empty_state(
            "Choose a CSV file to map its columns onto this table.",
            p,
        ));
    }

    body = body.children(
        import
            .error
            .as_ref()
            .map(|error| ui::status_line(error.clone(), p.prod, p)),
    );

    let ready = import.config.is_some()
        && csv.is_some()
        && table.is_some()
        && rows <= MAX_ROWS
        && !import.loading;
    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::hint(
                "Nothing is sent until the review dialog executes.",
                p,
            ))
            .child(el().grow(1.0))
            .child(
                ui::button("csv-cancel", "Cancel", ButtonKind::Secondary, true, p)
                    .on_press(|app: &mut CellarApp| dismiss(app, Dialog::CsvImport)),
            )
            .child(ui::press_if(
                ready,
                ui::button(
                    "csv-commit",
                    "Preview & commit",
                    ButtonKind::Primary,
                    ready,
                    p,
                ),
                preview_and_commit,
            )),
        p,
    );

    Some(ui::panel(
        "csv-import",
        p,
        vp,
        PanelSize::fixed(760.0, p.px(640.).min(vp.max_panel_height(p)) / p.ui_scale),
        ui::header(
            "csv-import",
            "Import CSV",
            Some(&crate::assets::UPLOAD),
            None,
            p,
            |app: &mut CellarApp| dismiss(app, Dialog::CsvImport),
        ),
        body,
        footer,
    ))
}

fn file_row(import: &CsvImportState, p: &CellarPalette) -> El {
    row()
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .child(
            ui::button(
                "csv-pick",
                "Choose CSV…",
                ButtonKind::Secondary,
                !import.loading,
                p,
            )
            .on_press_tx(|_: &mut CellarApp, tx: &mut rune::Tx| {
                tx.open_file(
                    rune::FileDialogOptions::new().filter("CSV", &["csv", "tsv", "txt"]),
                    |app: &mut CellarApp, result, _| {
                        let Ok(Some(path)) = result else {
                            return;
                        };
                        load_file(app, path);
                    },
                );
            }),
        )
        .child(
            ui::hint(
                import
                    .path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "No file selected".to_owned()),
                p,
            )
            .grow(1.0),
        )
        .children(import.path.as_ref().and_then(|path| {
            std::fs::metadata(path)
                .ok()
                .map(|meta| ui::hint(format_bytes(meta.len()), p))
        }))
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Read and parse the chosen file. The 64 MiB cap is checked from metadata
/// before the bytes are read, so a mistaken pick cannot exhaust memory.
fn load_file(app: &mut CellarApp, path: std::path::PathBuf) {
    let metadata = std::fs::metadata(&path).ok();
    let too_big = metadata.as_ref().is_some_and(|meta| meta.len() > MAX_BYTES);
    if too_big {
        if let Some(state) = app.modals.csv_import.as_mut() {
            state.error = Some(format!(
                "{} is larger than the 64 MiB import limit",
                path.display()
            ));
        }
        return;
    }
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            if let Some(state) = app.modals.csv_import.as_mut() {
                state.error = Some(format!("Could not read {}: {error}", path.display()));
            }
            return;
        }
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let parsed = match parse_csv(&text) {
        Ok(parsed) => parsed,
        Err(error) => {
            if let Some(state) = app.modals.csv_import.as_mut() {
                state.error = Some(error);
                state.path = Some(path);
                state.csv = None;
                state.config = None;
                state.loading = false;
            }
            return;
        }
    };
    let config = app
        .modals
        .csv_import
        .as_ref()
        .and_then(|state| {
            app.model
                .table(&state.target)
                .map(|table| (table.clone(), state.target.clone()))
        })
        .map(|(table, _)| default_config(&parsed, &table));
    if let Some(state) = app.modals.csv_import.as_mut() {
        state.path = Some(path);
        state.csv = Some(parsed);
        state.config = config;
        state.loading = false;
        state.error = None;
    }
}

fn column_row(
    column: String,
    headers: &[String],
    config: &ImportConfig,
    p: &CellarPalette,
    k: &rune_kit::Kit,
) -> El {
    let mapped = config.mapping.get(&column).copied();
    let is_key = config.match_keys.contains(&column);
    let updates = config.update_fields.contains(&column);
    let busy = config.mode == ImportMode::Insert;
    let column_for_map = column.clone();
    let column_for_key = column.clone();
    let column_for_update = column.clone();
    let header_count = headers.len();
    let display = mapped
        .and_then(|index| headers.get(index).cloned())
        .unwrap_or_else(|| "— not mapped —".to_owned());
    row()
        .key(format!("csv-column-{column}"))
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .px(p.px(6.))
        .py(p.px(2.))
        .radius(p.px(4.))
        .hover_fill(p.menu_hover)
        .child(
            text(column.clone())
                .font(TextStyle::new(p.px(12.), 400.).mono())
                .color(p.fg)
                .grow(1.0),
        )
        .child(
            row()
                .key(format!("csv-map-{column}"))
                .min_w(p.px(160.))
                .h(p.px(24.))
                .px(p.px(6.))
                .items_center()
                .radius(p.px(4.))
                .border(1.0, p.border_strong)
                .fill(p.inset)
                .hover_fill(p.panel_raised)
                .on_press(move |app: &mut CellarApp| {
                    cycle_mapping(app, &column_for_map, header_count);
                })
                .child(
                    text(display)
                        .font(TextStyle::new(p.px(11.5), 400.).mono())
                        .color(if mapped.is_some() { p.fg } else { p.fg_muted }),
                ),
        )
        .child(
            Checkbox::new(is_key)
                .label("Key")
                .on_toggle(move |app: &mut CellarApp| {
                    if let Some(state) = app.modals.csv_import.as_mut()
                        && let Some(config) = state.config.as_mut()
                    {
                        toggle_key(config, &column_for_key);
                    }
                })
                .build(k)
                .key(format!("csv-key-{column}")),
        )
        .child(
            Checkbox::new(updates)
                .label("Update")
                .on_toggle(move |app: &mut CellarApp| {
                    if let Some(state) = app.modals.csv_import.as_mut()
                        && let Some(config) = state.config.as_mut()
                    {
                        toggle_update(config, &column_for_update);
                    }
                })
                .build(k)
                .key(format!("csv-update-{column}"))
                .opacity(if busy { 0.4 } else { 1.0 }),
        )
}

/// Step a column through `not mapped → header 0 → header 1 → … → not mapped`.
fn cycle_mapping(app: &mut CellarApp, column: &str, headers: usize) {
    let Some(state) = app.modals.csv_import.as_mut() else {
        return;
    };
    let Some(config) = state.config.as_mut() else {
        return;
    };
    let next = match config.mapping.get(column).copied() {
        None if headers > 0 => Some(0),
        None => None,
        Some(index) if index + 1 < headers => Some(index + 1),
        Some(_) => None,
    };
    match next {
        Some(index) => {
            config.mapping.insert(column.to_owned(), index);
        }
        None => {
            config.mapping.remove(column);
            config.match_keys.retain(|key| key != column);
            config.update_fields.retain(|field| field != column);
            return;
        }
    }
    if !config.match_keys.contains(&column.to_owned())
        && !config.update_fields.contains(&column.to_owned())
    {
        config.update_fields.push(column.to_owned());
    }
}

fn toggle_key(config: &mut ImportConfig, column: &str) {
    if let Some(index) = config.match_keys.iter().position(|key| key == column) {
        config.match_keys.remove(index);
        config.update_fields.push(column.to_owned());
    } else if config.mapping.contains_key(column) {
        config.match_keys.push(column.to_owned());
        config.update_fields.retain(|field| field != column);
    }
}

fn toggle_update(config: &mut ImportConfig, column: &str) {
    if let Some(index) = config
        .update_fields
        .iter()
        .position(|field| field == column)
    {
        config.update_fields.remove(index);
    } else if config.mapping.contains_key(column) && !config.match_keys.contains(&column.to_owned())
    {
        config.update_fields.push(column.to_owned());
    }
}

/// Build the change set and open the review dialog, exactly as a grid edit does.
fn preview_and_commit(app: &mut CellarApp) {
    let Some(state) = app.modals.csv_import.as_ref() else {
        return;
    };
    let (Some(csv), Some(config)) = (state.csv.as_ref(), state.config.as_ref()) else {
        return;
    };
    let Some(table) = app.model.table(&state.target).cloned() else {
        return;
    };
    let request = build_import_request(&state.target.database, &table, csv, config);
    let tab_id = state.tab_id;
    let connection_id = state.target.connection_id.clone();
    let Some(engine) = app
        .connection(&connection_id)
        .map(|config| config.engine.family())
    else {
        return;
    };
    let mut review = CommitReviewState::new(tab_id, connection_id, request.clone(), true);
    match engine {
        Engine::Postgres => match cellar_diff::build_postgres_plan(&request) {
            Ok(plan) => review.preview = Some(plan.preview),
            Err(error) => review.error = Some(error.to_string()),
        },
        Engine::Mssql => match cellar_diff::build_mssql_plan(&request) {
            Ok(plan) => review.preview = Some(plan.preview),
            Err(error) => review.error = Some(error.to_string()),
        },
        other => {
            review.error = Some(format!(
                "{} does not support safe import commits yet",
                other.as_str()
            ));
        }
    }
    app.modals.csv_import = None;
    app.modals.commit_review = Some(review);
}
