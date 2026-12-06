//! Grid context menus and the actions their items run. Every menu is a
//! Rune-drawn [`rune_kit::Menu`] pushed onto the workspace overlay layer, so it
//! is keyboard reachable and testable headlessly.

use cellar_app_core::grid::context_helpers::is_guid_type;
use cellar_app_core::grid::rich_format::{classify_rich_cell, rich_copy_text};
use cellar_app_core::grid::selection_helpers::CellPosition;
use cellar_core::query::{SortDirection, TableSortClause};
use rune::{El, Tx};
use rune_kit::{Kit, Menu, MenuItem, SortDir};

use crate::runtime_bridge::AppEvent;
use crate::state::CellarApp;
use crate::state::workspace_ui::FindUsagesState;
use crate::theme::CellarPalette;

use super::extras;
use super::util::{grid_by_key, grid_mut, tab_id_of};

const MENU_WIDTH: f32 = 220.0;

/// Builds whichever context menu is open for this grid.
pub fn context_menu(app: &CellarApp, key: &str, p: &CellarPalette, k: &Kit, layer: &mut Vec<El>) {
    let Some(grid) = grid_by_key(app, key) else {
        return;
    };
    let (header, cell, row) = extras::get(
        key,
        |extras| {
            (
                extras.header_menu.clone(),
                extras.cell_menu,
                extras.row_menu,
            )
        },
        (None, None, None),
    );
    if let Some((column, press)) = header {
        header_menu(app, key, &column, press.x, press.y, p, k, layer);
        return;
    }
    if let Some((row, column, press)) = cell {
        let _ = grid;
        cell_menu(app, key, row, column, press.x, press.y, p, k, layer);
        return;
    }
    if let Some((row, press)) = row {
        row_menu(app, key, row, press.x, press.y, p, k, layer);
    }
}

#[allow(clippy::too_many_arguments)]
fn header_menu(
    app: &CellarApp,
    key: &str,
    column: &str,
    x: f32,
    y: f32,
    p: &CellarPalette,
    k: &Kit,
    layer: &mut Vec<El>,
) {
    let Some(grid) = grid_by_key(app, key) else {
        return;
    };
    let Some(index) = super::util::column_index(column) else {
        return;
    };
    let Some(meta) = grid.columns.get(index) else {
        return;
    };
    let name = meta.name.clone();
    let mut menu = Menu::new(format!("{key}-header-menu"))
        .open(true)
        .at(x, y)
        .min_width(p.px(MENU_WIDTH));
    let target = key.to_owned();
    let id = column.to_owned();
    menu = menu.item(
        MenuItem::new("Sort ascending")
            .on_select(move |app: &mut CellarApp| set_sort(app, &target, &id, SortDirection::Asc)),
    );
    let target = key.to_owned();
    let id = column.to_owned();
    menu = menu.item(
        MenuItem::new("Sort descending")
            .on_select(move |app: &mut CellarApp| set_sort(app, &target, &id, SortDirection::Desc)),
    );
    let target = key.to_owned();
    menu = menu.item(
        MenuItem::new("Clear sort").on_select(move |app: &mut CellarApp| clear_sort(app, &target)),
    );
    let pinned = extras::get(key, |extras| extras.frozen > index, false);
    let target = key.to_owned();
    let id = column.to_owned();
    menu = menu.item(
        MenuItem::new(if pinned {
            "Unpin columns"
        } else {
            "Pin columns through here"
        })
        .on_select(move |app: &mut CellarApp| toggle_pin(app, &target, &id)),
    );
    let target = key.to_owned();
    let id = column.to_owned();
    menu = menu.item(
        MenuItem::new("Auto-fit column")
            .on_select(move |app: &mut CellarApp| fit_column(app, &target, &id)),
    );
    let target = key.to_owned();
    let id = column.to_owned();
    menu = menu.item(
        MenuItem::new("Hide column").on_select(move |app: &mut CellarApp| {
            if let Some(grid) = grid_mut(app, &target) {
                grid.table.hide_column(id.clone());
            }
            extras::with(&target, |extras| extras.clear_menus());
        }),
    );
    if let Some(tab_id) = tab_id_of(key) {
        let target = key.to_owned();
        let column_name = name.clone();
        menu = menu.item(MenuItem::new(format!("Find usages of {name}")).on_select(
            move |app: &mut CellarApp| {
                if let Some(table) = app.table_target(tab_id) {
                    let connection = table.connection_id.clone();
                    find_usages(
                        app,
                        connection,
                        Some(table.database.clone()),
                        table.schema.clone(),
                        table.table.clone(),
                        Some(column_name.clone()),
                    );
                }
                extras::with(&target, |extras| extras.clear_menus());
            },
        ));
    }
    let target = key.to_owned();
    menu = menu.item(MenuItem::new("Copy column name").on_select_tx(
        move |app: &mut CellarApp, tx: &mut Tx| {
            tx.copy(name.clone());
            extras::with(&target, |extras| extras.clear_menus());
            let _ = app;
        },
    ));
    let closing = key.to_owned();
    menu = menu.on_close(move |app: &mut CellarApp| {
        extras::with(&closing, |extras| extras.clear_menus());
        let _ = app;
    });
    menu.build(k, layer);
}

#[allow(clippy::too_many_arguments)]
fn cell_menu(
    app: &CellarApp,
    key: &str,
    row: usize,
    column: usize,
    x: f32,
    y: f32,
    p: &CellarPalette,
    k: &Kit,
    layer: &mut Vec<El>,
) {
    let Some(grid) = grid_by_key(app, key) else {
        return;
    };
    let position = CellPosition { row, column };
    let mut menu = Menu::new(format!("{key}-cell-menu"))
        .open(true)
        .at(x, y)
        .min_width(p.px(MENU_WIDTH));
    let target = key.to_owned();
    let copy = rich_copy_text(&grid.to_result(), row, column);
    menu = menu.item(MenuItem::new("Copy cell").on_select_tx(
        move |app: &mut CellarApp, tx: &mut Tx| {
            let text = if copy.is_empty() {
                super::editing::cell_edit_text_at(app, &target, position)
            } else {
                copy.clone()
            };
            tx.copy(text);
            extras::with(&target, |extras| extras.clear_menus());
        },
    ));
    let target = key.to_owned();
    menu = menu.item(MenuItem::new("Paste").on_select_tx(
        move |app: &mut CellarApp, tx: &mut Tx| {
            super::editing::select_cell(app, &target, position, false);
            super::editing::paste_selection(app, &target, tx);
            extras::with(&target, |extras| extras.clear_menus());
        },
    ));
    let target = key.to_owned();
    menu = menu.item(MenuItem::new("Edit cell").on_select_tx(
        move |app: &mut CellarApp, tx: &mut Tx| {
            super::editing::begin_edit(app, &target, position, None, tx);
            extras::with(&target, |extras| extras.clear_menus());
        },
    ));
    let target = key.to_owned();
    menu = menu.item(
        MenuItem::new("Set NULL").on_select(move |app: &mut CellarApp| {
            super::editing::set_cell_value(app, &target, position, None);
            extras::with(&target, |extras| extras.clear_menus());
        }),
    );
    let guid = grid
        .columns
        .get(column)
        .is_some_and(|column| is_guid_type(&column.data_type));
    if guid && grid.grid.is_some() {
        let target = key.to_owned();
        menu = menu.item(MenuItem::new("Generate new GUID").on_select(
            move |app: &mut CellarApp| {
                super::editing::set_cell_value(
                    app,
                    &target,
                    position,
                    Some(uuid::Uuid::new_v4().to_string()),
                );
                extras::with(&target, |extras| extras.clear_menus());
            },
        ));
    }
    let foreign_key = grid.grid.as_ref().is_some_and(|editable| {
        grid.columns
            .get(column)
            .is_some_and(|meta| editable.column_flags(&meta.name).1)
    });
    if foreign_key {
        let target = key.to_owned();
        menu = menu.item(MenuItem::new("Navigate foreign key").on_select(
            move |app: &mut CellarApp| {
                super::foreign_key::open_at(app, &target, position);
                extras::with(&target, |extras| extras.clear_menus());
            },
        ));
    }
    if classify_rich_cell(&grid.to_result(), row, column).is_some() {
        let target = key.to_owned();
        menu = menu.item(MenuItem::new("Open rich viewer").on_select(
            move |app: &mut CellarApp| {
                if let Some(grid) = grid_mut(app, &target) {
                    grid.rich_popover = Some(position);
                }
                extras::with(&target, |extras| extras.clear_menus());
            },
        ));
    }
    let closing = key.to_owned();
    menu = menu.on_close(move |app: &mut CellarApp| {
        extras::with(&closing, |extras| extras.clear_menus());
        let _ = app;
    });
    menu.build(k, layer);
}

#[allow(clippy::too_many_arguments)]
fn row_menu(
    app: &CellarApp,
    key: &str,
    row: usize,
    x: f32,
    y: f32,
    p: &CellarPalette,
    k: &Kit,
    layer: &mut Vec<El>,
) {
    let Some(grid) = grid_by_key(app, key) else {
        return;
    };
    let selected = if grid.selected_rows.is_empty() {
        vec![row]
    } else {
        grid.selected_rows.iter().copied().collect::<Vec<_>>()
    };
    let label = if selected.len() > 1 {
        format!("{} rows", selected.len())
    } else {
        "row".to_owned()
    };
    let mut menu = Menu::new(format!("{key}-row-menu"))
        .open(true)
        .at(x, y)
        .min_width(p.px(MENU_WIDTH));
    let target = key.to_owned();
    let rows = selected.clone();
    menu = menu.item(MenuItem::new(format!("Copy {label} as JSON")).on_select_tx(
        move |app: &mut CellarApp, tx: &mut Tx| {
            let text = super::export::formatted_rows(app, &target, &rows, true);
            tx.copy(text);
            extras::with(&target, |extras| extras.clear_menus());
        },
    ));
    if grid.grid.is_some() {
        let target = key.to_owned();
        menu = menu.item(
            MenuItem::new("Duplicate row").on_select(move |app: &mut CellarApp| {
                duplicate_row(app, &target, row);
                extras::with(&target, |extras| extras.clear_menus());
            }),
        );
        let target = key.to_owned();
        menu = menu.item(MenuItem::new(format!("Delete {label}")).on_select(
            move |app: &mut CellarApp| {
                super::editing::select_row(app, &target, row, false, false);
                super::editing::delete_selected_rows(app, &target);
                extras::with(&target, |extras| extras.clear_menus());
            },
        ));
    }
    let closing = key.to_owned();
    menu = menu.on_close(move |app: &mut CellarApp| {
        extras::with(&closing, |extras| extras.clear_menus());
        let _ = app;
    });
    menu.build(k, layer);
}

// ---------------------------------------------------------------------------------------------
// Actions shared with the toolbar and the header menu
// ---------------------------------------------------------------------------------------------

/// Sets the grid's sort (or clears it with `direction == None`) and reloads.
pub fn set_sort(app: &mut CellarApp, key: &str, column: &str, direction: SortDirection) {
    let Some(tab_id) = tab_id_of(key) else {
        return;
    };
    if pending_blocks(app, key) {
        return;
    }
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let name = super::util::column_index(column)
        .and_then(|index| grid.columns.get(index))
        .map(|meta| meta.name.clone());
    if let Some(name) = name {
        grid.sort = Some(TableSortClause {
            column: name,
            direction,
        });
        grid.table.set_sort(
            column.to_owned(),
            match direction {
                SortDirection::Asc => SortDir::Ascending,
                SortDirection::Desc => SortDir::Descending,
            },
        );
        app.spawn_reload_table(tab_id);
    }
}

/// Clears any sort.
pub fn clear_sort(app: &mut CellarApp, key: &str) {
    let Some(tab_id) = tab_id_of(key) else {
        return;
    };
    if pending_blocks(app, key) {
        return;
    }
    if let Some(grid) = grid_mut(app, key) {
        grid.sort = None;
        grid.table.clear_sort();
    }
    app.spawn_reload_table(tab_id);
}

/// Toggles the frozen-column prefix through `column`.
pub fn toggle_pin(app: &mut CellarApp, key: &str, column: &str) {
    let Some(index) = super::util::column_index(column) else {
        return;
    };
    extras::with(key, |extras| {
        extras.frozen = if extras.frozen > index { 0 } else { index + 1 };
        extras.clear_menus();
    });
    let _ = app;
}

/// Fits a column to its content and remembers it as a user width.
pub fn fit_column(app: &mut CellarApp, key: &str, column: &str) {
    let Some(index) = super::util::column_index(column) else {
        return;
    };
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let result = grid.to_result();
    if let Some(width) = cellar_app_core::grid::widths::fit_column_width(&result, index) {
        grid.table.set_column_width(column.to_owned(), width);
    }
    extras::with(key, |extras| {
        extras.widths_user_set.insert(column.to_owned());
        extras.clear_menus();
    });
}

/// Opens the bottom panel on a usage search for one object (or column).
fn find_usages(
    app: &mut CellarApp,
    connection_id: String,
    database: Option<String>,
    schema: String,
    object_name: String,
    column_name: Option<String>,
) {
    app.bottom.history_generation = app.bottom.history_generation.wrapping_add(1);
    let generation = app.bottom.history_generation;
    app.bottom.find_usages = Some(FindUsagesState {
        object_name: object_name.clone(),
        column_name: column_name.clone(),
        loading: true,
        ..FindUsagesState::default()
    });
    app.panels.bottom_panel_open = true;
    let registry = std::sync::Arc::clone(&app.registry);
    let bridge = app.bridge();
    app.runtime.spawn(async move {
        let result = registry
            .find_usages(
                &connection_id,
                database,
                schema,
                object_name,
                column_name,
                false,
            )
            .await
            .map_err(|error| error.to_string());
        bridge.send(AppEvent::FindUsagesFinished { generation, result });
    });
}

fn pending_blocks(app: &CellarApp, key: &str) -> bool {
    let pending = grid_by_key(app, key)
        .and_then(|grid| grid.grid.as_ref())
        .is_some_and(|editable| editable.pending_count() > 0);
    if pending {
        extras::with(key, |extras| {
            extras.edit_error = Some("Commit or revert pending edits before reloading data".into());
        });
    }
    pending
}

/// Copies a row's values into a fresh inserted row.
fn duplicate_row(app: &mut CellarApp, key: &str, row: usize) {
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let values = grid.rows.get(row).cloned().unwrap_or_default();
    let columns = grid.columns.len();
    let target_row = grid.rows.len();
    let result = grid.to_result();
    let Some(editable) = grid.grid.as_mut() else {
        return;
    };
    editable.insert_row(target_row);
    grid.rows
        .push(vec![cellar_core::value::CellValue::Null; columns]);
    for (column, value) in values.iter().enumerate() {
        if value.is_null() {
            continue;
        }
        let text = super::editing::cell_edit_text(value);
        let _ = editable.set_value(target_row, column, Some(text), &result);
    }
    grid.selected_rows.clear();
    grid.selected_rows.insert(target_row);
    grid.focused_cell = Some(CellPosition {
        row: target_row,
        column: 0,
    });
}
