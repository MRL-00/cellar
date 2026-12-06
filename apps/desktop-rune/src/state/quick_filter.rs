//! Debounced quick filter: the grid's free-text filter applies 250 ms after the
//! last keystroke, exactly like the GPUI client, instead of only on Enter.
//!
//! The view only edits `TableGridState::quick_filter`; `poll` drives the
//! debounce, so no keystroke can issue one request per character.

use crate::state::CellarApp;
use crate::state::workspace_ui::{QuickFilterDeadline, tab_key};

/// How long after the last keystroke the filter is applied.
pub const QUICK_FILTER_DEBOUNCE: f64 = 0.25;

impl CellarApp {
    /// Advance every table grid's quick-filter debounce.
    ///
    /// Returns true when a reload was issued. `now` is the frame clock in
    /// seconds, the same value Rune hands `poll`.
    pub fn tick_quick_filters(&mut self, now: f64, tx: &mut rune::Tx) -> bool {
        let tab_ids = self
            .model
            .tabs()
            .iter()
            .filter_map(|tab| {
                matches!(tab.kind, cellar_app_core::model::TabKind::Table { .. }).then_some(tab.id)
            })
            .collect::<Vec<_>>();
        let mut apply = Vec::new();
        for tab_id in tab_ids {
            let key = tab_key(tab_id);
            let Some(grid) = self.table_grids.get_mut(&key) else {
                continue;
            };
            let text = grid.quick_filter.text.trim().to_owned();
            if text == grid.quick_filter_applied {
                grid.quick_filter_due = None;
                continue;
            }
            if grid.loading {
                // The in-flight page wakes the loop; decide again then.
                continue;
            }
            match &grid.quick_filter_due {
                // A newer keystroke restarts the wait; nothing is issued yet.
                Some(armed) if armed.text != text => {
                    let due = now + QUICK_FILTER_DEBOUNCE;
                    grid.quick_filter_due = Some(QuickFilterDeadline {
                        due,
                        text: text.clone(),
                    });
                    tx.wake_at(due);
                }
                Some(armed) if armed.due <= now => {
                    grid.quick_filter_due = None;
                    grid.quick_filter_applied = text;
                    grid.quick_filter_pending = !grid.quick_filter_applied.is_empty();
                    apply.push(tab_id);
                }
                Some(armed) => tx.wake_at(armed.due),
                None => {
                    let due = now + QUICK_FILTER_DEBOUNCE;
                    grid.quick_filter_due = Some(QuickFilterDeadline {
                        due,
                        text: text.clone(),
                    });
                    tx.wake_at(due);
                }
            }
        }
        // Reload from the first page so the user sees the top match. The
        // borrow above is released before the page request is built.
        for tab_id in &apply {
            self.spawn_table_page_at(*tab_id, Some(0));
        }
        !apply.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::QUICK_FILTER_DEBOUNCE;
    use crate::state::CellarApp;
    use crate::state::workspace_ui::TableGridState;

    fn app_with_table() -> (CellarApp, u64) {
        let mut app = CellarApp::headless(Vec::new());
        let (tab_id, _) = app.model.open_table(cellar_app_core::model::TableTarget {
            connection_id: "conn".into(),
            database: "app".into(),
            schema: "public".into(),
            table: "users".into(),
        });
        app.model.select_tab(tab_id);
        app.table_grid_mut(tab_id);
        (app, tab_id)
    }

    #[test]
    fn typing_arms_one_deadline_and_applies_after_it() {
        let (mut app, tab_id) = app_with_table();
        let mut tx = rune::Tx::default();
        app.table_grid_mut(tab_id).quick_filter = rune::TextEdit::new("ali");

        assert!(
            !app.tick_quick_filters(10.0, &mut tx),
            "nothing applies on the keystroke"
        );
        let due = app
            .table_grid(tab_id)
            .and_then(|grid| grid.quick_filter_due.clone())
            .expect("a deadline is armed");
        assert!((due.due - (10.0 + QUICK_FILTER_DEBOUNCE)).abs() < 1e-9);
        assert_eq!(due.text, "ali");

        // Still typing: the deadline is pushed back, not applied.
        app.table_grid_mut(tab_id).quick_filter = rune::TextEdit::new("alice");
        assert!(!app.tick_quick_filters(10.2, &mut tx));
        let moved = app
            .table_grid(tab_id)
            .and_then(|grid| grid.quick_filter_due.clone())
            .expect("re-armed");
        assert!(moved.due > due.due);
        assert_eq!(moved.text, "alice");

        // The connection is not ready, so applying marks the filter and leaves
        // the load for `resume_table_loads` instead of issuing a request.
        assert!(app.tick_quick_filters(11.0, &mut tx));
        let grid = app.table_grid(tab_id).expect("grid");
        assert_eq!(grid.quick_filter_applied, "alice");
        assert!(grid.quick_filter_pending);
        assert!(grid.quick_filter_due.is_none());
        assert!(!app.tick_quick_filters(11.0, &mut tx), "settled");
    }

    #[test]
    fn clearing_the_filter_is_applied_too() {
        let (mut app, tab_id) = app_with_table();
        let mut tx = rune::Tx::default();
        {
            let grid: &mut TableGridState = app.table_grid_mut(tab_id);
            grid.quick_filter = rune::TextEdit::new("alice");
            grid.quick_filter_applied = "alice".into();
            grid.quick_filter_pending = true;
        }

        app.table_grid_mut(tab_id).quick_filter = rune::TextEdit::new("");
        assert!(!app.tick_quick_filters(1.0, &mut tx), "armed, not applied");
        assert!(app.tick_quick_filters(2.0, &mut tx), "applied");
        let grid = app.table_grid(tab_id).expect("grid");
        assert!(grid.quick_filter_applied.is_empty());
        assert!(!grid.quick_filter_pending);
    }
}
