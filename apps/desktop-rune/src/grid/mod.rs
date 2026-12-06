//! The table workspace: toolbar, filter bar, data grid, and paging footer.
//!
//! Rendering is bounded: only a capped window of rows is mounted, so a 10,000-row
//! result never materialises elements. The editable model, selection, and pending
//! edits live in [`crate::state::workspace_ui::TableGridState`].

use rune::{Cx, El, TextStyle, col, el, icon, row, text};
use rune_kit::Kit;

use crate::assets::{CHEVRON_LEFT, CHEVRON_RIGHT, FILTER, GRID_SEARCH, REFRESH, SORT_ASC};
use crate::state::CellarApp;
use crate::state::workspace_ui::{TableGridState, tab_key};
use crate::theme::CellarPalette;
use crate::widgets;

/// Rows mounted per frame. Beyond this the grid pages; it never grows without bound.
pub const MAX_RENDERED_ROWS: usize = 200;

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
        .child(filter_bar(app, grid, numeric_id, p))
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .child(render_data_grid(app, grid)),
        )
        .child(widgets::divider(p))
        .child(table_footer(app, grid, numeric_id, p))
        .children(grid_status(app, grid, numeric_id, p, layer, k))
}

fn table_toolbar(
    app: &CellarApp,
    grid: &TableGridState,
    tab_id: u64,
    table_name: &str,
    pending: usize,
    p: &CellarPalette,
) -> El {
    let k = &app.theme.kit;
    let _ = k;
    let sort_label = grid
        .sort
        .as_ref()
        .map(|sort| {
            format!(
                "{} {}",
                sort.column,
                match sort.direction {
                    cellar_core::query::SortDirection::Asc => "↑",
                    cellar_core::query::SortDirection::Desc => "↓",
                }
            )
        })
        .unwrap_or_else(|| "Sort".into());
    let filter_count = grid.filters.len();
    row()
        .key("table-toolbar")
        .w_full()
        .h(p.row_height)
        .items_center()
        .px(p.px(8.))
        .gap(p.px(6.))
        .fill(p.panel)
        .child(
            text(table_name)
                .font(app.theme.kit.ty.small_medium)
                .color(p.fg),
        )
        .child(el().grow(1.0))
        .child(toolbar_toggle(
            "table-sort",
            &SORT_ASC,
            &sort_label,
            grid.sort.is_some(),
            p,
            move |app: &mut CellarApp| {
                if let Some(grid) = app.table_grids.get_mut(&tab_key(tab_id)) {
                    grid.sort_menu_open = !grid.sort_menu_open;
                    grid.filter_menu_open = false;
                }
            },
        ))
        .child(toolbar_toggle(
            "table-filter",
            &FILTER,
            &format!("Filter ({filter_count})"),
            filter_count > 0,
            p,
            move |app: &mut CellarApp| {
                if let Some(grid) = app.table_grids.get_mut(&tab_key(tab_id)) {
                    grid.filter_composing = !grid.filter_composing;
                    grid.filter_menu_open = grid.filter_composing;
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

fn filter_bar(app: &CellarApp, grid: &TableGridState, tab_id: u64, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    row()
        .key("table-filter-bar")
        .w_full()
        .h(p.px(28.))
        .items_center()
        .px(p.px(8.))
        .gap(p.px(6.))
        .fill(p.inset)
        .child(
            icon(&GRID_SEARCH, p.px(11.))
                .color(p.fg_muted)
                .a11y_hidden(),
        )
        .child(
            widgets::compact_input(&grid.quick_filter, "Quick filter", p)
                .on_edit(move |app: &mut CellarApp| &mut app.table_grid_mut(tab_id).quick_filter)
                .on_submit(move |app: &mut CellarApp, _tx| {
                    app.spawn_reload_table(tab_id);
                })
                .build(k)
                .key("table-quick-filter")
                .grow(1.0),
        )
        .child(
            text(format!(
                "{} columns · {} rows",
                grid.columns.len(),
                grid.rows.len()
            ))
            .font(TextStyle::new(p.px(11.), 400.))
            .color(p.fg_muted),
        )
}

/// The grid itself: a bounded, scrollable table of mono cells.
pub fn render_data_grid(app: &CellarApp, grid: &TableGridState) -> El {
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
    let null_display = app.preferences.grid.null_display.clone();
    let mut header = row()
        .key("data-grid-header")
        .w_full()
        .h(p.px(24.))
        .items_center()
        .fill(p.panel_muted)
        .border(1.0, p.border_divider);
    for column in &grid.columns {
        header = header.child(
            row()
                .key(format!("header-{}", column.name))
                .w(p.px(160.))
                .h_full()
                .px(p.px(8.))
                .items_center()
                .border(1.0, p.grid_line)
                .child(
                    text(column.name.clone())
                        .font(TextStyle::new(p.px(11.5), 500.))
                        .color(p.fg_secondary),
                ),
        );
    }

    let mut body = col().key("data-grid-body").w_full();
    for (index, row_values) in grid.rows.iter().take(MAX_RENDERED_ROWS).enumerate() {
        let mut cells = row()
            .key(format!("row-{index}"))
            .w_full()
            .h(p.row_height)
            .items_center()
            .fill(if app.preferences.grid.stripe_rows && index % 2 == 1 {
                p.panel_muted
            } else {
                p.bg
            });
        for (column_index, column) in grid.columns.iter().enumerate() {
            let value = row_values.get(column_index);
            let display = value
                .map(|value| cellar_app_core::grid::row_format::cell_text(value, &null_display))
                .unwrap_or_default();
            let null = matches!(value, Some(cellar_core::value::CellValue::Null) | None);
            cells = cells.child(
                row()
                    .key(format!("cell-{index}-{}", column.name))
                    .w(p.px(160.))
                    .h_full()
                    .px(p.px(8.))
                    .items_center()
                    .border(1.0, p.grid_line)
                    .child(text(display).font(k.ty.mono).color(if null {
                        p.fg_disabled
                    } else {
                        p.fg
                    })),
            );
        }
        body = body.child(cells);
    }
    if grid.rows.len() > MAX_RENDERED_ROWS {
        body = body.child(
            row()
                .w_full()
                .h(p.row_height)
                .px(p.px(8.))
                .items_center()
                .child(
                    text(format!(
                        "{} more rows — page or filter to see them",
                        grid.rows.len() - MAX_RENDERED_ROWS
                    ))
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_muted),
                ),
        );
    }

    col()
        .key("data-grid")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .child(header)
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
}

fn table_footer(app: &CellarApp, grid: &TableGridState, tab_id: u64, p: &CellarPalette) -> El {
    let _ = grid;
    let page = app.model.table_page(tab_id);
    let (offset, limit, total) = page
        .map(|page| (page.offset, page.limit, page.total_rows))
        .unwrap_or((0, 500, None));
    let label = match total {
        Some(total) => format!(
            "rows {}–{} of {total}",
            offset.saturating_add(1),
            offset.saturating_add(limit).min(total as u32)
        ),
        None => format!("rows from {}", offset.saturating_add(1)),
    };
    row()
        .key("table-footer")
        .w_full()
        .h(p.px(24.))
        .items_center()
        .px(p.px(8.))
        .gap(p.px(6.))
        .fill(p.panel)
        .child(
            row()
                .size(p.px(18.), p.px(18.))
                .center()
                .radius(p.px(3.))
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    app.spawn_change_table_page(tab_id, false);
                })
                .child(
                    icon(&CHEVRON_LEFT, p.px(10.))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                ),
        )
        .child(
            row()
                .size(p.px(18.), p.px(18.))
                .center()
                .radius(p.px(3.))
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    app.spawn_change_table_page(tab_id, true);
                })
                .child(
                    icon(&CHEVRON_RIGHT, p.px(10.))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                ),
        )
        .child(
            text(label)
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        )
        .child(el().grow(1.0))
        .children(grid.error.as_ref().map(|error| {
            text(error.clone())
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.prod)
        }))
}

/// Overlays the grid owns (sort/filter menus, cell popovers).
fn grid_status(
    _app: &CellarApp,
    grid: &TableGridState,
    tab_id: u64,
    p: &CellarPalette,
    layer: &mut Vec<El>,
    k: &Kit,
) -> Option<El> {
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
    if !grid.sort_menu_open && !grid.filter_menu_open {
        return None;
    }
    // A minimal, honest menu: the column choices the operators understand.
    let mut menu = col()
        .key("grid-menu")
        .w(p.px(220.))
        .py(p.px(4.))
        .radius(p.px(6.))
        .border(1.0, p.border_strong)
        .fill(p.panel_raised)
        .shadow(4.0, 16.0, p.overlay);
    for (index, column) in grid.columns.iter().enumerate() {
        let name = column.name.clone();
        menu = menu.child(
            row()
                .key(format!("grid-menu-{index}"))
                .h(p.row_height)
                .px(p.px(8.))
                .items_center()
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    if let Some(grid) = app.table_grids.get_mut(&tab_key(tab_id)) {
                        grid.sort = Some(cellar_core::query::TableSortClause {
                            column: name.clone(),
                            direction: cellar_core::query::SortDirection::Asc,
                        });
                        grid.sort_menu_open = false;
                    }
                    app.spawn_reload_table(tab_id);
                })
                .child(text(column.name.clone()).font(k.ty.small).color(p.fg)),
        );
    }
    layer.push(menu.absolute(p.px(160.), p.px(96.)));
    None
}
