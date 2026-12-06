//! Commit review: build the transactional plan for pending grid edits, then
//! execute it exactly once through the runtime.

use std::sync::Arc;

use cellar_app_core::model::{TabKind, TableTarget};
use cellar_core::driver::Engine;
use cellar_diff::{TableChangeRequest, build_mssql_plan, build_postgres_plan};

use crate::runtime_bridge::{AppEvent, CommitOutcome};
use crate::state::CellarApp;
use crate::state::modals::CommitReviewState;
use crate::state::workspace_ui::tab_key;

impl CellarApp {
    /// Pending changes for a table tab, or `None` when the grid is clean.
    pub fn pending_change_request(&self, tab_id: u64) -> Option<TableChangeRequest> {
        let grid = self.table_grids.get(&tab_key(tab_id))?;
        let editable = grid.grid.as_ref()?;
        if editable.pending_count() == 0 {
            return None;
        }
        let result = grid.to_result();
        Some(editable.request(&result))
    }

    /// Build the review dialog from a table tab's pending edits. The preview is
    /// generated locally, so it is inspectable before anything is sent.
    pub fn build_commit_preview(&mut self, tab_id: u64) {
        let Some(request) = self.pending_change_request(tab_id) else {
            self.bottom.push_message("No pending changes to review.");
            return;
        };
        let Some(TableTarget { connection_id, .. }) = self.table_target(tab_id) else {
            return;
        };
        let engine = self.connection(&connection_id).map(|config| config.engine);
        let mut review =
            CommitReviewState::new(tab_id, connection_id.clone(), request.clone(), false);
        let plan = match engine.map(|engine| engine.family()) {
            Some(Engine::Postgres) => build_postgres_plan(&request),
            Some(Engine::Mssql) => build_mssql_plan(&request),
            Some(other) => {
                review.error = Some(format!(
                    "{} does not support safe grid commits yet",
                    other.as_str()
                ));
                self.modals.commit_review = Some(review);
                return;
            }
            None => {
                review.error = Some("Connection metadata is unavailable".into());
                self.modals.commit_review = Some(review);
                return;
            }
        };
        match plan {
            Ok(plan) => review.preview = Some(plan.preview),
            Err(error) => review.error = Some(error.to_string()),
        }
        self.modals.commit_review = Some(review);
    }

    /// Alias kept for the menu action name.
    pub fn review_pending_changes(&mut self) {
        if let Some(tab_id) = self.active_tab_id() {
            self.build_commit_preview(tab_id);
        }
    }

    /// Execute the reviewed plan.
    pub fn execute_commit(&mut self) {
        let Some(review) = self.modals.commit_review.as_mut() else {
            return;
        };
        if review.committing || review.preview.is_none() {
            return;
        }
        review.committing = true;
        review.error = None;
        let tab_id = review.tab_id;
        let connection_id = review.connection_id.clone();
        let request = review.request.clone();
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = registry
                .commit_table_changes(&connection_id, request)
                .await
                .map(|result| CommitOutcome {
                    sql: result.sql,
                    rows_affected: result.rows_affected,
                    duration_ms: result.duration_ms,
                })
                .map_err(|error| error.to_string());
            bridge.send(AppEvent::CommitFinished { tab_id, result });
        });
    }

    /// The table target a tab is browsing, if it is a table tab.
    pub fn table_target(&self, tab_id: u64) -> Option<TableTarget> {
        self.model.tabs().iter().find_map(|tab| {
            if tab.id != tab_id {
                return None;
            }
            match &tab.kind {
                TabKind::Table { target, .. } => Some(target.clone()),
                _ => None,
            }
        })
    }

    /// Discard every pending edit in a table tab.
    pub fn discard_pending_edits(&mut self, tab_id: u64) -> bool {
        let Some(grid) = self.table_grids.get_mut(&tab_key(tab_id)) else {
            return false;
        };
        let Some(editable) = grid.grid.as_mut() else {
            return false;
        };
        let cleared = editable.clear();
        !cleared.is_empty()
    }
}
