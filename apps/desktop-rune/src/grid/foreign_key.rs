//! Foreign-key navigation: the multi-target picker and opening the referenced
//! table with an immutable lookup filter attached.

use cellar_app_core::domain::table_helpers::lookup_value_text;
use cellar_app_core::grid::selection_helpers::CellPosition;
use cellar_app_core::model::{TableLookupContext, TableTarget};
use cellar_core::query::{ForeignKeyLookupRequest, TableFilterClause, TableFilterOperator};
use rune::{El, TextStyle, col, row, text};
use rune_kit::{Placement, Popover};

use crate::assets::TYPE_LINK;
use crate::state::CellarApp;

use super::cell::CellCtx;
use super::extras;
use super::util::{grid_by_key, grid_mut};

/// Opens the navigator for a cell, or navigates directly when there is exactly
/// one relationship.
pub fn open_at(app: &mut CellarApp, key: &str, position: CellPosition) {
    let Some(grid) = grid_by_key(app, key) else {
        return;
    };
    let Some(editable) = grid.grid.as_ref() else {
        set_error(
            app,
            key,
            "Foreign-key navigation is available for table rows only",
        );
        return;
    };
    let result = grid.to_result();
    match editable.foreign_key_navigation_options(&result, position.row, position.column) {
        Ok(options) if options.is_empty() => {
            set_error(app, key, "This column is not a foreign key");
        }
        Ok(options) if options.len() == 1 => {
            navigate(app, key, options[0].lookup.clone());
        }
        Ok(options) => {
            let entries = options
                .iter()
                .map(|option| {
                    let reason = match &option.lookup {
                        Ok(_) => String::new(),
                        Err(reason) => reason.clone(),
                    };
                    (option.label.clone(), reason)
                })
                .collect::<Vec<_>>();
            let looks = options
                .iter()
                .map(|option| option.lookup.clone())
                .collect::<Vec<_>>();
            extras::with(key, |extras| {
                extras.fk_options = looks;
            });
            if let Some(grid) = grid_mut(app, key) {
                grid.foreign_key_popover = Some(position);
                grid.foreign_key_options = entries;
                grid.foreign_key_selected = 0;
            }
        }
        Err(reason) => set_error(app, key, reason),
    }
}

/// Keyboard entry point (`Cmd/Ctrl+G`).
pub fn open(app: &mut CellarApp, key: &str, position: CellPosition, _tx: &mut rune::Tx) {
    open_at(app, key, position);
}

fn set_error(_app: &mut CellarApp, key: &str, message: impl Into<String>) {
    extras::with(key, |extras| extras.edit_error = Some(message.into()));
}

/// Opens the referenced table, filtered to the referenced row.
pub fn navigate(
    app: &mut CellarApp,
    key: &str,
    option: Result<(ForeignKeyLookupRequest, String), String>,
) {
    let closing = key.to_owned();
    if let Some(grid) = grid_mut(app, &closing) {
        grid.foreign_key_popover = None;
        grid.foreign_key_options.clear();
    }
    let (lookup, focus_column) = match option {
        Ok(value) => value,
        Err(reason) => {
            set_error(app, &closing, reason);
            return;
        }
    };
    let mut filters = Vec::new();
    for (column, value) in lookup.columns.iter().zip(&lookup.values) {
        let Some(text) = lookup_value_text(value) else {
            set_error(
                app,
                &closing,
                "This foreign-key value type cannot be carried into a bounded table filter",
            );
            return;
        };
        filters.push(TableFilterClause {
            column: column.clone(),
            operator: TableFilterOperator::Equals,
            value: Some(text),
        });
    }
    let target = TableTarget {
        connection_id: lookup.connection_id.clone(),
        database: lookup.database.clone(),
        schema: lookup.schema.clone(),
        table: lookup.table.clone(),
    };
    let context = TableLookupContext {
        filters,
        focus_column,
    };
    let (tab_id, should_load) = app.model.open_table_with_lookup(target, Some(context));
    if should_load {
        app.spawn_table_page(tab_id);
    }
}

/// Wraps the cell content in the relationship picker.
pub fn attach(ctx: &CellCtx<'_>, position: CellPosition, trigger: El, open: bool) -> El {
    if !open {
        return trigger;
    }
    let p = ctx.palette();
    let key = format!("{}-fk-{}-{}", ctx.key, position.row, position.column);
    let grid_key = ctx.key.to_owned();
    let mut body = col().key("fk-options").gap(p.px(2.));
    for (index, (label, reason)) in ctx.grid.foreign_key_options.iter().enumerate() {
        let group = grid_key.clone();
        let mut entry = row()
            .key(format!("{key}-option-{index}"))
            .h(p.px(26.))
            .items_center()
            .gap(p.px(6.))
            .px(p.px(6.))
            .radius(p.px(4.))
            .child(
                rune::icon(&TYPE_LINK, p.px(10.))
                    .color(p.accent)
                    .a11y_hidden(),
            )
            .child(
                text(label.clone())
                    .font(TextStyle::new(p.px(11.5), 400.))
                    .color(if reason.is_empty() { p.fg } else { p.fg_muted })
                    .truncate(),
            );
        if reason.is_empty() {
            entry = entry
                .hover_fill(p.menu_hover)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |app: &mut CellarApp| {
                    let option =
                        extras::get(&group, |extras| extras.fk_options.get(index).cloned(), None);
                    if let Some(option) = option {
                        navigate(app, &group, option);
                    }
                });
        } else {
            entry = entry.child(
                text(format!("unavailable: {reason}"))
                    .font(TextStyle::new(p.px(10.5), 400.))
                    .color(p.prod),
            );
        }
        body = body.child(entry);
    }
    let closing = ctx.key.to_owned();
    let mut layers = Vec::new();
    let popover = Popover::new(key)
        .trigger(trigger)
        .open(true)
        .placement(Placement::BottomStart)
        .min_width(p.px(300.))
        .max_width(p.px(520.))
        .padding(p.px(6.))
        .on_close_tx(move |app: &mut CellarApp, _tx| {
            if let Some(grid) = grid_mut(app, &closing) {
                grid.foreign_key_popover = None;
            }
        })
        .child(body);
    let trigger = popover.build(ctx.kit(), &mut layers);
    for layer in layers {
        extras::push_layer(ctx.key, layer);
    }
    trigger
}
