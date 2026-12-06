//! The filter bar's column dropdowns, filter mutations, and saved presets.

use cellar_app_core::domain::table_helpers::{
    FilterPreset, is_text_type, quick_filter_operator, sorted_columns,
};
use cellar_core::query::{SortDirection, TableFilterClause, TableFilterOperator};
use rune::{Align as RuneAlign, El, Side, TextEdit, el};
use rune_kit::{Kit, Menu, MenuItem};

use crate::state::CellarApp;
use crate::state::workspace_ui::{TableGridState, tab_key};
use crate::theme::CellarPalette;

use super::util::{column_id, grid_mut, tab_id_of};

const FILTER_COLUMN_TRIGGER: &str = "filter-column-trigger";
const SORT_COLUMN_TRIGGER: &str = "sort-column-trigger";
const QUICK_COLUMN_TRIGGER: &str = "quick-column-trigger";
const PRESET_TRIGGER: &str = "preset-trigger";

/// Offset below a trigger's top-left so a dropdown hugs its control.
const DROPDOWN_GAP: f32 = 3.0;

fn anchored_menu(key: String) -> Menu {
    Menu::new(key)
        .open(true)
        .placement(rune_kit::Placement::BottomStart)
        .min_width(190.0)
}

fn anchor_el(trigger: &str, p: &CellarPalette) -> El {
    let _ = p;
    el().key(trigger.to_owned()).size(0.0, 0.0).anchored(
        trigger.to_owned(),
        Side::Bottom,
        RuneAlign::Start,
        DROPDOWN_GAP,
    )
}

pub(super) fn dropdowns(
    app: &CellarApp,
    grid: &TableGridState,
    tab_id: u64,
    key: &str,
    p: &CellarPalette,
    k: &Kit,
    layer: &mut Vec<El>,
) {
    if grid.quick_column_menu_open {
        let mut menu = anchored_menu(format!("{key}-quick-columns"));
        menu = menu.trigger(anchor_el(QUICK_COLUMN_TRIGGER, p));
        let mut columns = grid
            .columns
            .iter()
            .enumerate()
            .filter(|(_, column)| is_text_type(&column.data_type))
            .map(|(index, column)| (index, column.name.clone()))
            .collect::<Vec<_>>();
        columns.sort_by_key(|(_, name)| name.to_lowercase());
        for (index, name) in columns {
            let selected = grid.quick_filter_column == index;
            menu = menu.item(MenuItem::new(name).checked(selected).on_select(
                move |app: &mut CellarApp| {
                    let grid = app.table_grid_mut(tab_id);
                    grid.quick_filter_column = index;
                    grid.quick_column_menu_open = false;
                    let has_filter = !grid.quick_filter.text.trim().is_empty();
                    if has_filter {
                        reload_from_start(app, tab_id);
                    }
                },
            ));
        }
        let closing = tab_id;
        menu = menu.on_close(move |app: &mut CellarApp| {
            app.table_grid_mut(closing).quick_column_menu_open = false;
        });
        menu.build(k, layer);
        return;
    }
    if grid.sort_column_menu_open {
        let mut menu = anchored_menu(format!("{key}-sort-columns"));
        menu = menu.trigger(anchor_el(SORT_COLUMN_TRIGGER, p));
        menu = menu.item(
            MenuItem::new("None")
                .checked(grid.sort.is_none())
                .on_select(move |app: &mut CellarApp| {
                    app.table_grid_mut(tab_id).sort_column_menu_open = false;
                    super::menus::clear_sort(app, &tab_key(tab_id));
                }),
        );
        let table_name =
            cellar_app_core::domain::table_helpers::table_target(app.model.tabs(), tab_id)
                .and_then(|target| app.model.table(target))
                .map(sorted_columns)
                .unwrap_or_default();
        for (index, name) in table_name {
            let selected = grid.sort.as_ref().is_some_and(|sort| sort.column == name);
            let direction = grid
                .sort
                .as_ref()
                .map_or(SortDirection::Asc, |sort| sort.direction);
            menu = menu.item(MenuItem::new(name).checked(selected).on_select(
                move |app: &mut CellarApp| {
                    app.table_grid_mut(tab_id).sort_column_menu_open = false;
                    super::menus::set_sort(app, &tab_key(tab_id), &column_id(index), direction);
                },
            ));
        }
        let closing = tab_id;
        menu = menu.on_close(move |app: &mut CellarApp| {
            app.table_grid_mut(closing).sort_column_menu_open = false;
        });
        menu.build(k, layer);
        return;
    }
    if grid.filter_column_menu_open {
        let mut menu = anchored_menu(format!("{key}-filter-columns"));
        menu = menu.trigger(anchor_el(FILTER_COLUMN_TRIGGER, p));
        let mut columns = grid
            .columns
            .iter()
            .enumerate()
            .map(|(index, column)| (index, column.name.clone()))
            .collect::<Vec<_>>();
        columns.sort_by_key(|(_, name)| name.to_lowercase());
        for (index, name) in columns {
            let selected = grid.filter_column == index;
            menu = menu.item(MenuItem::new(name).checked(selected).on_select(
                move |app: &mut CellarApp| {
                    let grid = app.table_grid_mut(tab_id);
                    grid.filter_column = index;
                    grid.filter_column_menu_open = false;
                    grid.filter_operator = grid
                        .columns
                        .get(index)
                        .map(|column| quick_filter_operator(&column.data_type))
                        .unwrap_or(TableFilterOperator::Equals);
                },
            ));
        }
        let closing = tab_id;
        menu = menu.on_close(move |app: &mut CellarApp| {
            app.table_grid_mut(closing).filter_column_menu_open = false;
        });
        menu.build(k, layer);
        return;
    }
    if grid.preset_menu_open {
        let mut menu = anchored_menu(format!("{key}-presets"));
        menu = menu.trigger(anchor_el(PRESET_TRIGGER, p));
        let mut presets = grid.presets.clone();
        presets.sort_by_key(|preset| preset.name.to_lowercase());
        for preset in presets {
            let name = preset.name.clone();
            menu = menu.item(
                MenuItem::new(name.clone()).on_select(move |app: &mut CellarApp| {
                    apply_preset(app, &tab_key(tab_id), &name);
                }),
            );
        }
        menu = menu
            .separator()
            .item(
                MenuItem::new("Save current filters…").on_select(move |app: &mut CellarApp| {
                    begin_preset_draft(app, &tab_key(tab_id));
                }),
            );
        menu.build(k, layer);
    }
}

pub(super) fn reload_from_start(app: &mut CellarApp, tab_id: u64) {
    app.spawn_table_page_at(tab_id, Some(0));
}

fn next_operator(operator: TableFilterOperator, data_type: &str) -> TableFilterOperator {
    let kind = data_type.to_ascii_lowercase();
    let operators: &[TableFilterOperator] = if ["char", "text", "string", "uuid"]
        .iter()
        .any(|needle| kind.contains(needle))
    {
        &[
            TableFilterOperator::Equals,
            TableFilterOperator::NotEquals,
            TableFilterOperator::Contains,
            TableFilterOperator::NotContains,
            TableFilterOperator::StartsWith,
            TableFilterOperator::EndsWith,
            TableFilterOperator::Like,
            TableFilterOperator::IsNull,
            TableFilterOperator::IsNotNull,
        ]
    } else if [
        "int", "serial", "oid", "float", "double", "real", "numeric", "decimal", "date", "time",
    ]
    .iter()
    .any(|needle| kind.contains(needle))
    {
        &[
            TableFilterOperator::Equals,
            TableFilterOperator::NotEquals,
            TableFilterOperator::GreaterThan,
            TableFilterOperator::GreaterThanOrEqual,
            TableFilterOperator::LessThan,
            TableFilterOperator::LessThanOrEqual,
            TableFilterOperator::IsNull,
            TableFilterOperator::IsNotNull,
        ]
    } else {
        &[
            TableFilterOperator::Equals,
            TableFilterOperator::NotEquals,
            TableFilterOperator::IsNull,
            TableFilterOperator::IsNotNull,
        ]
    };
    let index = operators
        .iter()
        .position(|candidate| *candidate == operator)
        .unwrap_or(0);
    operators[(index + 1) % operators.len()]
}

pub(super) fn cycle_operator(app: &mut CellarApp, tab_id: u64) {
    let grid = app.table_grid_mut(tab_id);
    let data_type = grid
        .columns
        .get(grid.filter_column)
        .map_or("", |column| column.data_type.as_str())
        .to_owned();
    grid.filter_operator = next_operator(grid.filter_operator, &data_type);
}

pub(super) fn apply_filter(app: &mut CellarApp, tab_id: u64) {
    let grid = app.table_grid_mut(tab_id);
    let value = grid.filter_value.text.trim().to_owned();
    let operator = grid.filter_operator;
    let null_check = matches!(
        operator,
        TableFilterOperator::IsNull | TableFilterOperator::IsNotNull
    );
    if value.is_empty() && !null_check {
        return;
    }
    let Some(column) = grid.columns.get(grid.filter_column) else {
        return;
    };
    let name = column.name.clone();
    grid.filters
        .retain(|filter| filter.column != name || filter.operator != operator);
    grid.filters.push(TableFilterClause {
        column: name,
        operator,
        value: (!null_check).then_some(value),
    });
    grid.filter_value = TextEdit::new("");
    grid.filter_composing = false;
    reload_from_start(app, tab_id);
}

pub(super) fn edit_filter(app: &mut CellarApp, tab_id: u64, index: usize) {
    let grid = app.table_grid_mut(tab_id);
    let Some(filter) = grid.filters.get(index).cloned() else {
        return;
    };
    if let Some(column) = grid
        .columns
        .iter()
        .position(|column| column.name == filter.column)
    {
        grid.filter_column = column;
    }
    grid.filter_operator = filter.operator;
    grid.filter_value = TextEdit::new(filter.value.clone().unwrap_or_default());
    grid.filters.remove(index);
    grid.filter_composing = true;
}

/// Starts the inline "save preset" draft.
pub fn begin_preset_draft(app: &mut CellarApp, key: &str) {
    let Some(tab_id) = tab_id_of(key) else {
        return;
    };
    if let Some(grid) = grid_mut(app, key) {
        grid.preset_menu_open = false;
        grid.preset_draft_name = Some(TextEdit::new(""));
    }
    let _ = tab_id;
}

/// Saves the current filters, sort, and quick filter under the draft's name.
pub fn commit_preset(app: &mut CellarApp, tab_id: u64) {
    let key = tab_key(tab_id);
    let Some(grid) = grid_mut(app, &key) else {
        return;
    };
    let Some(draft) = grid.preset_draft_name.take() else {
        return;
    };
    let name = draft.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    let preset = FilterPreset {
        name: name.clone(),
        filters: grid.filters.clone(),
        sort: grid.sort.clone(),
        quick_filter: grid.quick_filter.text.trim().to_owned(),
        quick_column: Some(grid.quick_filter_column),
    };
    grid.presets.retain(|candidate| candidate.name != name);
    grid.presets.push(preset.clone());
    let presets = app.filter_presets.entry(key.clone()).or_default();
    presets.retain(|candidate| candidate.name != name);
    presets.push(preset);
}

/// Applies a saved preset to the grid and reloads.
pub fn apply_preset(app: &mut CellarApp, key: &str, name: &str) {
    let Some(tab_id) = tab_id_of(key) else {
        return;
    };
    let stored = app.filter_presets.get(key).cloned().unwrap_or_default();
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let preset = grid
        .presets
        .iter()
        .chain(stored.iter())
        .find(|preset| preset.name == name)
        .cloned();
    let Some(preset) = preset else {
        return;
    };
    let index = grid
        .columns
        .iter()
        .position(|column| Some(&column.name) == preset.sort.as_ref().map(|sort| &sort.column));
    grid.filters = preset.filters.clone();
    grid.sort = preset.sort.clone();
    grid.quick_filter = TextEdit::new(preset.quick_filter.clone());
    grid.quick_filter_column = preset.quick_column.unwrap_or(grid.quick_filter_column);
    grid.quick_filter_pending = !preset.quick_filter.is_empty();
    match (&preset.sort, index) {
        (Some(sort), Some(index)) => grid.table.set_sort(
            column_id(index),
            match sort.direction {
                SortDirection::Asc => rune_kit::SortDir::Ascending,
                SortDirection::Desc => rune_kit::SortDir::Descending,
            },
        ),
        _ => grid.table.clear_sort(),
    }
    grid.preset_menu_open = false;
    reload_from_start(app, tab_id);
}
