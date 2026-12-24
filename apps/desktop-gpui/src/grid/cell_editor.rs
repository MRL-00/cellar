//! The inline editor that opens over a cell, with its date and time picker.
use chrono::Datelike as _;
use gpui::{prelude::*, Context, Focusable as _, Window};
use gpui_component::input::{InputEvent, InputState};

use super::{
    date_picker::{self, date_editor_kind, DateEditor},
    row::cell_edit_text,
    ActiveEditor, CellPosition, DataGrid, EditableGrid,
};

impl DataGrid {
    /// Opens the inline editor on `position`, prefilled with `initial` when
    /// given, otherwise with the cell's current (pending or original) value.
    pub(super) fn begin_edit(
        &mut self,
        position: CellPosition,
        initial: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reloading || !self.editable.as_ref().is_some_and(EditableGrid::can_edit) {
            return;
        }
        self.commit_editor(cx);
        let current = initial.unwrap_or_else(|| {
            self.editable
                .as_ref()
                .and_then(|editable| editable.display_value(position.row, position.column))
                .flatten()
                .or_else(|| {
                    self.result
                        .rows
                        .get(position.row)
                        .and_then(|row| row.get(position.column))
                        .map(cell_edit_text)
                })
                .unwrap_or_default()
        });
        let date = self
            .result
            .columns
            .get(position.column)
            .and_then(|column| date_editor_kind(&column.data_type))
            .map(|kind| DateEditor::new(kind, &current));
        let time = date.as_ref().and_then(|date| {
            date.kind.has_time().then(|| {
                cx.new(|cx| {
                    InputState::new(window, cx).default_value(date_picker::parse_time(&current))
                })
            })
        });
        let state = cx.new(|cx| InputState::new(window, cx).default_value(current));
        // Enter bubbles from the input to `DataGrid::key_down`, which owns
        // commit-on-Enter; only blur needs a subscription.
        if date.is_none() {
            cx.subscribe_in(&state, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Blur) {
                    this.commit_editor(cx);
                }
            })
            .detach();
        }
        window.focus(&state.focus_handle(cx));
        self.selection = Some(position);
        self.selection_anchor = Some(position);
        self.selecting_cells = false;
        self.clear_row_selection();
        self.active_editor = Some(ActiveEditor {
            position,
            state,
            date,
            time,
        });
        cx.notify();
    }

    pub(super) fn select_editor_date(&mut self, date: chrono::NaiveDate, cx: &mut Context<Self>) {
        if let Some(editor) = self
            .active_editor
            .as_mut()
            .and_then(|editor| editor.date.as_mut())
        {
            editor.selected = Some(date);
            editor.month = date.with_day(1).expect("valid date has a first day");
            cx.notify();
        }
    }

    pub(super) fn shift_editor_month(&mut self, delta: i32, cx: &mut Context<Self>) {
        if let Some(editor) = self
            .active_editor
            .as_mut()
            .and_then(|editor| editor.date.as_mut())
        {
            editor.shift_month(delta);
            cx.notify();
        }
    }

    pub(super) fn apply_date_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.active_editor.take() else {
            return;
        };
        let Some(date) = editor.date else {
            self.active_editor = Some(editor);
            self.commit_editor(cx);
            return;
        };
        let time = editor.time.as_ref().map_or_else(
            || "00:00:00".to_owned(),
            |state| state.read(cx).value().to_string(),
        );
        let value = date.value(&time);
        if let Some(editable) = &mut self.editable {
            self.edit_error = editable
                .set_value(
                    editor.position.row,
                    editor.position.column,
                    value,
                    &self.result,
                )
                .err();
        }
        cx.notify();
    }

    pub(super) fn cancel_editor(&mut self, cx: &mut Context<Self>) {
        self.active_editor = None;
        cx.notify();
    }

    pub(super) fn commit_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.active_editor.take() else {
            return;
        };
        let value = editor.state.read(cx).value().to_string();
        if let Some(editable) = &mut self.editable {
            self.edit_error = editable
                .set_value(
                    editor.position.row,
                    editor.position.column,
                    Some(value),
                    &self.result,
                )
                .err();
        }
        cx.notify();
    }
}
