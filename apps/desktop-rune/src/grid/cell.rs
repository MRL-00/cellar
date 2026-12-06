//! One data cell: its state tint, text or rich summary, the inline editor, and
//! the handlers that drive grid selection, editing, and popovers.

use std::collections::{BTreeMap, BTreeSet};

use cellar_app_core::grid::json::{JsonLayout, JsonToken, highlight_json};
use cellar_app_core::grid::rich_format::{
    INLINE_ARRAY_CHIPS, INLINE_BYTES, INLINE_JSON_LIMIT, array_overflow, empty_array_label,
    format_byte_size, geometry_label, is_array_type, is_geometry_type, parse_pg_array,
};
use cellar_app_core::grid::row_format::{
    CellState, cell_background, cell_foreground, displayed_cell, row_background,
};
use cellar_app_core::grid::selection_helpers::CellPosition;
use cellar_core::value::CellValue;
use rune::{Color, El, Key, KeyEvent, TextStyle, Tx, el, icon, row, text};
use rune_kit::{Cell, Kit, TextInput};

use cellar_app_core::grid::date_picker_model::date_editor_kind;

use crate::assets::{EXPAND, TYPE_CALENDAR, TYPE_KEY, TYPE_LINK};
use crate::state::CellarApp;
use crate::state::workspace_ui::TableGridState;
use crate::theme::CellarPalette;

use super::extras;
use super::util::grid_mut;

/// Everything one cell needs, gathered once per rendered row.
pub struct CellCtx<'a> {
    pub app: &'a CellarApp,
    pub key: &'a str,
    pub grid: &'a TableGridState,
    pub pending: &'a BTreeMap<(usize, usize), Option<String>>,
    pub inserted: &'a BTreeSet<usize>,
    pub deleted: &'a BTreeSet<usize>,
    pub foreign_keys: &'a BTreeSet<usize>,
    pub foreign_key_unavailable: &'a BTreeSet<usize>,
    pub editable: bool,
    pub null_display: &'a str,
    pub stripe: bool,
}

impl<'a> CellCtx<'a> {
    pub fn palette(&self) -> &'a CellarPalette {
        &self.app.theme.palette
    }

    pub fn kit(&self) -> &'a Kit {
        &self.app.theme.kit
    }

    /// The cell's value, if the row and column still exist.
    pub fn value(&self, row_index: usize, column: usize) -> Option<&'a CellValue> {
        self.grid.rows.get(row_index)?.get(column)
    }

    pub fn data_type(&self, column: usize) -> &'a str {
        self.grid
            .columns
            .get(column)
            .map_or("", |column| column.data_type.as_str())
    }

    /// Builds the component cell for `row` and the column id `col`.
    pub fn cell(&self, row_index: usize, column: usize) -> Cell {
        Cell::el(self.render(row_index, column))
    }

    fn render(&self, row_index: usize, column: usize) -> El {
        let p = self.palette();
        let position = CellPosition {
            row: row_index,
            column,
        };
        let Some(meta) = self.grid.columns.get(column) else {
            return el();
        };
        let (primary_key, foreign_key) = self
            .grid
            .grid
            .as_ref()
            .map(|editable| editable.column_flags(&meta.name))
            .unwrap_or_default();
        let value = self.value(row_index, column);
        let pending = self.pending.get(&(row_index, column)).cloned();
        let (display, is_null) = displayed_cell(value, pending.clone(), self.null_display);
        let inserted = self.inserted.contains(&row_index);
        let deleted = self.deleted.contains(&row_index);
        let selected = self
            .grid
            .selection
            .is_some_and(|range| range.contains(position));
        let focused = self.grid.focused_cell == Some(position);
        let state = CellState {
            selected,
            pending: pending.is_some(),
            inserted,
            deleted,
            is_null,
        };
        let background = cell_background(state, row_background(self.stripe, row_index));
        let foreground = cell_foreground(state);
        let fill = if selected {
            crate::theme::opaque_over(p.panel, token_color(background, p))
        } else {
            token_color(background, p)
        };

        let mut cell = row()
            .key(format!("{}-cell-{row_index}-{column}", self.key))
            .w_full()
            .h_full()
            .px(p.px(8.))
            .items_center()
            .gap(p.px(5.))
            .fill(fill);
        if focused {
            cell = cell.border(1.0, p.accent);
        }

        let editing = self.editable && self.grid.editing_cell == Some(position);
        let content = if editing {
            editor(self, row_index, column)
        } else if deleted || pending.is_some() {
            text(display.clone())
                .font(TextStyle::new(p.px(12.), 400.).mono())
                .color(token_color(foreground, p))
                .truncate()
        } else {
            rich_content(self, row_index, column, &display, is_null, selected)
        };
        cell = cell.child(content);

        let is_fk = foreign_key || self.foreign_keys.contains(&column);
        if is_fk && !inserted && !deleted {
            let unavailable = self.foreign_key_unavailable.contains(&column);
            let cell_key = self.key.to_owned();
            let mut badge = icon(if primary_key { &TYPE_KEY } else { &TYPE_LINK }, p.px(10.))
                .color(if unavailable || is_null {
                    p.fg_muted
                } else {
                    p.accent
                })
                .a11y_hidden();
            if !unavailable {
                badge = badge.on_press(move |app: &mut CellarApp| {
                    super::foreign_key::open_at(
                        app,
                        &cell_key,
                        CellPosition {
                            row: row_index,
                            column,
                        },
                    );
                });
            }
            cell = cell.child(badge);
        }

        if self.editable && date_editor_kind(self.data_type(column)).is_some() {
            let date_key = self.key.to_owned();
            cell = cell.child(
                icon(&TYPE_CALENDAR, p.px(10.))
                    .color(p.fg_muted)
                    .a11y_hidden()
                    .on_press(move |app: &mut CellarApp| {
                        super::editing::open_date_popover(app, &date_key, position);
                    }),
            );
        }

        let press_key = self.key.to_owned();
        let edit_key = self.key.to_owned();
        let menu_key = self.key.to_owned();
        let mut cell = cell
            .on_press_tx(move |app: &mut CellarApp, tx: &mut Tx| {
                let extend = tx.mods().shift;
                super::editing::select_cell(app, &press_key, position, extend);
                tx.focus(press_key.clone(), false);
            })
            .on_double_press_tx(move |app: &mut CellarApp, tx: &mut Tx| {
                super::editing::begin_edit(app, &edit_key, position, None, tx);
            })
            .on_secondary_press(move |app: &mut CellarApp, press, _tx| {
                super::editing::select_cell(app, &menu_key, position, false);
                extras::with(&menu_key, |extras| {
                    extras.cell_menu = Some((row_index, column, press));
                });
            });
        if self.grid.date_popover == Some(position) {
            cell = super::date_picker::attach(self, position, cell, true);
        }
        if self.grid.foreign_key_popover == Some(position) {
            cell = super::foreign_key::attach(self, position, cell, true);
        }
        cell
    }
}

fn token_color(token: cellar_app_core::grid::ColorToken, p: &CellarPalette) -> Color {
    use cellar_app_core::grid::ColorToken as T;
    match token {
        T::Panel => p.panel,
        T::PanelMuted => p.panel_muted,
        T::PanelRaised => p.panel_raised,
        T::Fg => p.fg,
        T::FgSecondary => p.fg_secondary,
        T::FgMuted => p.fg_muted,
        T::Accent => p.accent,
        T::AccentSoft => p.accent_soft,
        T::AccentFg => p.accent_fg,
        T::Insert => p.insert,
        T::InsertSoft => p.insert_soft,
        T::UpdateSoft => p.update_soft,
        T::DeleteSoft => p.delete_soft,
        T::Prod => p.prod,
        T::Warn => p.warn,
        T::WarnSoft => p.warn_soft,
        T::GridLine => p.grid_line,
        T::BorderDivider => p.border_divider,
    }
}

pub fn json_color(token: JsonToken, p: &CellarPalette) -> Color {
    match token {
        JsonToken::Key => p.fg,
        JsonToken::String => p.insert,
        JsonToken::Number => p.accent,
        JsonToken::Literal => p.syntax_keyword,
        JsonToken::Punctuation => p.fg_tertiary,
    }
}

/// Builds the row-number gutter cell for `row`. It carries no press handler, so
/// a press on it is the table row's own: selection, Shift range and the
/// secondary modifier all behave as on any other part of the row.
pub fn gutter_cell(grid: &TableGridState, p: &CellarPalette, row_index: usize) -> Cell {
    let selected = grid.selected_rows.contains(&row_index);
    let focused = grid.focused_cell.map(|cell| cell.row) == Some(row_index);
    let base = if selected { p.accent } else { p.panel };
    let tint = if selected {
        p.accent
    } else {
        match row_background(false, row_index) {
            cellar_app_core::grid::ColorToken::PanelMuted => p.panel_muted,
            _ => p.panel,
        }
    };
    Cell::el(
        row()
            .key(format!("row-num-{row_index}"))
            .w_full()
            .h_full()
            .center()
            .fill(crate::theme::opaque_over(base, tint))
            .child(
                text((row_index + 1).to_string())
                    .font(TextStyle::new(p.px(11.), 400.).mono())
                    .color(if selected {
                        p.accent_fg
                    } else if focused {
                        p.fg_secondary
                    } else {
                        p.fg_muted
                    }),
            ),
    )
}

fn editor(ctx: &CellCtx<'_>, row_index: usize, column: usize) -> El {
    let p = ctx.palette();
    let k = ctx.kit();
    let key = ctx.key.to_owned();
    let Some(edit) = ctx.grid.inline_edit.as_ref() else {
        return el();
    };
    let edit_key = super::editing::editor_key(ctx.key, row_index, column);
    let input = TextInput::new(edit)
        .plain()
        .width(None)
        .height(p.px(20.))
        .text_style(TextStyle::new(p.px(12.), 400.).mono())
        .selection_color(p.selection)
        .on_edit(move |app: &mut CellarApp| {
            grid_mut(app, &key)
                .and_then(|grid| grid.inline_edit.as_mut())
                .expect("the inline editor is mounted while it is open")
        })
        .on_submit({
            let key = ctx.key.to_owned();
            move |app: &mut CellarApp, tx: &mut Tx| {
                super::editing::commit_edit(app, &key);
                tx.focus(key.clone(), false);
            }
        })
        .on_key({
            let key = ctx.key.to_owned();
            move |app: &mut CellarApp, event: &KeyEvent, tx: &mut Tx| match event.key {
                Key::Escape => {
                    super::editing::cancel_edit(app, &key);
                    tx.focus(key.clone(), false);
                    true
                }
                _ => false,
            }
        })
        .build(k);
    row()
        .key(edit_key)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .items_center()
        .fill(p.panel_raised)
        .child(input)
}

/// Keys the editor lets bubble: Enter commits, Escape cancels; everything else
/// belongs to the text field.
pub fn handle_editor_key(app: &mut CellarApp, key: &str, event: &KeyEvent, tx: &mut Tx) -> bool {
    match event.key {
        Key::Enter => {
            super::editing::commit_edit(app, key);
            tx.focus(key.to_owned(), false);
            true
        }
        Key::Escape => {
            super::editing::cancel_edit(app, key);
            tx.focus(key.to_owned(), false);
            true
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Rich content
// ---------------------------------------------------------------------------------------------

/// A rich cell's summary kind, classified from the value and column type only so
/// painting a cell never clones a row.
pub enum RichKind {
    Json,
    Bytes { head: String, size: String },
    Array { values: Vec<String>, raw: String },
    Geometry { label: String },
}

pub fn classify(value: &CellValue, data_type: &str) -> Option<RichKind> {
    let kind = data_type.to_ascii_lowercase();
    match value {
        CellValue::Json(_) => Some(RichKind::Json),
        CellValue::Bytes(bytes) => {
            let head = bytes
                .iter()
                .take(INLINE_BYTES)
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let ellipsis = if bytes.len() > INLINE_BYTES {
                "…"
            } else {
                ""
            };
            Some(RichKind::Bytes {
                head: format!("\\x{head}{ellipsis}"),
                size: format_byte_size(bytes.len()),
            })
        }
        CellValue::Text(text) if is_array_type(&kind) => Some(RichKind::Array {
            values: parse_pg_array(text),
            raw: text.clone(),
        }),
        CellValue::Text(text) if is_geometry_type(&kind) => Some(RichKind::Geometry {
            label: geometry_label(text),
        }),
        _ => None,
    }
}

fn rich_content(
    ctx: &CellCtx<'_>,
    row_index: usize,
    column: usize,
    display: &str,
    is_null: bool,
    selected: bool,
) -> El {
    let p = ctx.palette();
    let mono = TextStyle::new(p.px(12.), 400.).mono();
    let mut line = row().min_w(0.0).items_center().gap(p.px(4.));
    let position = CellPosition {
        row: row_index,
        column,
    };
    let open = ctx.grid.rich_popover == Some(position);
    let kind = ctx
        .value(row_index, column)
        .and_then(|value| classify(value, ctx.data_type(column)));

    if let Some(kind) = kind {
        match kind {
            RichKind::Json => {
                if let Some(CellValue::Json(value)) = ctx.value(row_index, column) {
                    let highlighted = highlight_json(value, JsonLayout::Inline, INLINE_JSON_LIMIT);
                    line = line.child(
                        text(highlighted.text)
                            .font(mono)
                            .color(p.syntax_keyword)
                            .truncate(),
                    );
                }
            }
            RichKind::Bytes { head, size } => {
                line = line
                    .child(text(head).font(mono).color(p.fg).truncate())
                    .child(
                        text(size)
                            .font(TextStyle::new(p.px(11.), 400.).mono())
                            .color(p.fg_muted),
                    );
            }
            RichKind::Array { values, raw } => {
                if values.is_empty() {
                    line = line.child(
                        text(empty_array_label(&raw))
                            .font(mono)
                            .color(p.fg_muted)
                            .truncate(),
                    );
                } else {
                    let overflow = array_overflow(&values);
                    for value in values.iter().take(INLINE_ARRAY_CHIPS) {
                        line = line.child(array_chip(value, p));
                    }
                    if overflow > 0 {
                        line = line.child(
                            text(format!("+{overflow}"))
                                .font(TextStyle::new(p.px(11.), 400.).mono())
                                .color(p.fg_muted),
                        );
                    }
                }
            }
            RichKind::Geometry { label } => {
                line = line.child(text("◈").font(mono).color(p.accent)).child(
                    text(label)
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(p.fg_secondary),
                );
            }
        }
        let open_key = ctx.key.to_owned();
        let mut badge = icon(&EXPAND, p.px(9.))
            .color(if open { p.accent } else { p.fg_muted })
            .a11y_hidden()
            .on_press(move |app: &mut CellarApp| {
                if let Some(grid) = grid_mut(app, &open_key) {
                    grid.rich_popover = Some(position);
                    grid.date_popover = None;
                    grid.foreign_key_popover = None;
                }
            });
        if !open {
            badge = badge.opacity(if selected { 1.0 } else { 0.55 });
        }
        line = line.child(el().grow(1.0)).child(badge);
        return super::rich::attach(ctx, position, line, open);
    }

    let color = if is_null { p.fg_muted } else { p.fg_secondary };
    let style = if is_null { mono.italic() } else { mono };
    row().child(text(display.to_owned()).font(style).color(color).truncate())
}

fn array_chip(value: &str, p: &CellarPalette) -> El {
    row()
        .max_w(p.px(140.))
        .px(p.px(4.))
        .radius(p.px(3.))
        .border(1.0, p.border_divider)
        .fill(p.panel_raised)
        .child(
            text(value.to_owned())
                .font(TextStyle::new(p.px(11.), 400.).mono())
                .color(p.fg_secondary)
                .truncate(),
        )
}
