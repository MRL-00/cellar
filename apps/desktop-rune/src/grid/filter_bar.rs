//! The 36 pt filter bar: quick filter, active filter chips, the inline filter
//! composer, sort controls, and saved filter presets — the GPUI layout, with
//! every control a visibly bordered field rather than a flat box.

use cellar_app_core::domain::table_helpers::{
    TableFilterState, active_filter_preset, is_text_type, operator_label,
};
use cellar_core::query::{SortDirection, TableFilterClause};
use rune::{Cursor, El, TextEdit, TextStyle, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use crate::assets::{BOOKMARK, CHEVRON_DOWN, CLOSE, FILTER, PLUS, REFRESH, SORT_ASC, SORT_DESC};
use crate::state::CellarApp;
use crate::state::workspace_ui::{TableGridState, tab_key};
use crate::theme::CellarPalette;

use super::filter_menus;
use super::util::column_id;

const BAR_HEIGHT: f32 = 36.0;
const FIELD_HEIGHT: f32 = 24.0;
/// The bar's text size: GPUI set one size for the whole bar and every field.
const BAR_TEXT: f32 = 13.0;
/// The bar's icon size.
const BAR_ICON: f32 = 12.0;

const FILTER_COLUMN_TRIGGER: &str = "filter-column-trigger";
const SORT_COLUMN_TRIGGER: &str = "sort-column-trigger";
const QUICK_COLUMN_TRIGGER: &str = "quick-column-trigger";
const PRESET_TRIGGER: &str = "preset-trigger";

/// The whole bar. Overlays it opens are pushed onto `layer`.
pub fn filter_bar(
    app: &CellarApp,
    grid: &TableGridState,
    key: &str,
    tab_id: u64,
    p: &CellarPalette,
    layer: &mut Vec<El>,
) -> El {
    let k = &app.theme.kit;
    let page = app.model.table_page(tab_id);
    let row_count = page.map_or(grid.rows.len() as u32, |page| page.rows);
    let sort = grid.sort.clone();
    let quick_active = grid.quick_filter_pending || !grid.quick_filter.text.trim().is_empty();
    let total_active = grid.filters.len() + usize::from(quick_active);
    let bar = row()
        .key("table-filter-bar")
        .w_full()
        .h(p.px(BAR_HEIGHT))
        .shrink()
        .items_center()
        .gap(p.px(8.))
        .px(p.px(10.))
        .fill(p.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.grid_line)
        .child(
            row()
                .items_center()
                .gap(p.px(6.))
                .pr(p.px(8.))
                .border_sides([0.0, 1.0, 0.0, 0.0], p.border)
                .child(refresh_button(tab_id, p))
                .child(
                    field(p).w(p.px(180.)).px(p.px(6.)).child(
                        quick_filter_input(grid, tab_id, p)
                            .build(k)
                            .key("table-quick-filter"),
                    ),
                )
                .child(quick_column_control(grid, tab_id, p))
                .children(quick_active.then(|| {
                    row()
                        .key("quick-clear")
                        .center()
                        .size(p.px(FIELD_HEIGHT), p.px(FIELD_HEIGHT))
                        .radius(p.px(4.))
                        .hover_fill(p.menu_hover)
                        .on_press(move |app: &mut CellarApp| {
                            let grid = app.table_grid_mut(tab_id);
                            grid.quick_filter = TextEdit::new("");
                            grid.quick_filter_pending = false;
                            filter_menus::reload_from_start(app, tab_id);
                        })
                        .child(icon(&CLOSE, p.px(BAR_ICON)).color(p.fg_muted).a11y_hidden())
                })),
        )
        .child(
            row()
                .h(p.px(FIELD_HEIGHT))
                .shrink()
                .items_center()
                .gap(p.px(4.))
                .child(icon(&FILTER, p.px(BAR_ICON)).color(p.accent).a11y_hidden())
                .child(
                    text("where")
                        .font(TextStyle::new(p.px(BAR_TEXT), 500.))
                        .color(p.fg_secondary),
                )
                .children((total_active > 0).then(|| {
                    field(p).px(p.px(5.)).child(
                        text(format!("{total_active} active"))
                            .font(TextStyle::new(p.px(BAR_TEXT), 400.))
                            .color(p.fg_muted),
                    )
                })),
        )
        .child(if grid.filter_composing {
            chips(grid, tab_id, p).child(composer(app, grid, tab_id, p, k))
        } else {
            chips(grid, tab_id, p).child(add_chip(tab_id, p))
        })
        .children((grid.filters.len() > 1).then(|| {
            field(p)
                .key("filter-clear")
                .cursor(Cursor::Pointer)
                .hover_fill(p.panel_raised)
                .on_press(move |app: &mut CellarApp| {
                    app.table_grid_mut(tab_id).filters.clear();
                    filter_menus::reload_from_start(app, tab_id);
                })
                .child(
                    text("clear")
                        .font(TextStyle::new(p.px(BAR_TEXT), 400.))
                        .color(p.fg_muted),
                )
        }))
        .child(sort_controls(tab_id, sort, p))
        .child(preset_control(grid, tab_id, p, k))
        .child(
            // The chips' growth pushes this count to the far right, as GPUI's
            // `ml_auto` row count did.
            row()
                .h(p.px(FIELD_HEIGHT))
                .shrink()
                .items_center()
                .gap(p.px(4.))
                .child(
                    text(row_count.to_string())
                        .font(TextStyle::new(p.px(BAR_TEXT), 400.).mono())
                        .color(p.fg),
                )
                .child(
                    text("/")
                        .font(TextStyle::new(p.px(BAR_TEXT), 400.).mono())
                        .color(p.fg_muted),
                )
                .child(
                    text(row_count.to_string())
                        .font(TextStyle::new(p.px(BAR_TEXT), 400.).mono())
                        .color(p.fg_secondary),
                ),
        );

    filter_menus::dropdowns(app, grid, tab_id, key, p, k, layer);
    // No second toolbar row: the inline filter composer sits in the chips area,
    // exactly where GPUI put it.
    bar
}

/// A bordered field: the visible inset box every control in the bar sits in.
fn field(p: &CellarPalette) -> El {
    row()
        .h(p.px(FIELD_HEIGHT))
        .shrink()
        .items_center()
        .radius(p.px(4.))
        .border(1.0, p.border)
        .fill(p.inset)
        .px(p.px(7.))
}

/// A chip: the same field, tinted with the accent while a filter is active.
fn active_field(p: &CellarPalette) -> El {
    field(p)
        .border(1.0, crate::theme::opaque_over(p.inset, p.accent))
        .fill(crate::theme::opaque_over(p.inset, p.accent_soft))
}

/// A plain text field for sitting inside a [`field`] box.
fn bar_input(edit: &TextEdit, placeholder: &'static str, p: &CellarPalette) -> TextInput {
    TextInput::new(edit)
        .plain()
        .placeholder(placeholder)
        .width(None)
        .height(p.px(18.))
        .text_style(TextStyle::new(p.px(BAR_TEXT), 400.))
        .selection_color(p.selection)
}

fn quick_filter_input(grid: &TableGridState, tab_id: u64, p: &CellarPalette) -> TextInput {
    bar_input(&grid.quick_filter, "Quick filter (id or text)…", p)
        .on_edit(move |app: &mut CellarApp| &mut app.table_grid_mut(tab_id).quick_filter)
        .on_submit(move |app: &mut CellarApp, _tx| {
            app.table_grid_mut(tab_id).quick_filter_pending = true;
            filter_menus::reload_from_start(app, tab_id);
        })
}

fn refresh_button(tab_id: u64, p: &CellarPalette) -> El {
    row()
        .key("table-refresh")
        .center()
        .size(p.px(FIELD_HEIGHT), p.px(FIELD_HEIGHT))
        .radius(p.px(4.))
        .hover_fill(p.panel_raised)
        .on_press(move |app: &mut CellarApp| app.spawn_reload_table(tab_id))
        .child(
            icon(&REFRESH, p.px(BAR_ICON))
                .color(p.fg_muted)
                .a11y_hidden(),
        )
}

fn chips(grid: &TableGridState, tab_id: u64, p: &CellarPalette) -> El {
    let mut chips = row()
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .items_center()
        .gap(p.px(6.))
        .clip_soft(0.0);
    for (index, filter) in grid.filters.iter().enumerate() {
        let summary = filter_summary(filter);
        let remove_tab = tab_id;
        let edit_tab = tab_id;
        chips = chips.child(
            active_field(p)
                .shrink()
                .max_w(p.px(360.))
                .gap(p.px(4.))
                .child(
                    row()
                        .key(format!("filter-chip-{index}"))
                        .grow(1.0)
                        .min_w(0.0)
                        .items_center()
                        .on_press(move |app: &mut CellarApp| {
                            filter_menus::edit_filter(app, edit_tab, index)
                        })
                        .child(
                            text(summary)
                                .font(TextStyle::new(p.px(BAR_TEXT), 400.).mono())
                                .color(p.fg)
                                .truncate()
                                .min_w(0.0),
                        ),
                )
                .child(
                    row()
                        .key(format!("filter-remove-{index}"))
                        .center()
                        .size(p.px(14.), p.px(14.))
                        .radius(p.px(2.))
                        .hover_fill(p.menu_hover)
                        .on_press(move |app: &mut CellarApp| {
                            let grid = app.table_grid_mut(remove_tab);
                            if index < grid.filters.len() {
                                grid.filters.remove(index);
                            }
                            filter_menus::reload_from_start(app, remove_tab);
                        })
                        .child(icon(&CLOSE, p.px(BAR_ICON)).color(p.fg_muted).a11y_hidden()),
                ),
        );
    }
    chips
}

fn filter_summary(filter: &TableFilterClause) -> String {
    let value = filter.value.as_deref().unwrap_or("");
    if value.is_empty() {
        format!("{} {}", filter.column, operator_label(filter.operator))
    } else {
        format!(
            "{} {} {}",
            filter.column,
            operator_label(filter.operator),
            value
        )
    }
}

/// The inline filter composer, sitting in the chips row exactly as GPUI's did:
/// a raised chip holding the column, the operator, the value, and `apply`.
fn composer(
    _app: &CellarApp,
    grid: &TableGridState,
    tab_id: u64,
    p: &CellarPalette,
    k: &Kit,
) -> El {
    let column = grid
        .columns
        .get(grid.filter_column)
        .map(|column| column.name.clone())
        .unwrap_or_else(|| "column".into());
    row()
        .key("filter-composer")
        .h(p.px(FIELD_HEIGHT + 6.))
        .shrink()
        .items_center()
        .gap(p.px(4.))
        .px(p.px(4.))
        .radius(p.px(4.))
        .border(1.0, p.fg_muted)
        .fill(p.panel_raised)
        .child(
            field(p)
                .key(FILTER_COLUMN_TRIGGER)
                .max_w(p.px(150.))
                .gap(p.px(4.))
                .cursor(Cursor::Pointer)
                .on_press(move |app: &mut CellarApp| {
                    let grid = app.table_grid_mut(tab_id);
                    grid.filter_column_menu_open = !grid.filter_column_menu_open;
                    grid.sort_column_menu_open = false;
                    grid.quick_column_menu_open = false;
                    grid.preset_menu_open = false;
                })
                .child(
                    text(column)
                        .font(TextStyle::new(p.px(BAR_TEXT), 400.))
                        .color(p.fg)
                        .truncate(),
                )
                .child(
                    icon(&CHEVRON_DOWN, p.px(BAR_ICON))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                ),
        )
        .child(
            field(p)
                .key("filter-operator")
                .max_w(p.px(104.))
                .cursor(Cursor::Pointer)
                .on_press(move |app: &mut CellarApp| filter_menus::cycle_operator(app, tab_id))
                .child(
                    text(operator_label(grid.filter_operator))
                        .font(TextStyle::new(p.px(BAR_TEXT), 400.))
                        .color(p.fg),
                ),
        )
        .child(
            field(p).w(p.px(132.)).px(p.px(6.)).child(
                bar_input(&grid.filter_value, "Filter value", p)
                    .on_edit(move |app: &mut CellarApp| {
                        &mut app.table_grid_mut(tab_id).filter_value
                    })
                    .on_submit(move |app: &mut CellarApp, _tx| {
                        filter_menus::apply_filter(app, tab_id)
                    })
                    .build(k)
                    .key("filter-value"),
            ),
        )
        .child(
            row()
                .key("filter-apply")
                .h(p.px(20.))
                .shrink()
                .items_center()
                .px(p.px(8.))
                .radius(p.px(4.))
                .fill(p.accent)
                .cursor(Cursor::Pointer)
                .on_press(move |app: &mut CellarApp| filter_menus::apply_filter(app, tab_id))
                .child(
                    text("apply")
                        .font(TextStyle::new(p.px(BAR_TEXT), 600.))
                        .color(p.accent_fg),
                ),
        )
        .child(
            row()
                .key("filter-cancel")
                .center()
                .size(p.px(18.), p.px(18.))
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    app.table_grid_mut(tab_id).filter_composing = false;
                })
                .child(icon(&CLOSE, p.px(BAR_ICON)).color(p.fg_muted).a11y_hidden()),
        )
}

/// The `+ add` chip that opens the composer, the last cell of GPUI's chips row.
fn add_chip(tab_id: u64, p: &CellarPalette) -> El {
    field(p)
        .key("filter-add")
        .gap(p.px(4.))
        .cursor(Cursor::Pointer)
        .on_press(move |app: &mut CellarApp| {
            app.table_grid_mut(tab_id).filter_composing = true;
        })
        .child(icon(&PLUS, p.px(BAR_ICON)).color(p.fg_muted).a11y_hidden())
        .child(
            text("add")
                .font(TextStyle::new(p.px(BAR_TEXT), 400.))
                .color(p.fg_secondary),
        )
}

fn sort_controls(
    tab_id: u64,
    sort: Option<cellar_core::query::TableSortClause>,
    p: &CellarPalette,
) -> El {
    let descending = matches!(
        sort.as_ref().map(|sort| sort.direction),
        Some(SortDirection::Desc)
    );
    row()
        .h(p.px(FIELD_HEIGHT))
        .shrink()
        .items_center()
        .gap(p.px(6.))
        .pl(p.px(8.))
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border)
        .child(
            row()
                .items_center()
                .gap(p.px(4.))
                .child(
                    icon(
                        if descending { &SORT_DESC } else { &SORT_ASC },
                        p.px(BAR_ICON),
                    )
                    .color(if sort.is_some() { p.accent } else { p.fg_muted }),
                )
                .child(
                    text("order by")
                        .font(TextStyle::new(p.px(BAR_TEXT), 500.))
                        .color(p.fg_secondary),
                ),
        )
        .child(
            field(p)
                .key(SORT_COLUMN_TRIGGER)
                .max_w(p.px(150.))
                .min_w(p.px(42.))
                .gap(p.px(4.))
                .cursor(Cursor::Pointer)
                .on_press(move |app: &mut CellarApp| {
                    let grid = app.table_grid_mut(tab_id);
                    grid.sort_column_menu_open = !grid.sort_column_menu_open;
                    grid.filter_column_menu_open = false;
                    grid.quick_column_menu_open = false;
                    grid.preset_menu_open = false;
                })
                .child(
                    text(
                        sort.as_ref()
                            .map_or("—", |sort| sort.column.as_str())
                            .to_owned(),
                    )
                    .font(TextStyle::new(p.px(BAR_TEXT), 400.).mono())
                    .color(if sort.is_some() { p.fg } else { p.fg_muted })
                    .truncate(),
                )
                .child(
                    icon(&CHEVRON_DOWN, p.px(BAR_ICON))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                ),
        )
        .children(sort.map(|sort| {
            let direction = match sort.direction {
                SortDirection::Asc => SortDirection::Desc,
                SortDirection::Desc => SortDirection::Asc,
            };
            let column = sort.column.clone();
            field(p)
                .key("sort-direction")
                .cursor(Cursor::Pointer)
                .on_press(move |app: &mut CellarApp| {
                    let index = app
                        .table_grid_mut(tab_id)
                        .columns
                        .iter()
                        .position(|meta| meta.name == column)
                        .unwrap_or(0);
                    super::menus::set_sort(app, &tab_key(tab_id), &column_id(index), direction);
                })
                .child(
                    text(match sort.direction {
                        SortDirection::Asc => "ASC",
                        SortDirection::Desc => "DESC",
                    })
                    .font(TextStyle::new(p.px(BAR_TEXT), 400.).mono())
                    .color(p.fg_muted),
                )
        }))
}

fn quick_column_control(grid: &TableGridState, tab_id: u64, p: &CellarPalette) -> El {
    let column = grid
        .columns
        .get(grid.quick_filter_column)
        .filter(|column| is_text_type(&column.data_type))
        .or_else(|| {
            grid.columns
                .iter()
                .find(|column| is_text_type(&column.data_type))
        });
    let Some(column) = column else {
        return el();
    };
    let name = column.name.clone();
    field(p)
        .key(QUICK_COLUMN_TRIGGER)
        .max_w(p.px(140.))
        .gap(p.px(4.))
        .cursor(Cursor::Pointer)
        .on_press(move |app: &mut CellarApp| {
            let grid = app.table_grid_mut(tab_id);
            grid.quick_column_menu_open = !grid.quick_column_menu_open;
            grid.filter_column_menu_open = false;
            grid.sort_column_menu_open = false;
            grid.preset_menu_open = false;
        })
        .child(
            text(name)
                .font(TextStyle::new(p.px(BAR_TEXT), 400.))
                .color(p.fg)
                .truncate(),
        )
        .child(
            icon(&CHEVRON_DOWN, p.px(BAR_ICON))
                .color(p.fg_muted)
                .a11y_hidden(),
        )
}

fn preset_control(grid: &TableGridState, tab_id: u64, p: &CellarPalette, k: &Kit) -> El {
    let active = active_filter_preset(
        &grid.presets,
        &TableFilterState {
            filters: grid.filters.clone(),
            sort: grid.sort.clone(),
            quick_filter: grid.quick_filter.text.trim().to_owned(),
            quick_column: Some(grid.quick_filter_column),
        },
    );
    let mut control = row()
        .h(p.px(FIELD_HEIGHT))
        .shrink()
        .items_center()
        .gap(p.px(6.))
        .pl(p.px(8.))
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border);
    if let Some(draft) = grid.preset_draft_name.as_ref() {
        control = control
            .child(
                field(p).w(p.px(132.)).px(p.px(6.)).child(
                    bar_input(draft, "Preset name", p)
                        .on_edit(move |app: &mut CellarApp| {
                            app.table_grid_mut(tab_id)
                                .preset_draft_name
                                .as_mut()
                                .expect("the preset draft field is mounted while it is open")
                        })
                        .on_submit(move |app: &mut CellarApp, _tx| {
                            filter_menus::commit_preset(app, tab_id)
                        })
                        .build(k)
                        .key("preset-name"),
                ),
            )
            .child(
                field(p)
                    .key("preset-save")
                    .cursor(Cursor::Pointer)
                    .fill(p.accent)
                    .border(1.0, p.accent)
                    .on_press(move |app: &mut CellarApp| filter_menus::commit_preset(app, tab_id))
                    .child(
                        text("save")
                            .font(TextStyle::new(p.px(BAR_TEXT), 600.))
                            .color(p.accent_fg),
                    ),
            )
            .child(
                row()
                    .key("preset-cancel")
                    .center()
                    .size(p.px(FIELD_HEIGHT), p.px(FIELD_HEIGHT))
                    .on_press(move |app: &mut CellarApp| {
                        app.table_grid_mut(tab_id).preset_draft_name = None;
                    })
                    .child(icon(&CLOSE, p.px(BAR_ICON)).color(p.fg_muted).a11y_hidden()),
            );
        return control;
    }
    let label = active.unwrap_or_else(|| "Presets".into());
    let is_active = !grid.presets.is_empty() && label != "Presets";
    control.child(
        field(p)
            .key(PRESET_TRIGGER)
            .max_w(p.px(190.))
            .gap(p.px(5.))
            .cursor(Cursor::Pointer)
            .on_press(move |app: &mut CellarApp| {
                let grid = app.table_grid_mut(tab_id);
                grid.preset_menu_open = !grid.preset_menu_open;
                grid.filter_column_menu_open = false;
                grid.sort_column_menu_open = false;
                grid.quick_column_menu_open = false;
            })
            .child(
                icon(&BOOKMARK, p.px(BAR_ICON))
                    .color(if is_active { p.accent } else { p.fg_muted })
                    .a11y_hidden(),
            )
            .child(
                text(label)
                    .font(TextStyle::new(p.px(BAR_TEXT), 400.))
                    .color(if is_active { p.accent } else { p.fg_secondary })
                    .truncate(),
            )
            .child(
                icon(&CHEVRON_DOWN, p.px(BAR_ICON))
                    .color(p.fg_muted)
                    .a11y_hidden(),
            ),
    )
}
