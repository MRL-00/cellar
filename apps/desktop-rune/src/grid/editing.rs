//! Grid selection, inline editing, clipboard actions, and row mutations.
//!
//! Every action here takes the grid's retained key and mutates
//! [`cellar_app_core::grid::editing::EditableGrid`] through [`CellarApp`], so a
//! toolbar button, a context-menu item, and a keystroke all share one path.

use std::collections::BTreeSet;

use cellar_app_core::grid::date_picker_model::{DateEditor, date_editor_kind, parse_time};
use cellar_app_core::grid::editing::{
    clipboard_json_rows, clipboard_rows, without_matching_header,
};
use cellar_app_core::grid::keyboard_action::{GridKeyAction, grid_key_action};
use cellar_app_core::grid::selection_helpers::{CellPosition, CellRange};
use cellar_core::value::CellValue;
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::state::CellarApp;
use crate::state::workspace_ui::tab_key;

use super::extras;
use super::util::{grid_by_key, grid_mut, row_id, tab_id_of};

/// The anchor a shift-extended cell range grows from: the corner of the
/// current range that is not the focused cell.
pub fn cell_anchor(
    selection: Option<CellRange>,
    focused: Option<CellPosition>,
) -> Option<CellPosition> {
    let selection = selection?;
    let focused = focused?;
    Some(if focused == selection.end {
        selection.start
    } else {
        selection.end
    })
}

/// Focuses a cell, extending from the anchor when `extend` is set.
pub fn select_cell(app: &mut CellarApp, key: &str, position: CellPosition, extend: bool) {
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let anchor = if extend {
        cell_anchor(grid.selection, grid.focused_cell).unwrap_or(position)
    } else {
        position
    };
    grid.selection = Some(CellRange::between(anchor, position));
    grid.focused_cell = Some(position);
    grid.selected_rows.clear();
    grid.editing_cell = None;
    grid.inline_edit = None;
    super::extras::with(key, |extras| extras.clear_menus());
}

/// Row-gutter selection: plain click replaces, `additive` toggles, `range`
/// extends from the far end of the contiguous selection.
pub fn select_row(app: &mut CellarApp, key: &str, row: usize, additive: bool, range: bool) {
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    if range {
        let anchor = row_anchor(&grid.selected_rows, grid.focused_cell.map(|cell| cell.row));
        let anchor = anchor.unwrap_or(row);
        grid.selected_rows.clear();
        grid.selected_rows.extend(anchor.min(row)..=anchor.max(row));
    } else if additive {
        if !grid.selected_rows.remove(&row) {
            grid.selected_rows.insert(row);
        }
    } else {
        grid.selected_rows.clear();
        grid.selected_rows.insert(row);
    }
    grid.focused_cell = Some(CellPosition {
        row,
        column: grid.focused_cell.map_or(0, |cell| cell.column),
    });
    grid.selection = None;
    grid.editing_cell = None;
    grid.inline_edit = None;
    super::extras::with(key, |extras| extras.clear_menus());
}

/// The row a shift-extended range grows from: the end of the current
/// contiguous selection that is not the focused row.
fn row_anchor(selected: &BTreeSet<usize>, focused: Option<usize>) -> Option<usize> {
    let first = *selected.first()?;
    let last = *selected.last()?;
    let focused = focused?;
    Some(if focused >= last { first } else { last })
}

/// Clears the row selection (Escape on a multi-row selection).
pub fn clear_row_selection(app: &mut CellarApp, key: &str) {
    if let Some(grid) = grid_mut(app, key) {
        grid.selected_rows.clear();
    }
}

/// Opens the inline editor on `position`, prefilled from `initial` or the
/// cell's current pending/original value.
pub fn begin_edit(
    app: &mut CellarApp,
    key: &str,
    position: CellPosition,
    initial: Option<String>,
    tx: &mut Tx,
) {
    if let Some(editor_key) = open_editor(app, key, position, initial) {
        tx.focus(editor_key, false);
    }
}

/// Opens the inline editor and returns the field's key, without taking focus.
pub fn open_editor(
    app: &mut CellarApp,
    key: &str,
    position: CellPosition,
    initial: Option<String>,
) -> Option<String> {
    let editor_key = editor_key(key, position.row, position.column);
    let grid = grid_mut(app, key)?;
    if !grid
        .grid
        .as_ref()
        .is_some_and(|editable| editable.can_edit())
    {
        return None;
    }
    let current = initial.unwrap_or_else(|| {
        grid.grid
            .as_ref()
            .and_then(|editable| editable.display_value(position.row, position.column))
            .flatten()
            .or_else(|| {
                grid.rows
                    .get(position.row)
                    .and_then(|row| row.get(position.column))
                    .map(cell_edit_text)
            })
            .unwrap_or_default()
    });
    let date_kind = grid
        .columns
        .get(position.column)
        .and_then(|column| date_editor_kind(&column.data_type));
    let time = parse_time(&current);
    grid.inline_edit = Some(TextEdit::new(current.clone()));
    grid.editing_cell = Some(position);
    if date_kind.is_some() {
        grid.date_popover = Some(position);
        grid.date_draft = Some(time.clone());
        extras::with(key, |extras| {
            extras.date_editor = date_kind.map(|kind| DateEditor::new(kind, &current));
        });
    }
    grid.focused_cell = Some(position);
    grid.selection = Some(CellRange::between(position, position));
    grid.selected_rows.clear();
    Some(editor_key)
}

/// Opens the calendar for a date/time cell (the cell's date badge).
pub fn open_date_popover(app: &mut CellarApp, key: &str, position: CellPosition) {
    let _ = open_editor(app, key, position, None);
}

/// The inner text field's key for a cell editor.
pub fn editor_key(key: &str, row: usize, column: usize) -> String {
    format!("{key}-editor-{row}-{column}")
}

/// Commits the open editor into the pending change set.
pub fn commit_edit(app: &mut CellarApp, key: &str) {
    let committed = {
        let Some(grid) = grid_mut(app, key) else {
            return;
        };
        let Some(position) = grid.editing_cell.take() else {
            return;
        };
        let value = grid
            .inline_edit
            .take()
            .map(|edit| edit.text.clone())
            .unwrap_or_default();
        let result = grid.to_result();
        grid.grid
            .as_mut()
            .map(|editable| editable.set_value(position.row, position.column, Some(value), &result))
    };
    let Some(outcome) = committed else {
        return;
    };
    close_date(app, key);
    extras::with(key, |extras| {
        extras.edit_error = outcome.err();
    });
}

/// Cancels the open editor without staging anything.
pub fn cancel_edit(app: &mut CellarApp, key: &str) {
    if let Some(grid) = grid_mut(app, key) {
        grid.editing_cell = None;
        grid.inline_edit = None;
    }
    close_date(app, key);
}

/// Dismisses the calendar and forgets its month cursor.
pub fn close_date(app: &mut CellarApp, key: &str) {
    if let Some(grid) = grid_mut(app, key) {
        grid.date_popover = None;
        grid.date_draft = None;
    }
    extras::with(key, |extras| {
        extras.date_editor = None;
    });
}

/// Stages NULL for the focused cell (Cmd/Ctrl+Backspace).
pub fn set_selected_null(app: &mut CellarApp, key: &str) {
    cancel_edit(app, key);
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let Some(position) = grid.focused_cell else {
        return;
    };
    grid.selected_rows.clear();
    let result = grid.to_result();
    if let Some(editable) = grid.grid.as_mut() {
        let outcome = editable.set_value(position.row, position.column, None, &result);
        extras::with(key, |extras| extras.edit_error = outcome.err());
    }
}

/// Sets one cell to a pending value (the GUID action and paste use this).
pub fn set_cell_value(
    app: &mut CellarApp,
    key: &str,
    position: CellPosition,
    value: Option<String>,
) {
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let result = grid.to_result();
    if let Some(editable) = grid.grid.as_mut() {
        let outcome = editable.set_value(position.row, position.column, value, &result);
        extras::with(key, |extras| extras.edit_error = outcome.err());
    }
}

/// Flipped boolean value for the focused cell, when the column is a boolean.
pub fn toggle_selected_bool(app: &mut CellarApp, key: &str) {
    cancel_edit(app, key);
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let Some(position) = grid.focused_cell else {
        return;
    };
    let Some(column) = grid.columns.get(position.column) else {
        return;
    };
    let kind = column.data_type.to_ascii_lowercase();
    if kind != "bool" && kind != "boolean" {
        extras::with(key, |extras| {
            extras.edit_error = Some("Select a boolean column first".into());
        });
        return;
    }
    let current = grid
        .grid
        .as_ref()
        .and_then(|editable| editable.display_value(position.row, position.column))
        .flatten()
        .and_then(|value| value.parse::<bool>().ok())
        .or_else(
            || match grid.rows.get(position.row)?.get(position.column)? {
                CellValue::Bool(value) => Some(*value),
                _ => None,
            },
        )
        .unwrap_or(false);
    let result = grid.to_result();
    if let Some(editable) = grid.grid.as_mut() {
        let outcome = editable.set_value(
            position.row,
            position.column,
            Some((!current).to_string()),
            &result,
        );
        extras::with(key, |extras| extras.edit_error = outcome.err());
    }
}

/// Reverts the focused cell's pending value (Escape).
pub fn revert_cell(app: &mut CellarApp, key: &str) -> bool {
    let Some(grid) = grid_mut(app, key) else {
        return false;
    };
    let Some(position) = grid.focused_cell else {
        return false;
    };
    let reverted = grid
        .grid
        .as_mut()
        .is_some_and(|editable| editable.revert_cell(position.row, position.column));
    if reverted {
        extras::with(key, |extras| extras.edit_error = None);
    }
    reverted
}

/// Appends an inserted row and opens its first cell for editing.
pub fn add_row(app: &mut CellarApp, key: &str, tx: &mut Tx) {
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let Some(editable) = grid.grid.as_mut() else {
        return;
    };
    let row = grid.rows.len();
    let columns = grid.columns.len();
    editable.insert_row(row);
    grid.rows.push(vec![CellValue::Null; columns]);
    let position = CellPosition { row, column: 0 };
    grid.focused_cell = Some(position);
    grid.selection = Some(CellRange::between(position, position));
    grid.selected_rows.clear();
    if let Some(tab_id) = tab_id_of(key) {
        tx.scroll_into_view_in(tab_key(tab_id), row_id(row));
    }
    begin_edit(app, key, position, None, tx);
}

/// Marks the selected rows (or the focused row) for delete, cancelling a
/// pending insert when that is what the row is.
pub fn delete_selected_rows(app: &mut CellarApp, key: &str) {
    cancel_edit(app, key);
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    if extras::get(key, |extras| extras.edit_error.is_some(), false) {
        return;
    }
    let Some(editable) = grid.grid.as_mut() else {
        return;
    };
    let rows = if grid.selected_rows.is_empty() {
        match grid.focused_cell {
            Some(position) => vec![position.row],
            None => return,
        }
    } else {
        grid.selected_rows.iter().copied().collect::<Vec<_>>()
    };
    let deleted = editable.deleted_rows().into_iter().collect::<BTreeSet<_>>();
    let all_deleted = !rows.is_empty() && rows.iter().all(|row| deleted.contains(row));
    let mut removed = false;
    for &row in rows.iter().rev() {
        if !all_deleted && deleted.contains(&row) {
            continue;
        }
        if editable.toggle_delete(row) {
            grid.rows.remove(row);
            removed = true;
        }
    }
    if removed {
        grid.selection = None;
        grid.focused_cell = None;
        grid.selected_rows.clear();
    }
}

/// Reverts every pending edit and drops the inserted rows.
pub fn revert_all(app: &mut CellarApp, key: &str) {
    cancel_edit(app, key);
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    if let Some(editable) = grid.grid.as_mut() {
        let inserted = editable.clear();
        for row in inserted.into_iter().rev() {
            if row < grid.rows.len() {
                grid.rows.remove(row);
            }
        }
    }
    grid.selection = None;
    grid.focused_cell = None;
    grid.selected_rows.clear();
    extras::with(key, |extras| extras.edit_error = None);
}

/// Moves the focused cell and reveals its row.
pub fn move_focus(
    app: &mut CellarApp,
    key: &str,
    row_delta: isize,
    column_delta: isize,
    tx: &mut Tx,
) {
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    if grid.rows.is_empty() || grid.columns.is_empty() {
        return;
    }
    let current = grid.focused_cell.unwrap_or_default();
    let row = current
        .row
        .saturating_add_signed(row_delta)
        .min(grid.rows.len() - 1);
    let column = current
        .column
        .saturating_add_signed(column_delta)
        .min(grid.columns.len() - 1);
    let position = CellPosition { row, column };
    grid.focused_cell = Some(position);
    grid.selection = Some(CellRange::between(position, position));
    grid.selected_rows.clear();
    if let Some(tab_id) = tab_id_of(key) {
        tx.scroll_into_view_in(tab_key(tab_id), row_id(row));
    }
}

// ---------------------------------------------------------------------------------------------
// Keyboard
// ---------------------------------------------------------------------------------------------

/// The rune key as the shared keyboard map names it.
fn key_name(event: &KeyEvent) -> Option<&str> {
    Some(match &event.key {
        Key::Enter => "enter",
        Key::Escape => "escape",
        Key::Backspace => "backspace",
        Key::Delete => "delete",
        Key::Left => "left",
        Key::Right => "right",
        Key::Up => "up",
        Key::Down => "down",
        Key::Command('c') => "c",
        Key::Command('v') => "v",
        Key::Command('s') => "s",
        Key::Command('z') => "z",
        Key::Command('g') => "g",
        Key::Text(text) => match text.as_str() {
            "c" | "C" => "c",
            "v" | "V" => "v",
            "s" | "S" => "s",
            "z" | "Z" => "z",
            "g" | "G" => "g",
            _ => return None,
        },
        _ => return None,
    })
}

/// Routes a key press through the shared grid map. Returns whether the grid
/// consumed it.
pub fn handle_key(app: &mut CellarApp, key: &str, event: &KeyEvent, tx: &mut Tx) -> bool {
    if app.modals.commit_review.is_some() {
        return false;
    }
    let Some(name) = key_name(event) else {
        return false;
    };
    let Some(action) = grid_key_action(name, event.mods.cmd, event.mods.shift) else {
        return false;
    };
    let editing =
        super::util::grid_by_key(app, key).is_some_and(|grid| grid.editing_cell.is_some());
    if editing {
        return super::cell::handle_editor_key(app, key, event, tx);
    }
    match action {
        GridKeyAction::Copy => copy_selection(app, key, tx),
        GridKeyAction::Paste => paste_selection(app, key, tx),
        GridKeyAction::Review => {
            if let Some(tab_id) = tab_id_of(key) {
                app.build_commit_preview(tab_id);
            }
        }
        GridKeyAction::RevertAll => revert_all(app, key),
        GridKeyAction::SetNull => set_selected_null(app, key),
        GridKeyAction::NavigateForeignKey => {
            if let Some(position) = super::util::grid_by_key(app, key).and_then(|g| g.focused_cell)
            {
                super::foreign_key::open(app, key, position, tx);
            }
        }
        GridKeyAction::Edit => {
            if let Some(position) = super::util::grid_by_key(app, key).and_then(|g| g.focused_cell)
            {
                begin_edit(app, key, position, None, tx);
            }
        }
        GridKeyAction::CancelOrRevert => {
            let has_editor =
                super::util::grid_by_key(app, key).is_some_and(|grid| grid.editing_cell.is_some());
            if has_editor {
                cancel_edit(app, key);
            } else if super::util::grid_by_key(app, key)
                .is_some_and(|grid| !grid.selected_rows.is_empty())
            {
                clear_row_selection(app, key);
            } else {
                revert_cell(app, key);
            }
        }
        GridKeyAction::ClearOrDelete => {
            let rows_selected = super::util::grid_by_key(app, key)
                .is_some_and(|grid| !grid.selected_rows.is_empty());
            if rows_selected {
                delete_selected_rows(app, key);
            } else if let Some(position) =
                super::util::grid_by_key(app, key).and_then(|g| g.focused_cell)
            {
                begin_edit(app, key, position, Some(String::new()), tx);
            }
        }
        GridKeyAction::Move(row, column) => move_focus(app, key, row, column, tx),
    }
    true
}

// ---------------------------------------------------------------------------------------------
// Clipboard
// ---------------------------------------------------------------------------------------------

/// Copies gutter-selected rows as JSON, or the focused cell block as TSV with a
/// header row.
pub fn copy_selection(app: &mut CellarApp, key: &str, tx: &mut Tx) {
    let Some(grid) = super::util::grid_by_key(app, key) else {
        return;
    };
    if !grid.selected_rows.is_empty() {
        let rows = grid.selected_rows.iter().copied().collect::<Vec<_>>();
        let text = super::export::formatted_rows(app, key, &rows, true);
        if !text.is_empty() {
            tx.copy(text);
        }
        return;
    }
    let Some(selection) = grid.selection else {
        return;
    };
    let text = super::export::formatted_cell_block(
        app,
        key,
        selection.start.row..selection.end.row + 1,
        selection.start.column..selection.end.column + 1,
        cellar_runtime::export::ExportFormat::Tsv,
        true,
        true,
    );
    if !text.is_empty() {
        tx.copy(text);
    }
}

/// Pastes a TSV matrix (or JSON rows) starting at the focused cell.
pub fn paste_selection(app: &mut CellarApp, key: &str, tx: &mut Tx) {
    let Some(grid) = grid_mut(app, key) else {
        return;
    };
    let Some(start) = grid.focused_cell else {
        return;
    };
    if !grid
        .grid
        .as_ref()
        .is_some_and(|editable| editable.can_edit())
    {
        return;
    }
    let result = grid.to_result();
    let headers = cellar_runtime::export::unique_column_names(&result)
        .into_iter()
        .skip(start.column)
        .collect::<Vec<_>>();
    let named = headers.iter().cloned().enumerate().collect::<Vec<_>>();
    let row_count = grid.rows.len();
    let column_count = grid.columns.len();
    extras::with(key, |extras| extras.edit_error = None);
    let row_key = key.to_owned();
    tx.read_clipboard(move |app: &mut CellarApp, content, _| {
        let text = content.text();
        let Some(grid) = grid_mut(app, &row_key) else {
            return;
        };
        let Some(editable) = grid.grid.as_mut() else {
            return;
        };
        let rows = if let Some(rows) = clipboard_json_rows(text, &named) {
            rows
        } else {
            without_matching_header(clipboard_rows(text), &headers)
                .into_iter()
                .map(|row| row.into_iter().enumerate().collect())
                .collect()
        };
        for (row_offset, values) in rows.into_iter().enumerate() {
            let row = start.row.saturating_add(row_offset);
            if row >= row_count {
                break;
            }
            for (column_offset, value) in values {
                let column = start.column.saturating_add(column_offset);
                if column >= column_count {
                    continue;
                }
                if let Err(error) = editable.set_value(row, column, Some(value), &result) {
                    extras::with(&row_key, |extras| extras.edit_error = Some(error));
                    return;
                }
            }
        }
    });
}

/// The text an edit starts from, matching the classic grid's edit format.
pub fn cell_edit_text(value: &CellValue) -> String {
    match value {
        CellValue::Null => String::new(),
        CellValue::Bytes(value) => {
            let mut text = String::from("\\x");
            for byte in value {
                text.push_str(&format!("{byte:02x}"));
            }
            text
        }
        value => cellar_app_core::grid::row_format::cell_text(value, "NULL"),
    }
}

/// The text a cell's own value holds, for the cell menu's copy action.
pub fn cell_edit_text_at(app: &CellarApp, key: &str, position: CellPosition) -> String {
    let Some(grid) = grid_by_key(app, key) else {
        return String::new();
    };
    if let Some(value) = grid
        .grid
        .as_ref()
        .and_then(|editable| editable.display_value(position.row, position.column))
    {
        return value.unwrap_or_default();
    }
    grid.rows
        .get(position.row)
        .and_then(|row| row.get(position.column))
        .filter(|value| !value.is_null())
        .map(cell_edit_text)
        .unwrap_or_default()
}
