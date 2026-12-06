//! The calendar picker for date, time, and timestamp cells. It is anchored to
//! the cell being edited and writes its result through the same pending-edit
//! path as a typed value.

use chrono::{Datelike, NaiveDate};
use rune::{El, TextStyle, col, row, text};
use rune_kit::{Placement, Popover};

use cellar_app_core::grid::date_picker_model::{DateEditor, DateEditorKind, parse_time};
use cellar_app_core::grid::selection_helpers::CellPosition;

use crate::assets::{CHEVRON_LEFT, CHEVRON_RIGHT, PLUS};
use crate::state::CellarApp;
use crate::theme::CellarPalette;

use super::cell::CellCtx;
use super::extras;
use super::util::grid_mut;

/// Wraps the cell content in the open calendar picker.
pub fn attach(ctx: &CellCtx<'_>, position: CellPosition, trigger: El, open: bool) -> El {
    if !open {
        return trigger;
    }
    let p = ctx.palette();
    let Some(editor) = extras::get(ctx.key, |extras| extras.date_editor.clone(), None) else {
        return trigger;
    };
    let key = format!("{}-date-{}-{}", ctx.key, position.row, position.column);
    let closing = ctx.key.to_owned();
    let body = calendar(ctx, &key, &editor, position, p);
    let mut layers = Vec::new();
    let popover = Popover::new(key)
        .trigger(trigger)
        .open(true)
        .placement(Placement::BottomStart)
        .width(match editor.kind {
            DateEditorKind::Time => p.px(240.),
            _ => p.px(300.),
        })
        .padding(0.0)
        .on_close_tx(move |app: &mut CellarApp, _tx| {
            close(app, &closing);
        })
        .child(body);
    let trigger = popover.build(ctx.kit(), &mut layers);
    for layer in layers {
        extras::push_layer(ctx.key, layer);
    }
    trigger
}

fn calendar(
    ctx: &CellCtx<'_>,
    key: &str,
    editor: &DateEditor,
    position: CellPosition,
    p: &CellarPalette,
) -> El {
    let mut body = col().key("calendar").w_full();
    if editor.kind != DateEditorKind::Time {
        body = body
            .child(month_header(ctx, key, editor, p))
            .child(weekday_header(p))
            .child(month_grid(ctx, key, editor, p));
    }
    if editor.kind.has_time() {
        body = body.child(time_row(ctx, key, p));
    }
    body.child(actions(ctx, key, editor, position, p))
}

fn month_header(ctx: &CellCtx<'_>, key: &str, editor: &DateEditor, p: &CellarPalette) -> El {
    let grid_key = ctx.key.to_owned();
    let month_key = key.to_owned();
    row()
        .h(p.px(38.))
        .items_center()
        .justify_between()
        .px(p.px(8.))
        .child(month_button(&grid_key, &month_key, -1, p))
        .child(
            text(editor.month.format("%B %Y").to_string())
                .font(TextStyle::new(p.px(12.), 500.))
                .color(p.fg),
        )
        .child(month_button(&grid_key, &month_key, 1, p))
}

fn month_button(grid_key: &str, key: &str, delta: i32, p: &CellarPalette) -> El {
    let grid = grid_key.to_owned();
    row()
        .key(format!("{key}-month-{delta}"))
        .size(p.px(24.), p.px(24.))
        .center()
        .radius(p.px(4.))
        .hover_fill(p.panel_raised)
        .cursor(rune::Cursor::Pointer)
        .on_press(move |_app: &mut CellarApp| {
            extras::with(&grid, |extras| {
                if let Some(editor) = extras.date_editor.as_mut() {
                    editor.shift_month(delta);
                }
            });
        })
        .child(
            rune::icon(
                if delta < 0 {
                    &CHEVRON_LEFT
                } else {
                    &CHEVRON_RIGHT
                },
                p.px(11.),
            )
            .color(p.fg_muted)
            .a11y_hidden(),
        )
}

fn weekday_header(p: &CellarPalette) -> El {
    let mut days = row().h(p.px(22.)).px(p.px(8.));
    for day in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
        days = days.child(
            row().w(p.px(40.)).center().child(
                text(day)
                    .font(TextStyle::new(p.px(10.), 400.))
                    .color(p.fg_muted),
            ),
        );
    }
    days
}

fn month_grid(ctx: &CellCtx<'_>, key: &str, editor: &DateEditor, p: &CellarPalette) -> El {
    let mut grid = col().key("month-days").px(p.px(8.));
    for week in editor.month_days().chunks(7) {
        let mut line = row();
        for date in week {
            line = line.child(day_cell(ctx, key, editor, *date, p));
        }
        grid = grid.child(line);
    }
    grid
}

fn day_cell(
    ctx: &CellCtx<'_>,
    key: &str,
    editor: &DateEditor,
    date: NaiveDate,
    p: &CellarPalette,
) -> El {
    let selected = editor.selected == Some(date);
    let current_month = editor.in_month(date);
    let grid_key = ctx.key.to_owned();
    let mut cell = row()
        .key(format!("{key}-day-{date}"))
        .size(p.px(40.), p.px(28.))
        .center()
        .radius(p.px(4.))
        .cursor(rune::Cursor::Pointer)
        .fill(if selected { p.accent } else { p.panel })
        .on_press(move |_app: &mut CellarApp| {
            extras::with(&grid_key, |extras| {
                if let Some(editor) = extras.date_editor.as_mut() {
                    editor.selected = Some(date);
                    editor.month = date.with_day(1).expect("a date has a first day");
                }
            });
        })
        .child(
            text(date.day().to_string())
                .font(TextStyle::new(p.px(11.), 400.))
                .color(if selected {
                    p.accent_fg
                } else if current_month {
                    p.fg_secondary
                } else {
                    p.fg_muted
                }),
        );
    if !selected {
        cell = cell.hover_fill(p.panel_raised);
    }
    cell
}

fn time_row(ctx: &CellCtx<'_>, key: &str, p: &CellarPalette) -> El {
    let grid_key = ctx.key.to_owned();
    let draft = ctx
        .grid
        .date_draft
        .clone()
        .unwrap_or_else(|| "00:00:00".into());
    row()
        .h(p.px(40.))
        .items_center()
        .gap(p.px(6.))
        .px(p.px(10.))
        .border(1.0, p.border_divider)
        .child(
            text("Time")
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        )
        .child(
            text(draft)
                .font(TextStyle::new(p.px(12.), 400.).mono())
                .color(p.fg),
        )
        .child(step_button(ctx.key, key, "hour+", 60, p))
        .child(step_button(ctx.key, key, "min+", 1, p))
        .child(step_button(ctx.key, key, "min-", -1, p))
        .child(
            rune::icon(&PLUS, p.px(9.))
                .color(p.fg_disabled)
                .a11y_hidden(),
        )
        .child(
            row()
                .key(format!("{key}-now"))
                .h(p.px(20.))
                .px(p.px(6.))
                .center()
                .radius(p.px(3.))
                .border(1.0, p.border)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |app: &mut CellarApp| {
                    if let Some(grid) = grid_mut(app, &grid_key) {
                        grid.date_draft = Some(chrono::Local::now().format("%H:%M:%S").to_string());
                    }
                })
                .child(
                    text("Now")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_secondary),
                ),
        )
}

fn step_button(grid_key: &str, key: &str, suffix: &str, minutes: i32, p: &CellarPalette) -> El {
    let grid = grid_key.to_owned();
    let label = if minutes > 0 { "+" } else { "−" };
    let scale = minutes.abs();
    row()
        .key(format!("{key}-{suffix}"))
        .size(p.px(18.), p.px(18.))
        .center()
        .radius(p.px(3.))
        .border(1.0, p.border)
        .cursor(rune::Cursor::Pointer)
        .on_press(move |app: &mut CellarApp| {
            if let Some(grid) = grid_mut(app, &grid) {
                let current = grid.date_draft.clone().unwrap_or_else(|| "00:00:00".into());
                grid.date_draft = Some(shift_time(&current, minutes.signum() * scale));
            }
        })
        .child(
            text(label)
                .font(TextStyle::new(p.px(11.), 500.))
                .color(p.fg_muted),
        )
}

/// Adds `minutes` to a `HH:MM:SS` text, wrapping within a day.
pub fn shift_time(raw: &str, minutes: i32) -> String {
    let parsed = parse_time(raw);
    let mut parts = parsed
        .split(':')
        .filter_map(|part| part.parse::<i64>().ok());
    let hour = parts.next().unwrap_or(0).rem_euclid(24);
    let minute = parts.next().unwrap_or(0).rem_euclid(60);
    let second = parts.next().unwrap_or(0).rem_euclid(60);
    let total = (hour * 3600 + minute * 60 + second + i64::from(minutes) * 60).rem_euclid(86_400);
    format!(
        "{:02}:{:02}:{:02}",
        total / 3600,
        (total % 3600) / 60,
        total % 60
    )
}

fn actions(
    ctx: &CellCtx<'_>,
    key: &str,
    editor: &DateEditor,
    position: CellPosition,
    p: &CellarPalette,
) -> El {
    let cancel_key = ctx.key.to_owned();
    let apply_key = ctx.key.to_owned();
    let value = editor.clone();
    row()
        .h(p.px(40.))
        .items_center()
        .justify_end()
        .gap(p.px(6.))
        .px(p.px(8.))
        .border(1.0, p.border_divider)
        .child(action_button(
            &format!("{key}-cancel"),
            "Cancel",
            false,
            p,
            move |app| close(app, &cancel_key),
        ))
        .child(action_button(
            &format!("{key}-apply"),
            "Apply",
            true,
            p,
            move |app| {
                let time = grid_mut(app, &apply_key)
                    .and_then(|grid| grid.date_draft.clone())
                    .unwrap_or_default();
                if let Some(value) = value.value(&time) {
                    super::editing::cancel_edit(app, &apply_key);
                    super::editing::set_cell_value(app, &apply_key, position, Some(value));
                }
                close(app, &apply_key);
            },
        ))
}

fn action_button(
    key: &str,
    label: &str,
    primary: bool,
    p: &CellarPalette,
    on_press: impl Fn(&mut CellarApp) + 'static,
) -> El {
    row()
        .key(key.to_owned())
        .h(p.px(24.))
        .px(p.px(10.))
        .center()
        .radius(p.px(4.))
        .border(1.0, if primary { p.accent } else { p.border })
        .fill(if primary { p.accent } else { p.panel_raised })
        .cursor(rune::Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(label.to_owned())
                .font(TextStyle::new(
                    p.px(11.5),
                    if primary { 500. } else { 400. },
                ))
                .color(if primary { p.accent_fg } else { p.fg_secondary }),
        )
}

/// Dismisses the calendar and the inline editor together.
pub fn close(app: &mut CellarApp, key: &str) {
    super::editing::cancel_edit(app, key);
    if let Some(grid) = grid_mut(app, key) {
        grid.date_popover = None;
        grid.date_draft = None;
    }
    extras::with(key, |extras| {
        extras.date_editor = None;
    });
}
