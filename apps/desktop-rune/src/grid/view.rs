//! The data grid itself: a `rune_kit::Table` with a frozen row-number gutter,
//! virtualized rows and columns, rich cells, inline editing, and the grid's
//! keyboard map.

use std::borrow::Cow;
use std::collections::BTreeSet;

use cellar_app_core::grid::row_format::row_background;
use cellar_core::query::SortDirection;
use rune::{El, KeyEvent, Tx, col, el, text};
use rune_kit::{SortDir, Table, TableColumn, TableState, TableStyle};

use crate::state::CellarApp;
use crate::state::workspace_ui::TableGridState;

use super::cell::CellCtx;
use super::extras;
use super::menus;
use super::util::{GUTTER_ID, GUTTER_WIDTH, column_id, column_title, grid_by_key, grid_mut};
use super::{editing, util};

const MIN_COLUMN_WIDTH: f32 = 64.0;
const MAX_COLUMN_WIDTH: f32 = 600.0;
const DEFAULT_COLUMN_WIDTH: f32 = 170.0;

/// The grid for one retained table state.
pub fn data_grid(app: &CellarApp, grid: &TableGridState) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    if grid.columns.is_empty() && grid.rows.is_empty() {
        return col()
            .key("data-grid")
            .grow(1.0)
            .min_h(0.0)
            .center()
            .fill(p.bg)
            .child(
                text(if grid.loading {
                    "Loading…"
                } else {
                    "No rows"
                })
                .font(k.ty.ui)
                .color(p.fg_muted),
            );
    }
    let key = util::grid_key(app, grid);
    let pending = grid
        .grid
        .as_ref()
        .map(|editable| editable.display_values())
        .unwrap_or_default();
    let inserted = grid
        .grid
        .as_ref()
        .map(|editable| editable.inserted_rows())
        .unwrap_or_default()
        .into_iter()
        .collect::<BTreeSet<usize>>();
    let deleted = grid
        .grid
        .as_ref()
        .map(|editable| editable.deleted_rows())
        .unwrap_or_default()
        .into_iter()
        .collect::<BTreeSet<usize>>();
    let foreign_keys = grid
        .grid
        .as_ref()
        .map(|editable| util::foreign_key_columns(editable, grid))
        .unwrap_or_default();
    let foreign_key_unavailable = grid
        .grid
        .as_ref()
        .map(|editable| util::foreign_key_unavailable_columns(editable, grid))
        .unwrap_or_default();
    let editable = grid
        .grid
        .as_ref()
        .is_some_and(|editable| editable.can_edit());
    let null_display = app.preferences.grid.null_display.clone();
    let stripe = app.preferences.grid.stripe_rows;
    let frozen_data = extras::get(&key, |extras| extras.frozen, 0);
    let frozen =
        (1 + frozen_data.min(grid.columns.len().saturating_sub(1))).min(grid.columns.len().max(1));
    let column_count = grid.columns.len();

    let state_key = key.clone();
    let get_key = key.clone();
    let mut table = Table::new(
        move |s: &CellarApp| {
            &grid_by_key(s, &get_key)
                .expect("the grid's table state is registered while it renders")
                .table as &TableState
        },
        {
            let get_key = key.clone();
            move |s: &mut CellarApp| {
                let grid = grid_mut(s, &get_key)
                    .expect("the grid's table state is registered while it renders");
                &mut grid.table
            }
        },
        move |s: &CellarApp| grid_by_key(s, &state_key).map_or(0, |grid| grid.rows.len()),
        |_: &CellarApp, row| Cow::Owned(util::row_id(row)),
    )
    .scroll_wide(true)
    .virtual_columns(true)
    .frozen_columns(frozen)
    .scroll_bar(true)
    .virtual_overscan(0.75, 0.5)
    .style(table_style(app));

    // The row-number gutter is a normal first column so it freezes, sizes, and
    // scrolls with the table's own layout.
    table = table.column(
        TableColumn::new(GUTTER_ID, "#")
            .width(GUTTER_WIDTH)
            .resizable(false),
    );
    for (index, column) in grid.columns.iter().enumerate() {
        let (primary_key, foreign_key) = grid
            .grid
            .as_ref()
            .map(|editable| editable.column_flags(&column.name))
            .unwrap_or_default();
        let pinned = index < frozen_data;
        let id = column_id(index);
        let width = grid
            .table
            .column_width(&id)
            .unwrap_or(DEFAULT_COLUMN_WIDTH)
            .clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH);
        let mut spec = TableColumn::new(
            id,
            column_title(
                &column.data_type,
                &column.name,
                primary_key,
                foreign_key,
                pinned,
            ),
        )
        .width(width)
        .min(MIN_COLUMN_WIDTH)
        .max(MAX_COLUMN_WIDTH)
        .resizable(true);
        if editable {
            spec = spec.sortable();
        }
        table = table.column(spec);
    }

    let cell_key = key.clone();
    let cell_pending = pending.clone();
    let cell_inserted = inserted.clone();
    let cell_deleted = deleted.clone();
    let cell_fks = foreign_keys.clone();
    let cell_fk_unavailable = foreign_key_unavailable.clone();
    let cell_null_display = null_display.clone();
    table = table.cell(move |s: &CellarApp, row, column| {
        let Some(grid) = grid_by_key(s, &cell_key) else {
            return rune_kit::Cell::text("");
        };
        if column == GUTTER_ID {
            return super::cell::gutter_cell(grid, &s.theme.palette, row);
        }
        let Some(index) = util::column_index(column) else {
            return rune_kit::Cell::text("");
        };
        let ctx = CellCtx {
            app: s,
            key: &cell_key,
            grid,
            pending: &cell_pending,
            inserted: &cell_inserted,
            deleted: &cell_deleted,
            foreign_keys: &cell_fks,
            foreign_key_unavailable: &cell_fk_unavailable,
            editable,
            null_display: &cell_null_display,
            stripe,
        };
        ctx.cell(row, index)
    });

    let row_key = key.clone();
    let row_inserted = inserted.clone();
    let row_deleted = deleted.clone();
    table = table.row(move |s: &CellarApp, row, element| {
        let Some(grid) = grid_by_key(s, &row_key) else {
            return element;
        };
        let p = &s.theme.palette;
        let selected = grid.selected_rows.contains(&row);
        let background = if selected {
            p.accent_soft
        } else {
            match row_background(stripe, row) {
                cellar_app_core::grid::ColorToken::PanelMuted => p.panel_muted,
                _ => p.panel,
            }
        };
        let inserted_row = row_inserted.contains(&row);
        let deleted_row = row_deleted.contains(&row);
        let tint = if deleted_row {
            p.delete_soft
        } else if inserted_row {
            p.insert_soft
        } else {
            background
        };
        let row_selector = row_key.clone();
        let row_menu = row_key.clone();
        element
            .fill(tint)
            .on_press_tx(move |app: &mut CellarApp, tx: &mut Tx| {
                let mods = tx.mods();
                editing::select_row(app, &row_selector, row, mods.cmd, mods.shift);
                tx.focus(row_selector.clone(), false);
            })
            .on_secondary_press(move |app: &mut CellarApp, press, _tx| {
                let already = grid_by_key(app, &row_menu)
                    .is_some_and(|grid| grid.selected_rows.contains(&row));
                if !already {
                    editing::select_row(app, &row_menu, row, false, false);
                }
                extras::with(&row_menu, |extras| {
                    extras.row_menu = Some((row, press));
                });
            })
    });

    let sort_key = key.clone();
    table = table.on_sort(move |s: &mut CellarApp, column, direction, _tx| {
        let Some(index) = util::column_index(column) else {
            return;
        };
        let Some(tab_id) = util::tab_id_of(&sort_key) else {
            return;
        };
        let direction = match direction {
            SortDir::Ascending => SortDirection::Asc,
            SortDir::Descending => SortDirection::Desc,
        };
        let Some(grid) = super::util::grid_mut(s, &sort_key) else {
            return;
        };
        if grid.grid.is_none() {
            return;
        }
        let Some(meta) = grid.columns.get(index) else {
            return;
        };
        grid.sort = Some(cellar_core::query::TableSortClause {
            column: meta.name.clone(),
            direction,
        });
        if grid
            .grid
            .as_ref()
            .is_some_and(|editable| editable.pending_count() > 0)
        {
            return;
        }
        s.spawn_table_page_at(tab_id, Some(0));
    });

    let header_key = key.clone();
    table = table.on_header_secondary_press(move |_s: &mut CellarApp, column, press, _tx| {
        extras::with(&header_key, |extras| {
            extras.header_menu = Some((column.to_owned(), press));
        });
    });

    let fit_key = key.clone();
    table = table.on_column_fit(move |s: &mut CellarApp, column, _tx| {
        menus::fit_column(s, &fit_key, column);
    });

    // A header drag reorders the columns; a move across the frozen prefix
    // releases the freeze so the pinned columns stay a true leading prefix.
    let reorder_key = key.clone();
    table = table.on_reorder(move |_s: &mut CellarApp, from, to, _tx| {
        extras::with(&reorder_key, |extras| {
            if extras.frozen > 0 && (from < extras.frozen || to < extras.frozen) {
                extras.frozen = 0;
            }
        });
    });

    let body = col()
        .key(format!("{key}-table-wrap"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(table.build(app, k).w_full().h_full().min_h(0.0));

    let keyboard_key = key.clone();
    let body = body.on_key(move |s: &mut CellarApp, event: &KeyEvent, tx: &mut Tx| {
        editing::handle_key(s, &keyboard_key, event, tx)
    });

    let mut layers = extras::take_layers(&key);
    menus::context_menu(app, &key, p, k, &mut layers);

    col()
        .key("data-grid")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .child(
            col()
                .key("data-grid-header")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(if layers.is_empty() {
                    body
                } else {
                    rune_kit::root(body, layers)
                })
                .children((column_count == 0).then(el)),
        )
}

/// The theme's table metrics.
fn table_style(app: &CellarApp) -> TableStyle {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let mut style = TableStyle::from_kit(k);
    style.row_height = p.row_height;
    style.header_height = p.px(26.);
    style.cell_pad = 0.0;
    style.font = rune::TextStyle::new(p.px(12.), 400.).mono();
    style.mono = style.font;
    style.header_font = rune::TextStyle::new(p.px(11.5), 500.);
    style.text = p.fg;
    style.muted = p.fg_muted;
    style.header_text = p.fg_secondary;
    style.rule = p.grid_line;
    style.selected = p.accent_soft;
    style.stripe = p.panel_muted;
    style
}

/// Fits every column to its loaded content (the toolbar's auto-fit-all).
pub fn fit_all_columns(app: &mut CellarApp, key: &str) {
    let Some(grid) = super::util::grid_by_key(app, key) else {
        return;
    };
    let result = grid.to_result();
    let widths = cellar_app_core::grid::widths::content_column_widths(&result);
    let Some(grid) = super::util::grid_mut(app, key) else {
        return;
    };
    for (index, width) in widths.into_iter().enumerate() {
        grid.table.set_column_width(column_id(index), width);
    }
}

/// Fits one column and records it as a user width.
pub fn fit_column(app: &mut CellarApp, key: &str, column: usize) {
    menus::fit_column(app, key, &column_id(column));
}
