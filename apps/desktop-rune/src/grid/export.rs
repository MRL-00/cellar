//! Copy and export rendering for the grid: the selection as TSV or JSON, and a
//! bounded page written to a chosen path through Rune's native save dialog.

use std::ops::Range;

use cellar_app_core::grid::context_helpers::pending_cell_value;
use cellar_core::query::QueryResult;
use cellar_core::value::CellValue;
use cellar_runtime::export::{ExportFormat, export_result};
use rune::{FileDialogOptions, Tx};

use crate::state::CellarApp;

use super::extras;
use super::util::grid_by_key;

/// Every loaded row, in column order, with pending edits applied.
pub fn formatted_rows(app: &CellarApp, key: &str, rows: &[usize], as_json: bool) -> String {
    let Some(grid) = grid_by_key(app, key) else {
        return String::new();
    };
    formatted_region(
        grid,
        rows,
        0..grid.columns.len(),
        if as_json {
            ExportFormat::Json
        } else {
            ExportFormat::Tsv
        },
        true,
        false,
    )
}

/// The focused cell block as TSV with a header row; NULLs copy as `NULL`, as in
/// the classic grid.
pub fn formatted_cell_block(
    app: &CellarApp,
    key: &str,
    rows: Range<usize>,
    columns: Range<usize>,
    format: ExportFormat,
    header: bool,
    clipboard_nulls: bool,
) -> String {
    let Some(grid) = grid_by_key(app, key) else {
        return String::new();
    };
    formatted_region(
        grid,
        &rows.collect::<Vec<_>>(),
        columns,
        format,
        header,
        clipboard_nulls,
    )
}

fn formatted_region(
    grid: &crate::state::workspace_ui::TableGridState,
    rows: &[usize],
    columns: Range<usize>,
    format: ExportFormat,
    header: bool,
    clipboard_nulls: bool,
) -> String {
    let mut result: QueryResult = grid.to_result();
    result.columns = grid.columns[columns.clone()].to_vec();
    result.rows = rows
        .iter()
        .filter_map(|row| {
            grid.rows.get(*row).map(|cells| {
                cells
                    .iter()
                    .enumerate()
                    .skip(columns.start)
                    .take(columns.end.saturating_sub(columns.start))
                    .map(|(column, value)| {
                        let pending = grid
                            .grid
                            .as_ref()
                            .and_then(|editable| editable.display_value(*row, column));
                        let value = match pending {
                            Some(pending) => pending_cell_value(
                                grid.columns
                                    .get(column)
                                    .map_or("", |column| column.data_type.as_str()),
                                value,
                                pending,
                            ),
                            None => value.clone(),
                        };
                        if clipboard_nulls && value.is_null() {
                            CellValue::Text("NULL".into())
                        } else {
                            value
                        }
                    })
                    .collect()
            })
        })
        .collect();
    let table = grid
        .grid
        .as_ref()
        .map(|editable| (editable.schema_name(), editable.table_name()));
    let mut bytes = Vec::new();
    if export_result(&mut bytes, &result, format, table).is_err() {
        return String::new();
    }
    let mut text = String::from_utf8(bytes).unwrap_or_default();
    if !header && matches!(format, ExportFormat::Csv | ExportFormat::Tsv) {
        text = text
            .split_once("\r\n")
            .map_or(String::new(), |(_, rows)| rows.to_owned());
    }
    text.trim_end().to_owned()
}

/// Opens the save dialog for a bounded page and writes it.
pub fn begin_export(app: &mut CellarApp, key: &str, format: ExportFormat, tx: &mut Tx) {
    let Some(grid) = grid_by_key(app, key) else {
        return;
    };
    if grid
        .grid
        .as_ref()
        .is_some_and(|editable| editable.pending_count() > 0)
    {
        extras::with(key, |extras| {
            extras.export_message =
                Some(Err("Commit or revert pending edits before export".into()));
        });
        return;
    }
    let rows = (0..grid.rows.len()).collect::<Vec<_>>();
    let text = formatted_region(grid, &rows, 0..grid.columns.len(), format, true, false);
    let table = grid
        .grid
        .as_ref()
        .map(|editable| editable.table_name().to_owned())
        .unwrap_or_else(|| "results".into());
    let file_name = format!("{table}.{}", format.extension());
    let glade_key = key.to_owned();
    extras::with(key, |extras| {
        extras.export_message = Some(Ok("Choose a destination…".into()));
    });
    let mut options =
        FileDialogOptions::new().filter(format.extension().to_uppercase(), &[format.extension()]);
    options.file_name = Some(file_name);
    tx.save_file(options, move |_app: &mut CellarApp, result, _tx| {
        let slot = match result {
            Ok(Some(path)) => match std::fs::write(&path, text.as_bytes()) {
                Ok(()) => Ok(format!("Saved {}", path.to_string_lossy())),
                Err(error) => Err(error.to_string()),
            },
            Ok(None) => Ok(String::new()),
            Err(error) => Err(error.to_string()),
        };
        extras::with(&glade_key, |extras| {
            extras.export_message = Some(slot.clone());
        });
    });
}
