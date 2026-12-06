//! Table browsing: one bounded page per request, rebuilt from the model's page
//! cursor so paging, sorting, and filters never reissue free-form SQL.

use std::sync::Arc;

use cellar_app_core::domain::table_helpers::quick_filter_clause;
use cellar_app_core::model::TABLE_METADATA_UNAVAILABLE;
use cellar_core::query::TableBrowseRequest;

use crate::runtime_bridge::AppEvent;
use crate::state::CellarApp;
use crate::state::workspace_ui::tab_key;

impl CellarApp {
    /// Load the first page of a table tab (or retry after a metadata wait).
    pub fn spawn_table_page(&mut self, tab_id: u64) {
        self.spawn_table_page_at(tab_id, None);
    }

    /// Load a specific row offset, keeping the tab's current limit.
    pub fn spawn_table_page_at(&mut self, tab_id: u64, offset: Option<u32>) {
        let Some((target, page)) = self.model.begin_table_load(tab_id, offset) else {
            return;
        };
        let generation = self.model.next_table_load(tab_id);
        let Some(table) = self.model.table(&target).cloned() else {
            self.model.finish_table_load(
                tab_id,
                generation,
                Err(TABLE_METADATA_UNAVAILABLE.into()),
            );
            return;
        };
        if !self.model.table_browse_ready(&target) {
            // The connection is not ready yet; `Connected` resumes this load.
            return;
        }

        let key = tab_key(tab_id);
        let mut filters = self
            .table_grids
            .get(&key)
            .map(|grid| grid.filters.clone())
            .unwrap_or_default();
        let sort = self
            .table_grids
            .get(&key)
            .and_then(|grid| grid.sort.clone());
        if let Some(lookup) = crate::runtime_bridge::lookup_for(self, tab_id) {
            let mut constrained = lookup.filters.clone();
            constrained.extend(filters);
            filters = constrained;
        }
        if let Some(grid) = self.table_grids.get(&key) {
            let quick = grid.quick_filter.text.trim();
            if !quick.is_empty()
                && let Some(clause) = quick_filter_clause(&table, quick, grid.quick_filter_column)
            {
                filters.push(clause);
            }
        }
        let quick_applied = self
            .table_grids
            .get(&key)
            .map(|grid| grid.quick_filter.text.trim().to_owned())
            .unwrap_or_default();

        let request = TableBrowseRequest {
            connection_id: target.connection_id.clone(),
            database: Some(target.database.clone()),
            schema: target.schema.clone(),
            table: target.table.clone(),
            limit: Some(page.limit),
            offset: Some(page.offset),
            sorts: sort.into_iter().collect(),
            filters,
            primary_key_fallback_ordering: true,
            include_total: page.total_rows.is_none(),
        };
        if let Some(grid) = self.table_grids.get_mut(&key) {
            grid.loading = true;
            grid.error = None;
            // This page was browsed with exactly this quick filter, so the
            // debounce must not issue the same request again.
            grid.quick_filter_applied = quick_applied;
            grid.quick_filter_pending = !grid.quick_filter_applied.is_empty();
            grid.quick_filter_due = None;
        }

        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = registry
                .browse_table(request)
                .await
                .map_err(|error| error.to_string());
            bridge.send(AppEvent::TablePageLoaded {
                tab_id,
                generation,
                result,
            });
        });
    }

    /// Reload the current page after a filter, sort, or commit.
    pub fn spawn_reload_table(&mut self, tab_id: u64) {
        let offset = self.model.table_page(tab_id).map(|page| page.offset);
        self.spawn_table_page_at(tab_id, Some(offset.unwrap_or(0)));
    }

    /// Move one page forward or back.
    pub fn spawn_change_table_page(&mut self, tab_id: u64, next: bool) {
        let Some(page) = self.model.table_page(tab_id) else {
            return;
        };
        if next && !page.has_next() {
            return;
        }
        if !next && !page.has_previous() {
            return;
        }
        let offset = if next {
            page.offset.saturating_add(page.limit)
        } else {
            page.offset.saturating_sub(page.limit)
        };
        self.spawn_table_page_at(tab_id, Some(offset));
    }
}
