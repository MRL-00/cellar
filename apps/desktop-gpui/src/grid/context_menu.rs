use cellar_core::{query::QueryResult, value::CellValue};
use cellar_runtime::export::{export_result, ExportFormat};
use gpui::{App, ClipboardItem, SharedString, WeakEntity};
use gpui_component::{
    menu::{PopupMenu, PopupMenuItem},
    Icon,
};

use super::{row::cell_edit_text, CellRange, DataGrid, DataGridEvent};

impl DataGrid {
    pub(super) fn header_context_menu(
        &self,
        mut menu: PopupMenu,
        column: usize,
        grid: WeakEntity<Self>,
    ) -> PopupMenu {
        let Some(meta) = self.result.columns.get(column) else {
            return menu;
        };
        if let Some(editable) = &self.editable {
            let target = editable.target().clone();
            let column_name = meta.name.clone();
            let column_target = target.clone();
            let column_grid = grid.clone();
            menu = menu
                .item(
                    PopupMenuItem::new(format!("Find Usages of {}", meta.name))
                        .icon(Icon::empty().path("icons/search.svg"))
                        .on_click(move |_, _, cx| {
                            column_grid
                                .update(cx, |_, cx| {
                                    cx.emit(DataGridEvent::FindUsages {
                                        target: column_target.clone(),
                                        column: Some(column_name.clone()),
                                    });
                                })
                                .ok();
                        }),
                )
                .item(
                    PopupMenuItem::new(format!("Find Usages of {}", target.table))
                        .icon(Icon::empty().path("icons/search.svg"))
                        .on_click(move |_, _, cx| {
                            grid.update(cx, |_, cx| {
                                cx.emit(DataGridEvent::FindUsages {
                                    target: target.clone(),
                                    column: None,
                                });
                            })
                            .ok();
                        }),
                );
        }
        menu.item(copy_item("Copy column name", meta.name.clone()))
    }

    pub(super) fn cell_context_menu(
        &self,
        mut menu: PopupMenu,
        row: usize,
        column: usize,
        grid: WeakEntity<Self>,
    ) -> PopupMenu {
        menu = menu.item(copy_item("Copy cell", self.displayed_cell(row, column)));
        let foreign_key = self
            .editable
            .as_ref()
            .and_then(|editable| self.result.columns.get(column).map(|meta| (editable, meta)))
            .is_some_and(|(editable, meta)| editable.column_flags(&meta.name).1);
        if foreign_key {
            match self.foreign_key_navigation_options(row, column) {
                Ok(options) => {
                    for option in options {
                        let label = option.label;
                        match option.lookup {
                            Ok((lookup, focus_column)) => {
                                let navigation_grid = grid.clone();
                                menu = menu.item(
                                    PopupMenuItem::new(label)
                                        .icon(Icon::empty().path("icons/type-link.svg"))
                                        .on_click(move |_, _, cx| {
                                            navigation_grid
                                                .update(cx, |grid, cx| {
                                                    grid.select_foreign_key_option(
                                                        Ok((lookup.clone(), focus_column.clone())),
                                                        cx,
                                                    );
                                                })
                                                .ok();
                                        }),
                                );
                            }
                            Err(reason) => {
                                menu = menu.item(
                                    PopupMenuItem::new(format!("{label} ({reason})"))
                                        .icon(Icon::empty().path("icons/type-link.svg"))
                                        .disabled(true),
                                );
                            }
                        }
                    }
                }
                Err(reason) => {
                    menu = menu.item(
                        PopupMenuItem::new(format!("Open referenced row ({reason})"))
                            .icon(Icon::empty().path("icons/type-link.svg"))
                            .disabled(true),
                    );
                }
            }
        }
        let guid = self
            .result
            .columns
            .get(column)
            .is_some_and(|column| is_guid_type(&column.data_type));
        let deleted = self
            .editable
            .as_ref()
            .is_some_and(|editable| editable.deleted_rows().contains(&row));
        if guid && self.editable.is_some() && !deleted {
            menu = menu.item(
                PopupMenuItem::new("Generate new GUID").on_click(move |_, _, cx| {
                    grid.update(cx, |grid, cx| {
                        grid.set_cell_value(row, column, Some(uuid::Uuid::new_v4().to_string()), cx)
                    })
                    .ok();
                }),
            );
        }
        menu
    }

    pub(super) fn row_context_menu(
        &self,
        mut menu: PopupMenu,
        row: usize,
        grid: WeakEntity<Self>,
    ) -> PopupMenu {
        let selected: Vec<usize> = if self.selected_rows.contains(&row) {
            self.selected_rows.iter().copied().collect()
        } else {
            vec![row]
        };
        let rows_label = if selected.len() > 1 {
            format!("{} rows", selected.len())
        } else {
            "row".to_owned()
        };
        for (label, format) in [
            (format!("Copy {rows_label} as CSV"), ExportFormat::Csv),
            (format!("Copy {rows_label} as TSV"), ExportFormat::Tsv),
            (format!("Copy {rows_label} as JSON"), ExportFormat::Json),
            (
                format!("Copy {rows_label} as SQL INSERT"),
                ExportFormat::Sql,
            ),
        ] {
            menu = menu.item(copy_rows_item(
                label,
                selected.clone(),
                format,
                false,
                grid.clone(),
            ));
        }
        if let Some(editable) = &self.editable {
            let deleted = editable.deleted_rows();
            let label = if selected.len() > 1 {
                if selected.iter().all(|row| deleted.contains(row)) {
                    format!("Unmark {} rows for delete", selected.len())
                } else {
                    format!("Delete {} rows", selected.len())
                }
            } else if deleted.contains(&row) {
                "Unmark row for delete".to_owned()
            } else if editable.inserted_rows().contains(&row) {
                "Cancel insert".to_owned()
            } else {
                "Delete row".to_owned()
            };
            menu = menu.item(PopupMenuItem::separator()).item(
                PopupMenuItem::new(label)
                    .icon(Icon::empty().path("icons/trash.svg"))
                    .on_click(move |_, _, cx| {
                        grid.update(cx, |grid, cx| grid.delete_selected_row(cx))
                            .ok();
                    }),
            );
        } else {
            menu = menu.item(PopupMenuItem::separator());
            for (label, format) in [
                ("Copy all rows as CSV", ExportFormat::Csv),
                ("Copy all rows as JSON", ExportFormat::Json),
                ("Copy all rows as SQL INSERT", ExportFormat::Sql),
            ] {
                menu = menu.item(copy_rows_item(
                    label,
                    (0..self.result.rows.len()).collect(),
                    format,
                    true,
                    grid.clone(),
                ));
            }
        }
        menu
    }

    fn displayed_cell(&self, row: usize, column: usize) -> String {
        if let Some(value) = self
            .editable
            .as_ref()
            .and_then(|editable| editable.display_value(row, column))
        {
            return value.unwrap_or_default();
        }
        self.result
            .rows
            .get(row)
            .and_then(|row| row.get(column))
            .filter(|value| !value.is_null())
            .map(cell_edit_text)
            .unwrap_or_default()
    }

    pub(super) fn formatted_rows(
        &self,
        rows: &[usize],
        format: ExportFormat,
        header: bool,
    ) -> String {
        self.formatted_region(rows, 0..self.result.columns.len(), format, header, false)
    }

    pub(super) fn formatted_cells(&self, selection: CellRange) -> String {
        let rows = (selection.start.row..=selection.end.row).collect::<Vec<_>>();
        self.formatted_region(
            &rows,
            selection.start.column..selection.end.column + 1,
            ExportFormat::Tsv,
            true,
            true,
        )
    }

    fn formatted_region(
        &self,
        rows: &[usize],
        columns: std::ops::Range<usize>,
        format: ExportFormat,
        header: bool,
        clipboard_nulls: bool,
    ) -> String {
        let rows = rows
            .iter()
            .filter_map(|row| {
                self.result.rows.get(*row).map(|cells| {
                    cells
                        .iter()
                        .enumerate()
                        .skip(columns.start)
                        .take(columns.end.saturating_sub(columns.start))
                        .map(|(column, value)| {
                            let value = match self
                                .editable
                                .as_ref()
                                .and_then(|editable| editable.display_value(*row, column))
                            {
                                Some(pending) => pending_cell_value(
                                    self.result
                                        .columns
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
        // Only the copied region: cloning the whole result to copy one cell
        // stalled the window on large results.
        let result = QueryResult {
            columns: self.result.columns[columns].to_vec(),
            rows,
            notices: Vec::new(),
            notice_capture: self.result.notice_capture.clone(),
            rows_affected: None,
            duration_ms: 0,
            truncated: false,
            total_rows: None,
        };
        let table = self
            .editable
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

    fn set_cell_value(
        &mut self,
        row: usize,
        column: usize,
        value: Option<String>,
        cx: &mut gpui::Context<Self>,
    ) {
        if self.reloading {
            return;
        }
        if let Some(editable) = &mut self.editable {
            self.edit_error = editable.set_value(row, column, value, &self.result).err();
            cx.notify();
        }
    }
}

/// Formats the rows when clicked. Doing it for every format while the menu
/// opened made a right-click wait for the whole result.
fn copy_rows_item(
    label: impl Into<SharedString>,
    rows: Vec<usize>,
    format: ExportFormat,
    header: bool,
    grid: WeakEntity<DataGrid>,
) -> PopupMenuItem {
    PopupMenuItem::new(label)
        .icon(Icon::empty().path("icons/copy.svg"))
        .on_click(move |_, _, cx: &mut App| {
            let Some(grid) = grid.upgrade() else {
                return;
            };
            let text = grid.read(cx).formatted_rows(&rows, format, header);
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        })
}

fn copy_item(label: impl Into<SharedString>, text: String) -> PopupMenuItem {
    PopupMenuItem::new(label)
        .icon(Icon::empty().path("icons/copy.svg"))
        .on_click(move |_, _, cx: &mut App| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        })
}

/// Rebuilds a typed cell from a pending string so JSON and SQL exports keep the
/// original value's type instead of quoting every edit as text.
fn pending_cell_value(data_type: &str, original: &CellValue, pending: Option<String>) -> CellValue {
    let Some(text) = pending else {
        return CellValue::Null;
    };
    let parsed = match original {
        CellValue::Bool(_) => text.parse::<bool>().ok().map(CellValue::Bool),
        CellValue::Int(_) => text.parse::<i64>().ok().map(CellValue::Int),
        CellValue::Float(_) => text.parse::<f64>().ok().map(CellValue::Float),
        CellValue::Numeric(_) => Some(CellValue::Numeric(text.clone())),
        CellValue::Uuid(_) => uuid::Uuid::parse_str(&text).ok().map(CellValue::Uuid),
        CellValue::Json(_) => serde_json::from_str(&text).ok().map(CellValue::Json),
        CellValue::Null => typed_from_data_type(data_type, &text),
        _ => None,
    };
    parsed.unwrap_or(CellValue::Text(text))
}

fn typed_from_data_type(data_type: &str, text: &str) -> Option<CellValue> {
    let kind = data_type.to_ascii_lowercase();
    if kind.contains("bool") {
        text.parse::<bool>().ok().map(CellValue::Bool)
    } else if ["int", "serial", "oid"]
        .iter()
        .any(|needle| kind.contains(needle))
        && !kind.contains("interval")
    {
        text.parse::<i64>().ok().map(CellValue::Int)
    } else if ["float", "double", "real"]
        .iter()
        .any(|needle| kind.contains(needle))
    {
        text.parse::<f64>().ok().map(CellValue::Float)
    } else if ["numeric", "decimal"]
        .iter()
        .any(|needle| kind.contains(needle))
    {
        Some(CellValue::Numeric(text.to_owned()))
    } else if kind.contains("uuid") {
        uuid::Uuid::parse_str(text).ok().map(CellValue::Uuid)
    } else if kind.contains("json") {
        serde_json::from_str(text).ok().map(CellValue::Json)
    } else {
        None
    }
}

fn is_guid_type(data_type: &str) -> bool {
    matches!(
        data_type
            .split(['(', '['])
            .next()
            .unwrap_or(data_type)
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "uuid" | "guid" | "uniqueidentifier"
    )
}

#[cfg(test)]
mod tests {
    use super::is_guid_type;

    #[test]
    fn guid_types_match_the_classic_grid() {
        assert!(is_guid_type("uuid"));
        assert!(is_guid_type("GUID"));
        assert!(is_guid_type("uniqueidentifier"));
        assert!(!is_guid_type("text"));
    }
}
