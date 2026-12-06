//! The table workspace: the filter bar, the data grid, and the paging footer.
//!
//! Rendering is bounded: [`view`] mounts only the visible rows and, through
//! [`bands`], only the visible column band, so a 10,000-row × 500-column result
//! never materialises elements. The editable model, selection, and pending edits
//! live in [`crate::state::workspace_ui::TableGridState`].

mod bands;
mod cell;
mod date_picker;
mod editing;
mod export;
mod extras;
mod filter_bar;
mod filter_menus;
mod footer;
mod foreign_key;
mod header;
mod menus;
mod rich;
mod util;
mod view;
mod widths;

use rune::{Cx, El, TextStyle, col, row, text};

pub use view::{data_grid as render_data_grid, fit_all_columns, fit_column};

use crate::state::CellarApp;
use crate::state::workspace_ui::TableGridState;
use crate::theme::CellarPalette;

/// A table tab's full workspace: the filter bar, the grid, and the footer.
pub fn render_table_workspace(
    app: &CellarApp,
    tab_id: &str,
    _cx: &mut Cx<CellarApp>,
    layer: &mut Vec<El>,
) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let Some(grid) = app.table_grids.get(tab_id) else {
        return col()
            .key("table-missing")
            .grow(1.0)
            .center()
            .fill(p.panel)
            .child(
                text("This table has not loaded yet")
                    .font(k.ty.ui)
                    .color(p.fg_muted),
            );
    };
    let numeric_id = tab_id.parse::<u64>().unwrap_or(0);

    status_overlays(app, grid, p, layer);

    // The GPUI workspace was exactly this: the filter bar, the grid, and the
    // footer. No second toolbar.
    col()
        .key("table-workspace")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .fill(p.panel)
        .child(filter_bar::filter_bar(
            app, grid, tab_id, numeric_id, p, layer,
        ))
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .child(render_data_grid(app, grid)),
        )
        .child(footer::table_footer(app, tab_id, numeric_id, p, layer))
}

/// Load and error overlays the grid owns.
fn status_overlays(app: &CellarApp, grid: &TableGridState, p: &CellarPalette, layer: &mut Vec<El>) {
    let k = &app.theme.kit;
    if grid.loading {
        layer.push(
            row()
                .key("grid-loading")
                .absolute(p.px(320.), p.px(56.))
                .px(p.px(8.))
                .py(p.px(3.))
                .radius(p.px(4.))
                .fill(p.accent_soft)
                .child(text("Loading…").font(k.ty.small).color(p.accent)),
        );
    }
    if let Some(error) = grid.error.as_ref() {
        layer.push(
            row()
                .key("grid-error")
                .absolute(p.px(320.), p.px(56.))
                .px(p.px(8.))
                .py(p.px(3.))
                .radius(p.px(4.))
                .fill(p.delete_soft)
                .child(
                    text(error.clone())
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.prod),
                ),
        );
    }
}
