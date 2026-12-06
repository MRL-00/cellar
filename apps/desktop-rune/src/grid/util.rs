//! Small shared helpers for the grid modules: locating a grid by its retained
//! table key, stable column and row ids, and the header glyphs derived from
//! `cellar_app_core::grid::row_format::column_type_icon`.

use crate::state::CellarApp;
use crate::state::workspace_ui::TableGridState;

/// The retained key a grid is registered under (`grid-<tab id>` for a table
/// tab, `query-results` for a query result grid).
pub fn grid_key(app: &CellarApp, grid: &TableGridState) -> String {
    let target: *const TableGridState = grid;
    for (key, candidate) in &app.table_grids {
        if std::ptr::eq(candidate, target) {
            return key.clone();
        }
    }
    for (key, editor) in &app.query_editors {
        if std::ptr::eq(&editor.result, target) {
            return key.clone();
        }
    }
    "query-results".into()
}

pub fn grid_by_key<'a>(app: &'a CellarApp, key: &str) -> Option<&'a TableGridState> {
    app.table_grids
        .get(key)
        .or_else(|| app.query_editors.get(key).map(|editor| &editor.result))
}

pub fn grid_mut<'a>(app: &'a mut CellarApp, key: &str) -> Option<&'a mut TableGridState> {
    if app.table_grids.contains_key(key) {
        return app.table_grids.get_mut(key);
    }
    app.query_editors
        .get_mut(key)
        .map(|editor| &mut editor.result)
}

/// The tab id a table grid key names, for actions that go through the runtime
/// (`spawn_reload_table`, commit review, paging).
pub fn tab_id_of(key: &str) -> Option<u64> {
    key.strip_prefix("grid-").and_then(|id| id.parse().ok())
}

/// Stable row ids for [`rune_kit::Table`]. The grid keeps server order, so the
/// row index is the identity.
pub fn row_id(row: usize) -> String {
    format!("r{row}")
}

/// Stable column ids. Column names may repeat in a query result, so the id is
/// the index and the title is the database name.
pub fn column_id(column: usize) -> String {
    format!("c{column}")
}

pub fn column_index(id: &str) -> Option<usize> {
    id.strip_prefix('c')?.parse().ok()
}

/// The row-number gutter's column id.
pub const GUTTER_ID: &str = "#";
pub const GUTTER_WIDTH: f32 = 38.0;

/// A one-character glyph for a column's type, resolved through the shared
/// `column_type_icon` mapping so the header and the schema tree agree.
pub fn column_glyph(data_type: &str, primary_key: bool, foreign_key: bool) -> &'static str {
    let (path, _) =
        cellar_app_core::grid::row_format::column_type_icon(data_type, primary_key, foreign_key);
    match path.rsplit('/').next().unwrap_or(path) {
        "type-key.svg" => "⌘",
        "type-link.svg" => "↗",
        "type-hash.svg" => "#",
        "type-calendar.svg" => "◷",
        "type-bool.svg" => "◐",
        "type-json.svg" => "{}",
        _ => "T",
    }
}

/// Header title for a column: its type glyph, name, and a pin mark when the
/// column is frozen.
pub fn column_title(
    data_type: &str,
    name: &str,
    primary_key: bool,
    foreign_key: bool,
    pinned: bool,
) -> String {
    let pin = if pinned { "⇤ " } else { "" };
    format!(
        "{pin}{} {name}",
        column_glyph(data_type, primary_key, foreign_key)
    )
}

/// Columns that are part of a foreign-key relationship, computed from the
/// schema metadata only so painting a frame never clones the result set.
pub fn foreign_key_columns(
    editable: &cellar_app_core::grid::editing::EditableGrid,
    grid: &TableGridState,
) -> std::collections::BTreeSet<usize> {
    let keys = &editable.table.foreign_keys;
    grid.columns
        .iter()
        .enumerate()
        .filter_map(|(index, column)| {
            keys.iter()
                .any(|key| key.columns.iter().any(|name| name == &column.name))
                .then_some(index)
        })
        .collect()
}

/// Columns whose every foreign key cannot be navigated (cross-catalog MySQL).
pub fn foreign_key_unavailable_columns(
    editable: &cellar_app_core::grid::editing::EditableGrid,
    grid: &TableGridState,
) -> std::collections::BTreeSet<usize> {
    if editable.source_engine() != cellar_core::driver::Engine::MySql {
        return std::collections::BTreeSet::new();
    }
    let schema = editable.target().schema.clone();
    grid.columns
        .iter()
        .enumerate()
        .filter_map(|(index, column)| {
            let matching = editable
                .table
                .foreign_keys
                .iter()
                .filter(|key| key.columns.iter().any(|name| name == &column.name))
                .collect::<Vec<_>>();
            (!matching.is_empty() && matching.iter().all(|key| key.referenced_schema != schema))
                .then_some(index)
        })
        .collect()
}
