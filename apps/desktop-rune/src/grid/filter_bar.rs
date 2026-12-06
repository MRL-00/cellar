//! The 36 px filter bar: quick filter, active filter chips, the inline filter
//! composer, sort controls, and saved filter presets.

use cellar_app_core::domain::table_helpers::{
    TableFilterState, active_filter_preset, is_text_type, operator_label,
};
use cellar_core::query::{SortDirection, TableFilterClause};
use rune::{El, TextEdit, TextStyle, el, icon, row, text};
use rune_kit::Kit;

use crate::assets::{BOOKMARK, CHEVRON_DOWN, CLOSE, FILTER, REFRESH, SORT_ASC, SORT_DESC};
use crate::state::CellarApp;
use crate::state::workspace_ui::{TableGridState, tab_key};
use crate::theme::CellarPalette;
use crate::widgets;

use super::filter_menus;
use super::util::column_id;

const BAR_HEIGHT: f32 = 36.0;
const FIELD_HEIGHT: f32 = 24.0;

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
    let table = app.model.table_page(tab_id);
    let row_count = table.map_or(grid.rows.len() as u32, |page| page.rows);
    let sort = grid.sort.clone();
    let quick_active = grid.quick_filter_pending || !grid.quick_filter.text.trim().is_empty();
    let total_active = grid.filters.len() + usize::from(quick_active);
    let mut bar = row()
        .key("table-filter-bar")
        .w_full()
        .h(p.px(BAR_HEIGHT))
        .items_center()
        .gap(p.px(8.))
        .px(p.px(10.))
        .fill(p.panel)
        .child(
            row()
                .items_center()
                .gap(p.px(6.))
                .pr(p.px(8.))
                .border(1.0, p.border)
                .child(refresh_button(tab_id, p))
                .child(
                    field(p, false).w(p.px(180.)).px(p.px(6.)).child(
                        widgets::compact_input(&grid.quick_filter, "Quick filter", p)
                            .on_edit(move |app: &mut CellarApp| {
                                &mut app.table_grid_mut(tab_id).quick_filter
                            })
                            .on_submit(move |app: &mut CellarApp, _tx| {
                                app.table_grid_mut(tab_id).quick_filter_pending = true;
                                filter_menus::reload_from_start(app, tab_id);
                            })
                            .build(k)
                            .key("table-quick-filter")
                            .grow(1.0),
                    ),
                )
                .child(quick_column_control(app, grid, tab_id, p, k))
                .children(quick_active.then(|| {
                    row()
                        .key("quick-clear")
                        .size(p.px(FIELD_HEIGHT), p.px(FIELD_HEIGHT))
                        .center()
                        .radius(p.px(4.))
                        .hover_fill(p.menu_hover)
                        .on_press(move |app: &mut CellarApp| {
                            let grid = app.table_grid_mut(tab_id);
                            grid.quick_filter = TextEdit::new("");
                            grid.quick_filter_pending = false;
                            filter_menus::reload_from_start(app, tab_id);
                        })
                        .child(icon(&CLOSE, p.px(10.)).color(p.fg_muted).a11y_hidden())
                }))
                .child(
                    row()
                        .key("table-refresh")
                        .size(p.px(FIELD_HEIGHT), p.px(FIELD_HEIGHT))
                        .center()
                        .radius(p.px(4.))
                        .hover_fill(p.menu_hover)
                        .on_press(move |app: &mut CellarApp| app.spawn_reload_table(tab_id))
                        .child(icon(&REFRESH, p.px(11.)).color(p.fg_muted).a11y_hidden()),
                ),
        )
        .child(
            row()
                .h(p.px(FIELD_HEIGHT))
                .items_center()
                .gap(p.px(4.))
                .child(icon(&FILTER, p.px(11.)).color(p.accent).a11y_hidden())
                .child(
                    text("where")
                        .font(TextStyle::new(p.px(12.5), 500.))
                        .color(p.fg_secondary),
                )
                .children((total_active > 0).then(|| {
                    field(p, false).px(p.px(5.)).child(
                        text(format!("{total_active} active"))
                            .font(TextStyle::new(p.px(11.), 400.))
                            .color(p.fg_muted),
                    )
                })),
        )
        .child(chips(app, grid, tab_id, p, k))
        .children((grid.filters.len() > 1).then(|| {
            field(p, false)
                .key("filter-clear")
                .cursor(rune::Cursor::Pointer)
                .on_press(move |app: &mut CellarApp| {
                    app.table_grid_mut(tab_id).filters.clear();
                    filter_menus::reload_from_start(app, tab_id);
                })
                .child(
                    text("clear")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                )
        }))
        .child(sort_controls(app, grid, tab_id, sort, p, k))
        .child(preset_control(app, grid, tab_id, p, k))
        .child(el().grow(1.0))
        .child(
            row()
                .h(p.px(FIELD_HEIGHT))
                .items_center()
                .gap(p.px(4.))
                .child(
                    text(row_count.to_string())
                        .font(TextStyle::new(p.px(11.), 500.).mono())
                        .color(p.fg),
                )
                .child(
                    text("/")
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(p.fg_muted),
                )
                .child(
                    text(row_count.to_string())
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(p.fg_secondary),
                ),
        );

    filter_menus::dropdowns(app, grid, tab_id, key, p, k, layer);
    bar = bar.children(composer(app, grid, tab_id, p, k));
    bar
}

fn field(p: &CellarPalette, active: bool) -> El {
    row()
        .h(p.px(FIELD_HEIGHT))
        .items_center()
        .radius(p.px(4.))
        .border(1.0, if active { p.accent } else { p.border })
        .fill(p.inset)
        .px(p.px(7.))
}

fn refresh_button(tab_id: u64, p: &CellarPalette) -> El {
    let _ = tab_id;
    row()
        .size(p.px(FIELD_HEIGHT), p.px(FIELD_HEIGHT))
        .center()
        .radius(p.px(4.))
        .hover_fill(p.panel_raised)
        .child(icon(&REFRESH, p.px(11.)).color(p.fg_muted).a11y_hidden())
}

fn chips(_app: &CellarApp, grid: &TableGridState, tab_id: u64, p: &CellarPalette, k: &Kit) -> El {
    let _ = k;
    let mut chips = row().grow(1.0).min_w(0.0).items_center().gap(p.px(6.));
    for (index, filter) in grid.filters.iter().enumerate() {
        let summary = filter_summary(filter);
        let remove_tab = tab_id;
        let edit_tab = tab_id;
        chips = chips.child(
            field(p, true)
                .shrink()
                .max_w(p.px(360.))
                .gap(p.px(4.))
                .fill(p.accent_soft)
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
                                .font(TextStyle::new(p.px(11.5), 400.).mono())
                                .color(p.fg)
                                .truncate(),
                        ),
                )
                .child(
                    row()
                        .key(format!("filter-remove-{index}"))
                        .size(p.px(14.), p.px(14.))
                        .center()
                        .radius(p.px(2.))
                        .hover_fill(p.menu_hover)
                        .on_press(move |app: &mut CellarApp| {
                            let grid = app.table_grid_mut(remove_tab);
                            if index < grid.filters.len() {
                                grid.filters.remove(index);
                            }
                            filter_menus::reload_from_start(app, remove_tab);
                        })
                        .child(icon(&CLOSE, p.px(9.)).color(p.fg_muted).a11y_hidden()),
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

fn composer(
    _app: &CellarApp,
    grid: &TableGridState,
    tab_id: u64,
    p: &CellarPalette,
    k: &Kit,
) -> Option<El> {
    if !grid.filter_composing {
        return None;
    }
    let column = grid
        .columns
        .get(grid.filter_column)
        .map(|column| column.name.clone())
        .unwrap_or_else(|| "column".into());
    Some(
        row()
            .key("filter-composer")
            .w_full()
            .h(p.px(BAR_HEIGHT))
            .items_center()
            .gap(p.px(4.))
            .px(p.px(10.))
            .fill(p.panel)
            .border(1.0, p.border_divider)
            .child(
                field(p, false)
                    .key(FILTER_COLUMN_TRIGGER)
                    .max_w(p.px(150.))
                    .gap(p.px(4.))
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |app: &mut CellarApp| {
                        let grid = app.table_grid_mut(tab_id);
                        grid.filter_column_menu_open = !grid.filter_column_menu_open;
                        grid.sort_column_menu_open = false;
                        grid.quick_column_menu_open = false;
                        grid.preset_menu_open = false;
                    })
                    .child(
                        text(column)
                            .font(TextStyle::new(p.px(11.5), 400.))
                            .color(p.fg)
                            .truncate(),
                    )
                    .child(
                        icon(&CHEVRON_DOWN, p.px(9.))
                            .color(p.fg_muted)
                            .a11y_hidden(),
                    ),
            )
            .child(
                field(p, false)
                    .key("filter-operator")
                    .max_w(p.px(110.))
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |app: &mut CellarApp| filter_menus::cycle_operator(app, tab_id))
                    .child(
                        text(operator_label(grid.filter_operator))
                            .font(TextStyle::new(p.px(11.5), 400.))
                            .color(p.fg),
                    ),
            )
            .child(
                field(p, false).w(p.px(140.)).px(p.px(6.)).child(
                    widgets::compact_input(&grid.filter_value, "Filter value", p)
                        .on_edit(move |app: &mut CellarApp| {
                            &mut app.table_grid_mut(tab_id).filter_value
                        })
                        .on_submit(move |app: &mut CellarApp, _tx| {
                            filter_menus::apply_filter(app, tab_id)
                        })
                        .build(k)
                        .key("filter-value")
                        .grow(1.0),
                ),
            )
            .child(
                row()
                    .key("filter-apply")
                    .h(p.px(20.))
                    .px(p.px(8.))
                    .center()
                    .radius(p.px(4.))
                    .fill(p.accent)
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |app: &mut CellarApp| filter_menus::apply_filter(app, tab_id))
                    .child(
                        text("apply")
                            .font(TextStyle::new(p.px(11.), 600.))
                            .color(p.accent_fg),
                    ),
            )
            .child(el().grow(1.0))
            .child(
                row()
                    .key("filter-cancel")
                    .size(p.px(FIELD_HEIGHT), p.px(FIELD_HEIGHT))
                    .center()
                    .radius(p.px(4.))
                    .hover_fill(p.menu_hover)
                    .on_press(move |app: &mut CellarApp| {
                        app.table_grid_mut(tab_id).filter_composing = false;
                    })
                    .child(icon(&CLOSE, p.px(10.)).color(p.fg_muted).a11y_hidden()),
            ),
    )
}

fn sort_controls(
    _app: &CellarApp,
    _grid: &TableGridState,
    tab_id: u64,
    sort: Option<cellar_core::query::TableSortClause>,
    p: &CellarPalette,
    k: &Kit,
) -> El {
    let _ = k;
    let descending = matches!(
        sort.as_ref().map(|sort| sort.direction),
        Some(SortDirection::Desc)
    );
    row()
        .h(p.px(FIELD_HEIGHT))
        .items_center()
        .gap(p.px(6.))
        .pl(p.px(8.))
        .border(1.0, p.border)
        .child(
            row()
                .items_center()
                .gap(p.px(4.))
                .child(
                    icon(if descending { &SORT_DESC } else { &SORT_ASC }, p.px(11.))
                        .color(if sort.is_some() { p.accent } else { p.fg_muted }),
                )
                .child(
                    text("order by")
                        .font(TextStyle::new(p.px(12.5), 500.))
                        .color(p.fg_secondary),
                ),
        )
        .child(
            field(p, false)
                .key(SORT_COLUMN_TRIGGER)
                .max_w(p.px(150.))
                .min_w(p.px(42.))
                .gap(p.px(4.))
                .cursor(rune::Cursor::Pointer)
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
                    .font(TextStyle::new(p.px(11.5), 400.).mono())
                    .color(if sort.is_some() { p.fg } else { p.fg_muted })
                    .truncate(),
                )
                .child(
                    icon(&CHEVRON_DOWN, p.px(9.))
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
            field(p, false)
                .key("sort-direction")
                .cursor(rune::Cursor::Pointer)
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
                    .font(TextStyle::new(p.px(11.), 500.).mono())
                    .color(p.fg_muted),
                )
        }))
}

fn quick_column_control(
    _app: &CellarApp,
    grid: &TableGridState,
    tab_id: u64,
    p: &CellarPalette,
    k: &Kit,
) -> El {
    let _ = k;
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
    field(p, false)
        .key(QUICK_COLUMN_TRIGGER)
        .max_w(p.px(140.))
        .gap(p.px(4.))
        .cursor(rune::Cursor::Pointer)
        .on_press(move |app: &mut CellarApp| {
            let grid = app.table_grid_mut(tab_id);
            grid.quick_column_menu_open = !grid.quick_column_menu_open;
            grid.filter_column_menu_open = false;
            grid.sort_column_menu_open = false;
            grid.preset_menu_open = false;
        })
        .child(
            text(name)
                .font(TextStyle::new(p.px(11.5), 400.))
                .color(p.fg)
                .truncate(),
        )
        .child(
            icon(&CHEVRON_DOWN, p.px(9.))
                .color(p.fg_muted)
                .a11y_hidden(),
        )
}

fn preset_control(
    _app: &CellarApp,
    grid: &TableGridState,
    tab_id: u64,
    p: &CellarPalette,
    k: &Kit,
) -> El {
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
        .items_center()
        .gap(p.px(6.))
        .pl(p.px(8.))
        .border(1.0, p.border);
    if let Some(draft) = grid.preset_draft_name.as_ref() {
        control = control
            .child(
                field(p, false).w(p.px(132.)).px(p.px(6.)).child(
                    widgets::compact_input(draft, "Preset name", p)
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
                        .key("preset-name")
                        .grow(1.0),
                ),
            )
            .child(
                field(p, true)
                    .key("preset-save")
                    .cursor(rune::Cursor::Pointer)
                    .fill(p.accent)
                    .border(1.0, p.accent)
                    .on_press(move |app: &mut CellarApp| filter_menus::commit_preset(app, tab_id))
                    .child(
                        text("save")
                            .font(TextStyle::new(p.px(11.), 600.))
                            .color(p.accent_fg),
                    ),
            )
            .child(
                row()
                    .key("preset-cancel")
                    .size(p.px(FIELD_HEIGHT), p.px(FIELD_HEIGHT))
                    .center()
                    .on_press(move |app: &mut CellarApp| {
                        app.table_grid_mut(tab_id).preset_draft_name = None;
                    })
                    .child(icon(&CLOSE, p.px(10.)).color(p.fg_muted).a11y_hidden()),
            );
        return control;
    }
    let label = active.unwrap_or_else(|| "Presets".into());
    let is_active = !grid.presets.is_empty() && label != "Presets";
    control.child(
        field(p, is_active)
            .key(PRESET_TRIGGER)
            .max_w(p.px(190.))
            .gap(p.px(5.))
            .cursor(rune::Cursor::Pointer)
            .on_press(move |app: &mut CellarApp| {
                let grid = app.table_grid_mut(tab_id);
                grid.preset_menu_open = !grid.preset_menu_open;
                grid.filter_column_menu_open = false;
                grid.sort_column_menu_open = false;
                grid.quick_column_menu_open = false;
            })
            .child(
                icon(&BOOKMARK, p.px(11.))
                    .color(if is_active { p.accent } else { p.fg_muted })
                    .a11y_hidden(),
            )
            .child(
                text(label)
                    .font(TextStyle::new(p.px(11.5), 400.))
                    .color(if is_active { p.accent } else { p.fg_secondary })
                    .truncate(),
            )
            .child(
                icon(&CHEVRON_DOWN, p.px(9.))
                    .color(p.fg_muted)
                    .a11y_hidden(),
            ),
    )
}
