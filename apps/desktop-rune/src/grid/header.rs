//! The grid's header bar: a gutter corner, then one cell per mounted column with
//! its engine-native type icon, name, type, sort mark, resize edge, and the rule
//! that separates it from the rows.

use rune::{Color, Cursor, El, Phase, TextStyle, el, icon, row, text};
use rune_kit::SortDir;

use crate::assets::{SORT_ASC, SORT_DESC, TYPE_HASH};
use crate::state::workspace_ui::TableGridState;
use crate::theme::CellarPalette;

use super::bands::{Band, DEFAULT_COLUMN_WIDTH, MAX_COLUMN_WIDTH, MIN_COLUMN_WIDTH};
use super::cell::token_color;
use super::extras;
use super::util::{GUTTER_WIDTH, column_id, column_type_icon, grid_by_key, grid_mut};

/// The header bar's height, matching the GPUI grid's 26 pt band.
pub fn header_height(p: &CellarPalette) -> f32 {
    p.px(26.)
}

/// The whole header bar for the mounted band.
pub fn header(grid: &TableGridState, key: &str, band: &Band, p: &CellarPalette) -> El {
    let mut bar = row()
        .key("data-grid-header")
        .w(band.total)
        .h(header_height(p))
        .shrink()
        .items_center()
        .fill(p.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.grid_line)
        .sticky_top(0.0);
    for logical in 0..band.pinned {
        bar = bar.child(cell(grid, key, band, logical, p).sticky_left(band.offset(logical)));
    }
    if band.lead_w > 0.0 {
        bar = bar.child(filler(band.lead_w));
    }
    for logical in band.start..band.end {
        if logical < band.pinned {
            continue;
        }
        bar = bar.child(cell(grid, key, band, logical, p));
    }
    if band.tail_w > 0.0 {
        bar = bar.child(filler(band.tail_w));
    }
    bar
}

/// One mounted header cell: the row-number corner at logical index 0, else the
/// column's own header.
fn cell(grid: &TableGridState, key: &str, band: &Band, logical: usize, p: &CellarPalette) -> El {
    let Some(index) = band.column(logical) else {
        return gutter_header(p);
    };
    let Some(meta) = grid.columns.get(index) else {
        return filler(band.width(logical));
    };
    let (primary_key, foreign_key) = grid
        .grid
        .as_ref()
        .map(|editable| editable.column_flags(&meta.name))
        .unwrap_or_default();
    column_cell(
        key,
        band,
        logical,
        index,
        &meta.name,
        &meta.data_type,
        primary_key,
        foreign_key,
        sort_mark(grid, index),
        p,
    )
}

/// The row-number corner: a hash mark over a panel fill with the gutter's right
/// rule.
fn gutter_header(p: &CellarPalette) -> El {
    row()
        .key("data-grid-gutter-header")
        .w(GUTTER_WIDTH)
        .h_full()
        .shrink()
        .center()
        .fill(p.panel)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.grid_line)
        .child(icon(&TYPE_HASH, p.px(9.)).color(p.fg_muted).a11y_hidden())
}

#[allow(clippy::too_many_arguments)]
fn column_cell(
    key: &str,
    band: &Band,
    logical: usize,
    index: usize,
    name: &str,
    data_type: &str,
    primary_key: bool,
    foreign_key: bool,
    sorted: Option<SortDir>,
    p: &CellarPalette,
) -> El {
    let width = band.width(logical);
    let (glyph, token) = column_type_icon(data_type, primary_key, foreign_key);
    let tint = if sorted.is_some() {
        // The sorted column's GTK-style accent wash, as GPUI tinted it.
        crate::theme::opaque_over(
            p.panel,
            Color {
                a: 0.06,
                ..p.accent
            },
        )
    } else {
        p.panel
    };
    let id = column_id(index);
    let resize_key = key.to_owned();
    let sort_key = key.to_owned();
    let menu_key = key.to_owned();
    row()
        .key(format!("{key}-header-{index}"))
        .w(width)
        .h_full()
        .shrink()
        .items_center()
        .gap(p.px(6.))
        .px(p.px(8.))
        .clip_soft(0.0)
        .border_sides([0.0, 0.0, 0.0, 1.0], p.grid_line)
        .fill(tint)
        .cursor(Cursor::Pointer)
        .child(
            icon(glyph, p.px(10.))
                .color(token_color(token, p))
                .a11y_hidden(),
        )
        .child(
            text(name.to_owned())
                .font(TextStyle::new(p.px(11.5), 500.))
                .color(p.fg)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(el().grow(1.0))
        .child(
            text(data_type.to_lowercase())
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.fg_muted)
                .truncate()
                .shrink(),
        )
        .child(
            icon(
                if sorted == Some(SortDir::Descending) {
                    &SORT_DESC
                } else {
                    &SORT_ASC
                },
                p.px(10.),
            )
            .color(if sorted.is_some() {
                p.accent
            } else {
                p.fg_muted
            })
            .opacity(if sorted.is_some() { 1.0 } else { 0.35 })
            .a11y_hidden(),
        )
        .child(resize_handle(&resize_key, &id, p))
        .on_press_tx(move |app: &mut crate::state::CellarApp, _tx| {
            super::menus::toggle_sort(app, &sort_key, index);
        })
        .on_secondary_press(move |app: &mut crate::state::CellarApp, press, _tx| {
            let _ = app;
            extras::with(&menu_key, |extras| {
                extras.header_menu = Some((id.clone(), press));
            });
        })
}

/// The sort a column shows in the header, read from the retained table state.
fn sort_mark(grid: &TableGridState, index: usize) -> Option<SortDir> {
    let id = column_id(index);
    grid.table
        .sort()
        .filter(|(sorted, _)| *sorted == id)
        .map(|(_, direction)| direction)
}

/// The 6 pt drag strip on a header's right edge: a drag widens the column, a
/// double press fits it to its content.
fn resize_handle(key: &str, id: &str, p: &CellarPalette) -> El {
    let drag_key = key.to_owned();
    let drag_id = id.to_owned();
    let fit_key = key.to_owned();
    let fit_id = id.to_owned();
    el().key(format!("{key}-header-resize-{id}"))
        .pin(None, Some(0.0), Some(0.0), None)
        .w(p.px(6.))
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .on_drag(
            move |app: &mut crate::state::CellarApp, drag: &mut rune::Drag, _tx| {
                if drag.phase == Phase::Up {
                    extras::with(&drag_key, |extras| extras.resizing = None);
                    return;
                }
                let captured = extras::get(&drag_key, |extras| extras.resizing.clone(), None);
                let base = match captured {
                    Some((captured_id, width)) if captured_id == drag_id => width,
                    _ => {
                        let width = grid_by_key(app, &drag_key)
                            .and_then(|grid| grid.table.column_width(&drag_id))
                            .unwrap_or(DEFAULT_COLUMN_WIDTH)
                            - drag.dx;
                        extras::with(&drag_key, |extras| {
                            extras.resizing = Some((drag_id.clone(), width));
                        });
                        width
                    }
                };
                let width = (base + drag.dx).clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH);
                if let Some(grid) = grid_mut(app, &drag_key) {
                    grid.table.set_column_width(drag_id.clone(), width);
                }
            },
        )
        .on_double_press_tx(move |app: &mut crate::state::CellarApp, _tx| {
            super::menus::fit_column(app, &fit_key, &fit_id);
        })
        .child(el().w(1.0).h_full().fill(p.grid_line).a11y_hidden())
        .a11y_hidden()
}

/// A fixed-width filler standing in for columns outside the mounted band.
pub fn filler(width: f32) -> El {
    el().w(width).h_full().shrink().a11y_hidden()
}
