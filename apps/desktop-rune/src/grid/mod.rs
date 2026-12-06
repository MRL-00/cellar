//! The table workspace: toolbar, filter bar, data grid, and paging footer.
//!
//! Rendering is bounded: `rune_kit::Table` mounts only the visible rows and,
//! with `scroll_wide` + `virtual_columns`, only the visible column band, so a
//! 10,000-row × 500-column result never materialises elements. The editable
//! model, selection, and pending edits live in
//! [`crate::state::workspace_ui::TableGridState`].

mod cell;
mod date_picker;
mod editing;
mod export;
mod extras;
mod filter_bar;
mod filter_menus;
mod footer;
mod foreign_key;
mod menus;
mod rich;
mod util;
mod view;

use cellar_core::query::SortDirection;
use rune::{Cx, El, TextStyle, col, el, icon, row, text};

pub use view::{data_grid as render_data_grid, fit_all_columns, fit_column};

use crate::assets::{FILTER, REFRESH, SORT_ASC, SORT_DESC};
use crate::state::CellarApp;
use crate::state::workspace_ui::tab_key;
use crate::theme::CellarPalette;
use crate::widgets;

/// A table tab's full workspace.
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
            .fill(p.bg)
            .child(
                text("This table has not loaded yet")
                    .font(k.ty.ui)
                    .color(p.fg_muted),
            );
    };
    let table_name = app
        .model
        .active_tab()
        .map(|tab| tab.title.clone())
        .unwrap_or_default();
    let numeric_id = tab_id.parse::<u64>().unwrap_or(0);
    let pending = grid
        .grid
        .as_ref()
        .map_or(0, |editable| editable.pending_count());

    status_overlays(app, grid, p, layer);

    col()
        .key("table-workspace")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .fill(p.bg)
        .child(table_toolbar(
            app,
            grid,
            numeric_id,
            &table_name,
            pending,
            p,
        ))
        .child(widgets::divider(p))
        .child(filter_bar::filter_bar(
            app, grid, tab_id, numeric_id, p, layer,
        ))
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .child(render_data_grid(app, grid)),
        )
        .child(widgets::divider(p))
        .child(footer::table_footer(app, tab_id, numeric_id, p))
}

fn table_toolbar(
    app: &CellarApp,
    grid: &crate::state::workspace_ui::TableGridState,
    tab_id: u64,
    table_name: &str,
    pending: usize,
    p: &CellarPalette,
) -> El {
    let sort_label = grid
        .sort
        .as_ref()
        .map(|sort| {
            format!(
                "{} {}",
                sort.column,
                match sort.direction {
                    SortDirection::Asc => "↑",
                    SortDirection::Desc => "↓",
                }
            )
        })
        .unwrap_or_else(|| "Sort".into());
    let filter_count = grid.filters.len();
    let editable = grid
        .grid
        .as_ref()
        .is_some_and(|editable| editable.can_edit());
    row()
        .key("table-toolbar")
        .w_full()
        .h(p.row_height)
        .items_center()
        .px(p.px(8.))
        .gap(p.px(6.))
        .fill(p.panel)
        .child(
            row()
                .key("table-toolbar-title")
                .items_center()
                .gap(p.px(6.))
                .child(
                    text(table_name.to_owned())
                        .font(app.theme.kit.ty.small_medium)
                        .color(p.fg),
                )
                .child(
                    text(if editable { "editable" } else { "read-only" })
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.fg_muted),
                ),
        )
        .child(el().grow(1.0))
        .child(toolbar_toggle(
            "table-sort",
            if matches!(
                grid.sort.as_ref().map(|sort| sort.direction),
                Some(SortDirection::Desc)
            ) {
                &SORT_DESC
            } else {
                &SORT_ASC
            },
            &sort_label,
            grid.sort.is_some(),
            p,
            move |app: &mut CellarApp| {
                if let Some(grid) = app.table_grids.get_mut(&tab_key(tab_id)) {
                    grid.sort_column_menu_open = !grid.sort_column_menu_open;
                    grid.filter_column_menu_open = false;
                    grid.quick_column_menu_open = false;
                    grid.preset_menu_open = false;
                }
            },
        ))
        .child(toolbar_toggle(
            "table-filter",
            &FILTER,
            &format!("Filter ({filter_count})"),
            grid.filter_composing || filter_count > 0,
            p,
            move |app: &mut CellarApp| {
                if let Some(grid) = app.table_grids.get_mut(&tab_key(tab_id)) {
                    grid.filter_composing = !grid.filter_composing;
                    grid.sort_column_menu_open = false;
                    grid.quick_column_menu_open = false;
                    grid.preset_menu_open = false;
                }
            },
        ))
        .child(toolbar_toggle(
            "table-refresh",
            &REFRESH,
            "Refresh",
            false,
            p,
            move |app: &mut CellarApp| app.spawn_reload_table(tab_id),
        ))
        .children((pending > 0).then(|| {
            row()
                .key("table-pending")
                .h(p.px(18.))
                .px(p.px(6.))
                .center()
                .gap(p.px(4.))
                .radius(p.px(4.))
                .fill(p.update_soft)
                .on_press(move |app: &mut CellarApp| app.build_commit_preview(tab_id))
                .child(
                    text(format!("{pending} pending"))
                        .font(TextStyle::new(p.px(11.), 500.))
                        .color(p.warn),
                )
                .child(
                    text("Review")
                        .font(TextStyle::new(p.px(11.), 500.))
                        .color(p.fg),
                )
        }))
}

fn toolbar_toggle(
    key: &'static str,
    glyph: &'static rune::Icon,
    label: &str,
    active: bool,
    p: &CellarPalette,
    on_press: impl Fn(&mut CellarApp) + 'static,
) -> El {
    row()
        .key(key)
        .h(p.px(20.))
        .px(p.px(6.))
        .items_center()
        .gap(p.px(4.))
        .radius(p.px(4.))
        .fill(if active { p.accent_soft } else { p.panel })
        .hover_fill(p.menu_hover)
        .on_press(on_press)
        .child(
            icon(glyph, p.px(11.))
                .color(if active { p.accent } else { p.fg_muted })
                .a11y_hidden(),
        )
        .child(
            text(label.to_owned())
                .font(TextStyle::new(p.px(11.), 400.))
                .color(if active { p.fg } else { p.fg_secondary }),
        )
}

/// Load and error overlays the grid owns.
fn status_overlays(
    app: &CellarApp,
    grid: &crate::state::workspace_ui::TableGridState,
    p: &CellarPalette,
    layer: &mut Vec<El>,
) {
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
                .child(text(error.clone()).font(k.ty.small).color(p.prod)),
        );
    }
}
