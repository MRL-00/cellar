//! Session restore and save for the Rune client.
//!
//! The on-disk shape is shared with the GPUI client
//! ([`cellar_app_core::session`]), so upgrading users keep their layout. Only
//! the parts this client can honour are written; everything else restores as a
//! default rather than a lie.

use cellar_app_core::model::{TabKind, TableLookupContext};
use cellar_app_core::session::{SavedBounds, SavedLayout, SavedTab, SessionState};

use super::CellarApp;
use super::workspace_ui::{QueryEditorState, TableGridState, tab_key};

/// Everything written to `gpui-session.json` for the current state.
pub fn snapshot(app: &CellarApp) -> SessionState {
    let (width, height) = app.window_size.get();
    let saved_tabs = app
        .model
        .tabs()
        .iter()
        .map(|tab| match &tab.kind {
            TabKind::Table { target, .. } => SavedTab::Table {
                target: target.clone(),
                pinned: tab.pinned,
                sort: app.table_grid(tab.id).and_then(|grid| grid.sort.clone()),
                filters: app
                    .table_grid(tab.id)
                    .map(|grid| grid.filters.clone())
                    .unwrap_or_default(),
                quick_filter: app
                    .table_grid(tab.id)
                    .map(|grid| grid.quick_filter.text.trim().to_owned())
                    .unwrap_or_default(),
                quick_column: app
                    .table_grid(tab.id)
                    .map(|grid| Some(grid.quick_filter_column))
                    .unwrap_or(None),
                layout: app.table_grid(tab.id).and_then(|grid| grid.layout.clone()),
            },
            TabKind::Query { target, .. } => SavedTab::Query {
                target: target.clone(),
                pinned: tab.pinned,
                sql: app
                    .query_editor(tab.id)
                    .map(|editor| editor.sql.text.clone())
                    .and_then(|sql| {
                        cellar_runtime::history::sql_for_storage(&sql).map(str::to_owned)
                    })
                    .unwrap_or_default(),
                saved_sql: String::new(),
                layout: app
                    .query_editor(tab.id)
                    .and_then(|editor| editor.result.layout.clone()),
            },
            TabKind::ErDiagram { target, .. } => SavedTab::ErDiagram {
                target: target.clone(),
                pinned: tab.pinned,
            },
            TabKind::SchemaCompare { config, .. } => SavedTab::SchemaCompare {
                config: config.clone(),
                pinned: tab.pinned,
            },
        })
        .collect::<Vec<_>>();
    let active_tab = app
        .active_tab_id()
        .and_then(|active| app.model.tabs().iter().position(|tab| tab.id == active));
    let tab_panes = app
        .model
        .tabs()
        .iter()
        .map(|tab| app.model.tab_pane(tab.id))
        .collect();
    let mut table_layouts = app.table_layouts.clone();
    for tab in app.model.tabs() {
        let TabKind::Table { target, .. } = &tab.kind else {
            continue;
        };
        if let Some(layout) = app.table_grid(tab.id).and_then(|grid| grid.layout.clone()) {
            table_layouts.insert(
                cellar_app_core::domain::table_helpers::table_key(target),
                layout,
            );
        }
    }
    SessionState {
        version: cellar_app_core::session::SESSION_VERSION,
        window: SavedBounds {
            x: 0.0,
            y: 0.0,
            width: width.max(960.0),
            height: height.max(600.0),
        },
        sidebar_width: app.panels.sidebar_width,
        layout: Some(SavedLayout {
            left: app.panels.sidebar_open,
            right: app.panels.ai_panel_open,
            bottom: app.panels.bottom_panel_open,
            left_width: app.panels.sidebar_width,
            right_width: app.panels.ai_panel_width,
            bottom_height: app.panels.bottom_panel_height,
            bottom_tab: app.bottom_panel_tab,
        }),
        active_connection: app
            .model
            .active_connection()
            .map(|config| config.id.clone()),
        active_tab,
        tabs: saved_tabs,
        split: app.model.split(),
        tab_panes,
        schema_visibility: app.schema_visibility.clone(),
        preferences: Some(app.preferences.clone()),
        sidebar_layout: app.sidebar_layout.items.clone(),
        filter_presets: app.filter_presets.clone(),
        table_layouts,
    }
}

/// Write the session atomically, off the UI thread.
pub async fn store(session: &SessionState) -> Result<(), String> {
    let Some(path) = cellar_app_core::session::session_path() else {
        return Err("Cellar data directory is unavailable".into());
    };
    let bytes = serde_json::to_vec_pretty(session).map_err(|error| error.to_string())?;
    tokio::task::spawn_blocking(move || cellar_app_core::session::save_to(&path, &bytes))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

impl CellarApp {
    /// Session data for the current window and open tabs.
    pub fn session(&self) -> SessionState {
        snapshot(self)
    }

    /// Persist the session atomically through the Tokio runtime.
    pub fn save_session(&self) {
        let session = self.session();
        let tx = self.event_tx.clone();
        let waker = self.waker.clone();
        // Best effort: a failed save must never block quit.
        self.runtime.spawn(async move {
            let result = store(&session).await;
            if let Some(waker) = waker
                && tx
                    .send(crate::runtime_bridge::AppEvent::SessionSaved { result })
                    .is_ok()
            {
                waker();
            }
        });
    }

    /// Applies `gpui-session.json` to this app. Missing or unusable sessions
    /// leave the defaults in place.
    pub fn restore_session(&mut self) -> bool {
        let Some(path) = cellar_app_core::session::session_path() else {
            return false;
        };
        let Some(session) = SessionState::load_from(&path) else {
            return false;
        };
        self.apply_session(session);
        true
    }

    /// Applies an already-parsed session. Public so tests can restore without
    /// touching the user's home directory.
    pub fn apply_session(&mut self, session: SessionState) {
        if let Some(preferences) = session.preferences.clone() {
            self.preferences = preferences.sanitized();
        }
        self.refresh_theme();
        self.schema_visibility = session.schema_visibility.clone();
        self.filter_presets = session.filter_presets.clone();
        self.table_layouts = session.table_layouts.clone();
        if !session.sidebar_layout.is_empty() {
            self.sidebar_layout.items = session.sidebar_layout.clone();
        }
        if let Some(layout) = session.layout {
            self.panels.sidebar_open = layout.left;
            self.panels.ai_panel_open = layout.right;
            self.panels.bottom_panel_open = layout.bottom;
            self.panels.sidebar_width = layout.left_width.clamp(200.0, 600.0);
            self.panels.ai_panel_width = layout.right_width.clamp(280.0, 720.0);
            self.panels.bottom_panel_height =
                session.clamped_bottom_height(&layout, self.theme.palette.ui_scale);
            self.bottom_panel_tab = layout.bottom_tab;
        } else {
            self.panels.sidebar_width = session.sidebar_width.clamp(200.0, 600.0);
        }
        if let Some(connection_id) = session.active_connection.as_deref() {
            self.model.select_connection(connection_id);
        }

        let mut restored = Vec::with_capacity(session.tabs.len());
        for tab in &session.tabs {
            restored.push(self.restore_tab(tab, &session));
        }
        self.model.restore_split(
            session.split,
            restored
                .iter()
                .copied()
                .zip(session.tab_panes.iter().copied()),
        );
        if let Some(id) = session.active_tab_id(&restored) {
            self.model.select_tab(id);
        }
        if let Some(connection_id) = session.active_connection.clone() {
            self.spawn_connect(connection_id);
        }
    }

    fn restore_tab(&mut self, tab: &SavedTab, session: &SessionState) -> u64 {
        match tab {
            SavedTab::Table {
                target,
                sort,
                filters,
                quick_filter,
                quick_column,
                layout,
                ..
            } => {
                let key = cellar_app_core::domain::table_helpers::table_key(target);
                let (id, _) = self.model.open_table_with_lookup(target.clone(), None);
                let saved_layout = session
                    .layout_for_table(tab, Some(&key))
                    .or_else(|| layout.clone());
                let mut grid = TableGridState::new(format!("grid-{id}"));
                grid.sort = sort.clone();
                grid.filters = filters.clone();
                grid.quick_filter = rune::TextEdit::new(quick_filter.clone());
                grid.quick_filter_column = quick_column.unwrap_or(0);
                // The restored text is what the first page will be browsed
                // with, so the debounce must not reissue it.
                grid.quick_filter_applied = quick_filter.trim().to_owned();
                grid.quick_filter_pending = !grid.quick_filter_applied.is_empty();
                grid.layout = saved_layout;
                self.table_grids.insert(tab_key(id), grid);
                id
            }
            SavedTab::Query {
                target,
                sql,
                layout,
                ..
            } => {
                let id = self.model.new_query(target.clone());
                let mut editor = QueryEditorState::new(sql.clone());
                editor.result.layout = layout.clone();
                editor.wrap = self.preferences.editor.soft_wrap;
                editor.line_numbers = self.preferences.editor.line_numbers;
                self.query_editors.insert(tab_key(id), editor);
                id
            }
            SavedTab::ErDiagram { target, .. } => self.model.open_er_diagram(target.clone()).0,
            SavedTab::SchemaCompare { config, .. } => {
                self.model.open_schema_compare(config.clone()).0
            }
        }
    }

    /// Forget retained state for tabs the model no longer has.
    ///
    /// Closed tabs still on the reopen stack keep their state, so `⌘⇧T` restores
    /// the caret and filters the tab had when it closed.
    pub fn prune_tab_state(&mut self) {
        let mut live: Vec<String> = self
            .model
            .tabs()
            .iter()
            .map(|tab| tab_key(tab.id))
            .collect();
        live.extend(self.closed_tabs.iter().map(|tab| tab_key(tab.id)));
        self.table_grids.retain(|key, _| live.contains(key));
        self.query_editors.retain(|key, _| live.contains(key));
        self.er_views.retain(|key, _| live.contains(key));
        self.compare_views.retain(|key, _| live.contains(key));
    }
}

/// Lookup context for a restored look-up tab, if any.
pub fn lookup_context(app: &CellarApp, tab_id: u64) -> Option<TableLookupContext> {
    app.model.table_lookup_context(tab_id).cloned()
}
