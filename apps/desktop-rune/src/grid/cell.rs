//! One data cell: its state tint, single-line text or rich summary, the inline
//! editor, and the handlers that drive grid selection, editing, and popovers.

use std::collections::{BTreeMap, BTreeSet};

use cellar_app_core::grid::ColorToken;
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
use rune::{Color, El, Key, KeyEvent, Span, TextStyle, Tx, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use cellar_app_core::grid::date_picker_model::date_editor_kind;

use crate::assets::{EXPAND, TYPE_CALENDAR, TYPE_KEY, TYPE_LINK};
use crate::state::CellarApp;
use crate::state::workspace_ui::TableGridState;
use crate::theme::CellarPalette;

use super::extras;
use super::util::grid_mut;

/// Text longer than this is not probed for JSON, so painting stays bounded.
const JSON_PROBE_LIMIT: usize = 4096;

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

    /// The cell element for `row_index` and `column`. The caller sizes it to the
    /// column; everything else about the cell's furniture lives here.
    pub fn render(&self, row_index: usize, column: usize) -> El {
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

        // Every cell carries the column rule on its left and strict clipping, so
        // a long value can never bleed into its neighbour.
        let mut cell = row()
            .key(format!("{}-cell-{row_index}-{column}", self.key))
            .w_full()
            .h_full()
            .shrink()
            .items_center()
            .gap(p.px(5.))
            .px(p.px(8.))
            .clip_soft(0.0)
            .border_sides([0.0, 0.0, 0.0, 1.0], p.grid_line)
            .fill(fill);
        if focused {
            cell = cell.outline(1.0, -1.0, p.accent);
        }

        let editing = self.editable && self.grid.editing_cell == Some(position);
        let content = if editing {
            editor(self, row_index, column)
        } else if deleted || pending.is_some() {
            single_line(display.clone(), p, token_color(foreground, p))
        } else {
            rich_content(self, row_index, column, &display, is_null, selected, value)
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

/// Maps a shared colour token onto the live palette.
pub fn token_color(token: ColorToken, p: &CellarPalette) -> Color {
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

/// The JSON token palette, shared with the expanded viewer.
pub fn json_color(token: JsonToken, p: &CellarPalette) -> Color {
    match token {
        JsonToken::Key => p.fg,
        JsonToken::String => p.insert,
        JsonToken::Number => p.accent,
        JsonToken::Literal => p.syntax_keyword,
        JsonToken::Punctuation => p.fg_tertiary,
    }
}

/// Builds the row-number gutter cell for `row`: a panel column with the gutter's
/// right rule, its index right-aligned, and an accent fill while selected.
pub fn gutter_cell(grid: &TableGridState, p: &CellarPalette, row_index: usize) -> El {
    let selected = grid.selected_rows.contains(&row_index);
    let focused = grid.focused_cell.map(|cell| cell.row) == Some(row_index);
    let base = if selected { p.accent } else { p.panel };
    let tint = if selected {
        p.accent
    } else {
        match row_background(false, row_index) {
            ColorToken::PanelMuted => p.panel_muted,
            _ => p.panel,
        }
    };
    row()
        .key(format!("row-num-{row_index}"))
        .w(super::util::GUTTER_WIDTH)
        .h_full()
        .shrink()
        .items_center()
        .justify_end()
        .pr(p.px(6.))
        .clip_soft(0.0)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.grid_line)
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
        )
}

/// A single-line cell value: clipped and elided rather than wrapped.
fn single_line(value: String, p: &CellarPalette, color: Color) -> El {
    text(inline_control(value))
        .font(TextStyle::new(p.px(12.), 400.).mono())
        .color(color)
        .truncate()
        .shrink()
        .min_w(0.0)
}

/// Collapses line breaks so no cell shows raw control glyphs.
fn inline_control(value: String) -> String {
    if !value.contains(['\n', '\r', '\t']) {
        return value;
    }
    value
        .replace("\r\n", "⏎")
        .replace(['\n', '\r'], "⏎")
        .replace('\t', " ")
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

/// Whether a text column's value should read as JSON in the cell.
fn json_text(value: &CellValue) -> Option<&serde_json::Value> {
    match value {
        CellValue::Json(value) => Some(value),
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
    value: Option<&CellValue>,
) -> El {
    let p = ctx.palette();
    let mono = TextStyle::new(p.px(12.), 400.).mono();
    let mut line = row()
        .grow(1.0)
        .min_w(0.0)
        .shrink()
        .items_center()
        .gap(p.px(4.));
    let position = CellPosition {
        row: row_index,
        column,
    };
    let open = ctx.grid.rich_popover == Some(position);
    let kind = value.and_then(|value| classify(value, ctx.data_type(column)));

    if let Some(kind) = kind {
        match kind {
            RichKind::Json => {
                if let Some(json) = value.and_then(json_text) {
                    line = line.child(json_text_el(json, p));
                }
            }
            RichKind::Bytes { head, size } => {
                line = line
                    .child(
                        text(head)
                            .font(mono)
                            .color(p.fg)
                            .truncate()
                            .shrink()
                            .min_w(0.0),
                    )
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
                            .truncate()
                            .shrink()
                            .min_w(0.0),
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
                        .color(p.fg_secondary)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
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

    // A text column holding JSON reads as JSON, inline and highlighted.
    if let Some(CellValue::Text(raw)) = value
        && raw.len() <= JSON_PROBE_LIMIT
    {
        let trimmed = raw.trim_start();
        let looks_json = trimmed.starts_with('{') || trimmed.starts_with('[');
        if looks_json && let Ok(json) = serde_json::from_str::<serde_json::Value>(raw) {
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
            return super::rich::attach(
                ctx,
                position,
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .shrink()
                    .items_center()
                    .gap(p.px(4.))
                    .child(json_text_el(&json, p))
                    .child(el().grow(1.0))
                    .child(badge),
                open,
            );
        }
    }

    let color = match value {
        Some(CellValue::Bool(true)) => p.insert,
        Some(CellValue::Bool(false)) => p.prod,
        _ if is_null => p.fg_muted,
        _ => p.fg_secondary,
    };
    let style = if is_null { mono.italic() } else { mono };
    row().grow(1.0).min_w(0.0).shrink().items_center().child(
        text(inline_control(display.to_owned()))
            .font(style)
            .color(color)
            .truncate()
            .shrink()
            .min_w(0.0),
    )
}

/// One line of highlighted JSON, elided as a whole so the tokens stay aligned.
fn json_text_el(value: &serde_json::Value, p: &CellarPalette) -> El {
    let highlighted = highlight_json(value, JsonLayout::Inline, INLINE_JSON_LIMIT);
    let spans = highlighted
        .spans
        .iter()
        .map(|(range, token)| Span::new(range.start, range.end).color(json_color(*token, p)))
        .collect::<Vec<_>>();
    text(highlighted.text)
        .font(TextStyle::new(p.px(12.), 400.).mono())
        .color(p.fg_secondary)
        .spans(spans)
        .nowrap()
        .truncate()
        .shrink()
        .min_w(0.0)
}

fn array_chip(value: &str, p: &CellarPalette) -> El {
    row()
        .max_w(p.px(140.))
        .shrink()
        .px(p.px(4.))
        .radius(p.px(3.))
        .border(1.0, p.border_divider)
        .fill(p.panel_raised)
        .child(
            text(value.to_owned())
                .font(TextStyle::new(p.px(11.), 400.).mono())
                .color(p.fg_secondary)
                .truncate()
                .min_w(0.0),
        )
}
