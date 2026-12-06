//! Grid selection state machines: the focused cell, the drag range, and the
//! row gutter's multi-select.

use std::collections::BTreeSet;

/// A cell address inside a loaded result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct CellPosition {
    pub row: usize,
    pub column: usize,
}

/// A normalised rectangular block of cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellRange {
    pub start: CellPosition,
    pub end: CellPosition,
}

impl CellRange {
    /// The block spanned by a drag anchor and its moving head, in either
    /// direction.
    pub fn between(anchor: CellPosition, head: CellPosition) -> Self {
        Self {
            start: CellPosition {
                row: anchor.row.min(head.row),
                column: anchor.column.min(head.column),
            },
            end: CellPosition {
                row: anchor.row.max(head.row),
                column: anchor.column.max(head.column),
            },
        }
    }

    pub fn contains(self, position: CellPosition) -> bool {
        (self.start.row..=self.end.row).contains(&position.row)
            && (self.start.column..=self.end.column).contains(&position.column)
    }

    /// Row indices in the block, top to bottom.
    pub fn rows(self) -> impl Iterator<Item = usize> {
        self.start.row..=self.end.row
    }

    /// Column indices in the block, left to right.
    pub fn columns(self) -> impl Iterator<Item = usize> {
        self.start.column..=self.end.column
    }
}

/// Which rows a delete shortcut should toggle, in processing order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeletePlan {
    /// Rows are all already marked, so the shortcut unmarks them instead.
    pub all_deleted: bool,
    /// Rows to toggle, descending so removals cannot shift later indices.
    pub toggle: Vec<usize>,
}

/// Plans a gutter delete for `selected` given the rows already marked.
///
/// Rows must be processed in descending order: cancelling an inserted row
/// removes it from the loaded result, which shifts every index above it. When
/// every selected row is already marked the plan unmarks them all; otherwise it
/// marks every unmarked row so a mixed selection never un-deletes rows.
pub fn delete_plan(selected: &BTreeSet<usize>, deleted: &[usize]) -> DeletePlan {
    let deleted = deleted.iter().copied().collect::<BTreeSet<_>>();
    let all_deleted = !selected.is_empty() && selected.iter().all(|row| deleted.contains(row));
    let mut toggle = selected
        .iter()
        .rev()
        .copied()
        .filter(|row| all_deleted || !deleted.contains(row))
        .collect::<Vec<_>>();
    toggle.sort_unstable_by(|left, right| right.cmp(left));
    DeletePlan {
        all_deleted,
        toggle,
    }
}

/// Focused cell, drag range, and gutter multi-selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridSelection {
    /// The cell keyboard shortcuts act on.
    pub selection: Option<CellPosition>,
    /// Where the current cell drag started.
    pub anchor: Option<CellPosition>,
    /// A drag is in progress, so mouse moves should extend the range.
    pub dragging: bool,
    pub selected_rows: BTreeSet<usize>,
    /// First row of the current gutter range.
    pub row_anchor: Option<usize>,
}

impl GridSelection {
    /// Focuses a cell, starting a new cell drag unless `extend` keeps the
    /// current anchor. Selecting a cell clears any gutter selection.
    pub fn select(&mut self, position: CellPosition, extend: bool) {
        if !extend || self.anchor.is_none() {
            self.anchor = Some(position);
        }
        self.selection = Some(position);
        self.dragging = true;
        self.clear_rows();
    }

    /// Extends the cell range while a drag is in progress.
    pub fn extend(&mut self, position: CellPosition) {
        if !self.dragging || self.selection == Some(position) {
            return;
        }
        self.selection = Some(position);
    }

    pub fn finish_drag(&mut self) {
        self.dragging = false;
    }

    /// The block covered by the focused cell and its anchor.
    pub fn cell_selection(&self) -> Option<CellRange> {
        self.selection
            .map(|head| CellRange::between(self.anchor.unwrap_or(head), head))
    }

    /// Row-number gutter clicks: plain click selects just the row, `additive`
    /// toggles it, and `range` extends from the anchor row.
    pub fn select_row(&mut self, row: usize, additive: bool, range: bool) {
        if range {
            let anchor = *self.row_anchor.get_or_insert(row);
            if !additive {
                self.selected_rows.clear();
            }
            self.selected_rows.extend(anchor.min(row)..=anchor.max(row));
        } else if additive {
            if !self.selected_rows.remove(&row) {
                self.selected_rows.insert(row);
            }
            self.row_anchor = Some(row);
        } else {
            self.selected_rows.clear();
            self.selected_rows.insert(row);
            self.row_anchor = Some(row);
        }
        self.selection = Some(CellPosition { row, column: 0 });
        self.anchor = None;
        self.dragging = false;
    }

    pub fn clear_rows(&mut self) {
        self.selected_rows.clear();
        self.row_anchor = None;
    }

    /// Drops the focused cell with the range it anchors.
    pub fn clear_cells(&mut self) {
        self.selection = None;
        self.anchor = None;
        self.dragging = false;
    }

    /// Moves the focused cell, clamped to the loaded result, and scrolls it
    /// into view. Returns the new position, or `None` when there is nothing to
    /// select.
    pub fn move_by(
        &mut self,
        row_delta: isize,
        column_delta: isize,
        row_count: usize,
        column_count: usize,
    ) -> Option<CellPosition> {
        if row_count == 0 || column_count == 0 {
            return None;
        }
        let current = self.selection.unwrap_or_default();
        let row = current
            .row
            .saturating_add_signed(row_delta)
            .min(row_count - 1);
        let column = current
            .column
            .saturating_add_signed(column_delta)
            .min(column_count - 1);
        let position = CellPosition { row, column };
        self.selection = Some(position);
        self.anchor = self.selection;
        self.dragging = false;
        self.clear_rows();
        Some(position)
    }

    /// Clears the empty cell a delete leaves behind, along with the gutter
    /// selection it consumed.
    pub fn after_delete(&mut self) {
        self.clear_cells();
        self.clear_rows();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{delete_plan, CellPosition, CellRange, GridSelection};

    #[test]
    fn cell_range_normalizes_drag_direction() {
        let range = CellRange::between(
            CellPosition { row: 5, column: 3 },
            CellPosition { row: 2, column: 1 },
        );

        assert_eq!(range.start, CellPosition { row: 2, column: 1 });
        assert_eq!(range.end, CellPosition { row: 5, column: 3 });
        assert!(range.contains(CellPosition { row: 4, column: 2 }));
        assert!(!range.contains(CellPosition { row: 4, column: 4 }));
        assert_eq!(range.rows().count(), 4);
        assert_eq!(range.columns().count(), 3);
    }

    #[test]
    fn cell_selection_tracks_the_drag_anchor() {
        let mut selection = GridSelection::default();
        selection.select(CellPosition { row: 1, column: 1 }, false);
        selection.extend(CellPosition { row: 3, column: 0 });
        let range = selection.cell_selection().expect("range");
        assert_eq!(range.start, CellPosition { row: 1, column: 0 });
        assert_eq!(range.end, CellPosition { row: 3, column: 1 });
        selection.finish_drag();
        selection.extend(CellPosition { row: 9, column: 9 });
        assert_eq!(
            selection.selection,
            Some(CellPosition { row: 3, column: 0 })
        );
        selection.select(CellPosition { row: 0, column: 2 }, false);
        assert_eq!(selection.anchor, Some(CellPosition { row: 0, column: 2 }));
    }

    #[test]
    fn gutter_selection_handles_toggle_and_range() {
        let mut selection = GridSelection::default();
        selection.select_row(3, false, false);
        assert_eq!(selection.selected_rows, BTreeSet::from([3]));
        selection.select_row(5, true, false);
        assert_eq!(selection.selected_rows, BTreeSet::from([3, 5]));
        selection.select_row(5, true, false);
        assert_eq!(selection.selected_rows, BTreeSet::from([3]));
        selection.select_row(1, false, true);
        assert_eq!(selection.selected_rows, BTreeSet::from([1, 2, 3, 4, 5]));
        assert_eq!(
            selection.selection,
            Some(CellPosition { row: 1, column: 0 })
        );
        selection.clear_rows();
        assert!(selection.selected_rows.is_empty());
        assert_eq!(selection.row_anchor, None);
    }

    #[test]
    fn move_by_clamps_to_the_loaded_result() {
        let mut selection = GridSelection::default();
        assert_eq!(selection.move_by(1, 1, 0, 4), None);
        assert_eq!(
            selection.move_by(1, 1, 3, 2),
            Some(CellPosition { row: 1, column: 1 })
        );
        assert_eq!(
            selection.move_by(5, 5, 3, 2),
            Some(CellPosition { row: 2, column: 1 })
        );
        assert_eq!(
            selection.move_by(-9, -9, 3, 2),
            Some(CellPosition { row: 0, column: 0 })
        );
        assert_eq!(selection.selected_rows, BTreeSet::new());
    }

    #[test]
    fn delete_plan_marks_or_unmarks_descending() {
        let selected = BTreeSet::from([2, 5, 8]);
        let plan = delete_plan(&selected, &[5]);
        assert!(!plan.all_deleted);
        assert_eq!(plan.toggle, vec![8, 2]);
        let plan = delete_plan(&selected, &[2, 5, 8]);
        assert!(plan.all_deleted);
        assert_eq!(plan.toggle, vec![8, 5, 2]);
        let plan = delete_plan(&BTreeSet::new(), &[1]);
        assert!(!plan.all_deleted);
        assert!(plan.toggle.is_empty());
    }
}
