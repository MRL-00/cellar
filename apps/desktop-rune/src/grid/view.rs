//! The data grid: a hand-built header bar over a vertically virtualised row
//! list, both inside one two-axis scroller so the header sticks to the top and
//! scrolls sideways with the rows.
//!
//! Rendering is bounded on both axes: [`El::virtual_rows`] mounts only the rows
//! near the viewport, and [`bands`] mounts only the columns near the horizontal
//! scroll position, so a 10,000-row × 500-column result costs what the visible
//! thirty rows and dozen columns cost. The scroll observer rebuilds the band
//! only when the viewport leaves it, so small scrolls stay commit-free.

use std::borrow::Cow;
use std::collections::BTreeSet;

use cellar_app_core::grid::row_format::row_background;
use rune::{El, GrowthSpec, KeyEvent, TextStyle, Tx, col, el, row, text};
use rune_kit::{ScrollBar, ScrollBarStyle};

use crate::state::CellarApp;
use crate::state::workspace_ui::TableGridState;

use super::bands::{self, Band};
use super::cell::CellCtx;
use super::extras;
use super::header;
use super::menus;
use super::util::{column_id, grid_by_key, grid_key, row_id};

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
            .fill(p.panel)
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
    let key = grid_key(app, grid);
    let band = bands::band(app, grid, &key);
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
        .map(|editable| super::util::foreign_key_columns(editable, grid))
        .unwrap_or_default();
    let foreign_key_unavailable = grid
        .grid
        .as_ref()
        .map(|editable| super::util::foreign_key_unavailable_columns(editable, grid))
        .unwrap_or_default();
    let editable = grid
        .grid
        .as_ref()
        .is_some_and(|editable| editable.can_edit());
    let null_display = app.preferences.grid.null_display.clone();
    let stripe = app.preferences.grid.stripe_rows;
    let row_count = grid.rows.len();
    let total = band.total;

    let header_el = header::header(grid, &key, &band, p);

    let rows_key = key.clone();
    let rows_band = band.clone();
    let rows = col()
        .key(format!("{key}-rows"))
        .w(total)
        .growth(GrowthSpec::default())
        .virtual_rows(
            row_count,
            p.row_height,
            |_app: &CellarApp, index| Cow::Owned(row_id(index)),
            move |app: &CellarApp, index| {
                let Some(grid) = grid_by_key(app, &rows_key) else {
                    return el();
                };
                let ctx = CellCtx {
                    app,
                    key: &rows_key,
                    grid,
                    pending: &pending,
                    inserted: &inserted,
                    deleted: &deleted,
                    foreign_keys: &foreign_keys,
                    foreign_key_unavailable: &foreign_key_unavailable,
                    editable,
                    null_display: &null_display,
                    stripe,
                };
                build_row(&ctx, &rows_band, index)
            },
        );

    let observe_key = key.clone();
    let content = col()
        .key(format!("{key}-content"))
        .w(total)
        .on_layout_tx(move |_app: &mut CellarApp, rect: [f32; 4], tx: &mut Tx| {
            let (viewport_x, viewport_w) = extras::get(
                &observe_key,
                |extras| (extras.viewport_x, extras.viewport_w),
                (0.0, 0.0),
            );
            if viewport_w <= 0.0 {
                tx.live_only();
                return;
            }
            let scroll_x = (viewport_x - rect[0]).max(0.0);
            let covers = extras::get(
                &observe_key,
                |extras| {
                    extras
                        .mounted
                        .is_some_and(|mounted| mounted.covers(scroll_x, viewport_w))
                },
                true,
            );
            if covers {
                tx.live_only();
            } else {
                extras::with(&observe_key, |extras| extras.anchor_x = scroll_x);
                tx.instant();
            }
        })
        .child(header_el)
        .child(rows);

    let width_key = key.clone();
    let grid_key = key.clone();
    let viewport = col()
        .key(key.clone())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .scroll_xy()
        .focusable(true)
        .on_layout_tx(move |_app: &mut CellarApp, rect: [f32; 4], tx: &mut Tx| {
            let changed = extras::with(&width_key, |extras| {
                let changed = (extras.viewport_w - rect[2]).abs() > 0.5
                    || (extras.viewport_x - rect[0]).abs() > 0.5;
                extras.viewport_x = rect[0];
                extras.viewport_w = rect[2];
                changed
            });
            if changed {
                tx.instant();
            } else {
                tx.live_only();
            }
        })
        .child(content)
        .scroll_bars_xy_styled(
            ScrollBarStyle::from_kit(k).width(p.px(8.)),
            ScrollBarStyle::from_kit(k).horizontal().width(p.px(8.)),
        );

    let mut layers = extras::take_layers(&key);
    menus::context_menu(app, &key, p, k, &mut layers);

    let body = col()
        .key("data-grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .fill(p.panel)
        .font(TextStyle::new(p.px(12.), 400.).mono())
        .on_key(move |app: &mut CellarApp, event: &KeyEvent, tx: &mut Tx| {
            super::editing::handle_key(app, &grid_key, event, tx)
        })
        .child(viewport);
    if layers.is_empty() {
        body
    } else {
        rune_kit::root(body, layers)
    }
}

/// One row: the pinned gutter, the mounted column band, and filler spacers.
fn build_row(ctx: &CellCtx<'_>, band: &Band, index: usize) -> El {
    let p = ctx.palette();
    let row_back = if ctx.grid.selected_rows.contains(&index) {
        p.accent_soft
    } else {
        match row_background(ctx.stripe, index) {
            cellar_app_core::grid::ColorToken::PanelMuted => p.panel_muted,
            _ => p.panel,
        }
    };
    let tint = if ctx.deleted.contains(&index) {
        p.delete_soft
    } else if ctx.inserted.contains(&index) {
        p.insert_soft
    } else {
        row_back
    };
    let mut cells = row()
        .key(row_id(index))
        .w(band.total)
        .h(p.row_height)
        .shrink()
        .items_center()
        .fill(tint)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_divider);
    for logical in 0..band.pinned {
        cells = cells.child(row_cell(ctx, band, logical, index).sticky_left(band.offset(logical)));
    }
    if band.lead_w > 0.0 {
        cells = cells.child(super::header::filler(band.lead_w));
    }
    for logical in band.start..band.end {
        if logical < band.pinned {
            continue;
        }
        cells = cells.child(row_cell(ctx, band, logical, index));
    }
    if band.tail_w > 0.0 {
        cells = cells.child(super::header::filler(band.tail_w));
    }

    let press_key = ctx.key.to_owned();
    let menu_key = ctx.key.to_owned();
    cells
        .on_press_tx(move |app: &mut CellarApp, tx: &mut Tx| {
            let mods = tx.mods();
            super::editing::select_row(app, &press_key, index, mods.cmd, mods.shift);
            tx.focus(press_key.clone(), false);
        })
        .on_secondary_press(move |app: &mut CellarApp, press, _tx| {
            let already =
                grid_by_key(app, &menu_key).is_some_and(|grid| grid.selected_rows.contains(&index));
            if !already {
                super::editing::select_row(app, &menu_key, index, false, false);
            }
            extras::with(&menu_key, |extras| {
                extras.row_menu = Some((index, press));
            });
        })
}

/// One mounted cell: the row-number gutter at logical index 0, else the column.
fn row_cell(ctx: &CellCtx<'_>, band: &Band, logical: usize, index: usize) -> El {
    let p = ctx.palette();
    match band.column(logical) {
        None => super::cell::gutter_cell(ctx.grid, p, index),
        Some(column) => ctx.render(index, column).w(band.width(logical)),
    }
}

/// Fits every column to its loaded content (the header menu's auto-fit-all).
pub fn fit_all_columns(app: &mut CellarApp, key: &str) {
    let Some(grid) = grid_by_key(app, key) else {
        return;
    };
    let result = grid.to_result();
    let widths = cellar_app_core::grid::widths::content_column_widths(&result);
    let Some(grid) = super::util::grid_mut(app, key) else {
        return;
    };
    for (index, width) in widths.into_iter().enumerate() {
        grid.table
            .set_column_width(column_id(index), width.clamp(64.0, 600.0));
    }
}

/// Fits one column and records it as a user width.
pub fn fit_column(app: &mut CellarApp, key: &str, column: usize) {
    menus::fit_column(app, key, &column_id(column));
}
