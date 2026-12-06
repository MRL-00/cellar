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

/// The row-number gutter's width, matching the GPUI grid's 36 pt column.
pub const GUTTER_WIDTH: f32 = 36.0;

/// The column type's icon and tint: the shared GPUI mapping, extended for the
/// types Cellar's engines return that the classic grid already had glyphs for.
pub fn column_type_icon(
    data_type: &str,
    primary_key: bool,
    foreign_key: bool,
) -> (&'static rune::Icon, cellar_app_core::grid::ColorToken) {
    use crate::assets::{
        BRACKET, TYPE_BOOL, TYPE_CALENDAR, TYPE_HASH, TYPE_JSON, TYPE_KEY, TYPE_LINK, TYPE_TEXT,
    };
    use cellar_app_core::grid::ColorToken;
    if primary_key {
        return (&TYPE_KEY, ColorToken::Warn);
    }
    if foreign_key {
        return (&TYPE_LINK, ColorToken::Accent);
    }
    let kind = data_type.to_ascii_lowercase();
    let array = kind.ends_with("[]") || kind.ends_with(" array") || kind.starts_with('_');
    let binary = ["bytea", "binary", "blob", "image", "varbinary"]
        .iter()
        .any(|needle| kind.contains(needle));
    let icon = if array || binary {
        &BRACKET
    } else if [
        "int", "serial", "numeric", "decimal", "real", "double", "float", "bit", "money",
    ]
    .iter()
    .any(|needle| kind.contains(needle))
    {
        &TYPE_HASH
    } else if ["date", "time"].iter().any(|needle| kind.contains(needle)) {
        &TYPE_CALENDAR
    } else if kind.contains("bool") {
        &TYPE_BOOL
    } else if ["json", "object", "map"]
        .iter()
        .any(|needle| kind.contains(needle))
    {
        &TYPE_JSON
    } else {
        &TYPE_TEXT
    };
    (icon, ColorToken::FgMuted)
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
