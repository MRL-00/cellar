//! Mouse handling for the painted grid. Cells are not elements, so a position
//! is turned into a row and column here.
use gpui::{ClickEvent, Context, MouseDownEvent, MouseMoveEvent, Pixels, Point, Window};

use super::{
    paint::{CELL_PADDING, LINK_WIDTH},
    rich, CellPosition, DataGrid, ROW_NUMBER_WIDTH,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GridHit {
    RowNumber(usize),
    Cell(CellPosition),
}

impl DataGrid {
    pub(super) fn hit(&self, position: Point<Pixels>) -> Option<GridHit> {
        let rows = self.vertical_scroll.0.borrow().base_handle.clone();
        // The list moves with the horizontal scroll; the viewport does not.
        let (body, viewport) = (rows.bounds(), self.horizontal_scroll.bounds());
        let y = f32::from(position.y - body.top());
        if y < 0. || position.y >= body.bottom() || !viewport.contains(&position) {
            return None;
        }
        let row = ((y - f32::from(rows.offset().y)) / crate::theme::row_height()) as usize;
        if row >= self.result.rows.len() {
            return None;
        }
        if f32::from(position.x - viewport.left()) < ROW_NUMBER_WIDTH {
            return Some(GridHit::RowNumber(row));
        }
        let mut left = ROW_NUMBER_WIDTH;
        let x = f32::from(position.x - body.left());
        let column = self.column_widths.iter().position(|width| {
            left += width;
            x < left
        })?;
        Some(GridHit::Cell(CellPosition { row, column }))
    }

    /// The foreign-key cell whose arrow is at `position`, when it leads
    /// somewhere.
    fn link_at(&self, position: Point<Pixels>) -> Option<CellPosition> {
        let Some(GridHit::Cell(cell)) = self.hit(position) else {
            return None;
        };
        let editable = self.editable.as_ref()?;
        let name = &self.result.columns.get(cell.column)?.name;
        let linked = editable.column_flags(name).1
            && !editable
                .foreign_key_unavailable_columns(&self.result)
                .contains(&cell.column);
        let left = ROW_NUMBER_WIDTH + super::width_sum(&self.column_widths, 0..cell.column);
        let x = f32::from(position.x - self.vertical_scroll.0.borrow().base_handle.bounds().left());
        (linked && (0. ..CELL_PADDING + LINK_WIDTH).contains(&(x - left))).then_some(cell)
    }

    pub(super) fn body_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pressed_link = self.link_at(event.position);
        match self.hit(event.position) {
            Some(GridHit::RowNumber(row)) => self.select_row(
                row,
                event.modifiers.secondary(),
                event.modifiers.shift,
                window,
                cx,
            ),
            Some(GridHit::Cell(position)) if event.click_count >= 2 && self.can_edit() => {
                // The grid root's focus-on-mouse-down runs after this listener
                // in the bubble phase and would pull focus back off the
                // freshly focused cell input.
                window.prevent_default();
                self.begin_edit(position, None, window, cx);
            }
            Some(GridHit::Cell(position)) => {
                self.select(position, event.modifiers.shift, window, cx)
            }
            None => {}
        }
    }

    pub(super) fn body_click(
        &mut self,
        event: &ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pressed = self.pressed_link.take();
        if let Some(cell) = pressed.filter(|_| self.link_at(event.position()) == pressed) {
            self.open_foreign_key_cell(cell.row, cell.column, cx);
        }
    }

    pub(super) fn body_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hit = self.hit(event.position);
        if event.dragging() {
            if let Some(GridHit::Cell(position)) = hit {
                self.extend_cell_selection(position, cx);
            }
        } else {
            self.finish_cell_selection(cx);
        }
        self.set_hovered(hit, cx);
    }

    /// Repaints only when the pointer reaches another row, or enters or leaves
    /// a cell that shows an expand button.
    pub(super) fn set_hovered(&mut self, hovered: Option<GridHit>, cx: &mut Context<Self>) {
        if self.hovered == hovered {
            return;
        }
        let row = |hit: Option<GridHit>| match hit? {
            GridHit::RowNumber(row) => Some(row),
            GridHit::Cell(position) => Some(position.row),
        };
        let changed = row(self.hovered) != row(hovered)
            || self.expandable(self.hovered) != self.expandable(hovered);
        self.hovered = hovered;
        if changed {
            cx.notify();
        }
    }

    pub(super) fn expandable(&self, hit: Option<GridHit>) -> Option<CellPosition> {
        let Some(GridHit::Cell(position)) = hit else {
            return None;
        };
        let value = self.result.rows.get(position.row)?.get(position.column)?;
        let data_type = &self.result.columns.get(position.column)?.data_type;
        let edited = self
            .editable
            .as_ref()
            .is_some_and(|grid| grid.display_value(position.row, position.column).is_some());
        (!edited && rich::kind(value, data_type).is_some()).then_some(position)
    }
}
