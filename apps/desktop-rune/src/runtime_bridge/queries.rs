//! Free-form query execution: streaming pages, cancellation, and plans.

use std::sync::Arc;

use cellar_app_core::domain::query_control::required_confirmations;
use cellar_app_core::domain::query_params::{ParamKind, parameter_value};
use cellar_app_core::model::{QueryState, TabKind};
use cellar_core::query::{PlanMode, Query, QueryParam, QueryResultPage};

use crate::runtime_bridge::AppEvent;
use crate::state::CellarApp;
use crate::state::workspace_ui::tab_key;

/// Rows per streamed page, and the hard cap for one interactive run.
pub const QUERY_PAGE_SIZE: usize = 250;
pub const QUERY_ROW_LIMIT: u32 = 10_000;

impl CellarApp {
    /// Run the active statement from a query tab.
    pub fn spawn_run_query(&mut self, tab_id: u64) {
        let Some(sql) = self.query_editor(tab_id).map(|editor| {
            cellar_sql::statement_at_offset(&editor.sql.text, editor.sql.focus)
                .map(|statement| statement.text.to_owned())
                .unwrap_or_else(|| editor.sql.text.clone())
        }) else {
            return;
        };
        self.spawn_run_query_sql(tab_id, sql);
    }

    /// Run every statement in a query tab.
    pub fn spawn_run_query_all(&mut self, tab_id: u64) {
        let Some(sql) = self
            .query_editor(tab_id)
            .map(|editor| editor.sql.text.clone())
        else {
            return;
        };
        self.spawn_run_query_sql(tab_id, sql);
    }

    /// Run one statement, applying the destructive/PROD acknowledgement gate.
    pub fn spawn_run_query_sql(&mut self, tab_id: u64, sql: String) {
        if sql.trim().is_empty() {
            self.finish_query_with_error(tab_id, "Enter a SQL statement first".into());
            return;
        }
        let Some((connection_id, database, engine, production)) = self.query_context(tab_id) else {
            self.finish_query_with_error(tab_id, "The query's connection is gone".into());
            return;
        };
        let destructive = cellar_sql::destructive_reason(&sql, engine);
        let required = required_confirmations(production, destructive.is_some());
        let completed = self
            .query_editor(tab_id)
            .and_then(|editor| {
                editor
                    .confirm_sql
                    .as_deref()
                    .filter(|armed| *armed == sql)
                    .map(|_| editor.confirm_count)
            })
            .unwrap_or(0);
        if completed < required {
            let reason = destructive
                .unwrap_or("execution on the PROD connection")
                .to_owned();
            if let Some(editor) = self.query_editors.get_mut(&tab_key(tab_id)) {
                editor.confirm_sql = Some(sql.clone());
                editor.confirm_count = completed + 1;
                editor.confirm_required = required;
                editor.confirm_reason = Some(reason.clone());
            }
            self.finish_query_with_error(tab_id, format!("Confirm {reason} before execution"));
            return;
        }
        if let Some(editor) = self.query_editors.get_mut(&tab_key(tab_id)) {
            editor.confirm_sql = None;
            editor.confirm_count = 0;
            editor.clear_diagnostics();
        }
        if !self.model.begin_query(tab_id) {
            return;
        }

        let params = match self.parameters_for(tab_id, &connection_id, &database, &sql) {
            Ok(params) => params,
            Err(error) => {
                self.finish_query_with_error(tab_id, error);
                return;
            }
        };

        let generation = self.next_query_generation(tab_id);
        let query_id = format!("rune-{tab_id}-{generation}");
        if let Some(editor) = self.query_editors.get_mut(&tab_key(tab_id)) {
            editor.running = true;
            editor.cancel_token = Some(query_id.clone());
            editor.result.clear();
        }
        if let Some(grid) = self.table_grids.get_mut(&tab_key(tab_id)) {
            grid.loading = true;
        }

        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        let query = Query::new(sql)
            .with_max_rows(QUERY_ROW_LIMIT)
            .with_database(database)
            .with_query_id(query_id)
            .with_params(params);
        self.runtime.spawn(async move {
            let chunk_bridge = bridge.clone();
            let mut on_page = move |page: QueryResultPage| {
                chunk_bridge.send(AppEvent::QueryChunk {
                    tab_id,
                    generation,
                    page,
                });
                Ok(())
            };
            let result = async {
                registry.ensure_connected(&connection_id).await?;
                registry
                    .run_query_stream(&connection_id, query, QUERY_PAGE_SIZE, &mut on_page)
                    .await
            }
            .await;
            match result {
                Ok(summary) => bridge.send(AppEvent::QueryFinished {
                    tab_id,
                    generation,
                    summary: Box::new(summary),
                }),
                Err(error) => bridge.send(AppEvent::QueryFailed {
                    tab_id,
                    generation,
                    message: error.to_string(),
                }),
            }
        });
    }

    /// Best-effort cancel of the statement a tab is running.
    pub fn spawn_cancel_query(&mut self, tab_id: u64) {
        let Some(editor) = self.query_editor(tab_id) else {
            return;
        };
        let Some(query_id) = editor.cancel_token.clone() else {
            return;
        };
        let Some((connection_id, _, _, _)) = self.query_context(tab_id) else {
            return;
        };
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            match registry.cancel_query(&connection_id, &query_id).await {
                Ok(_) => {}
                Err(error) => bridge.send(AppEvent::QueryFailed {
                    tab_id,
                    generation: 0,
                    message: format!("Cancel failed: {error}"),
                }),
            }
        });
    }

    /// Explain the current statement with the requested plan mode.
    pub fn spawn_explain_query(&mut self, tab_id: u64, mode: PlanMode) {
        let Some(sql) = self
            .query_editor(tab_id)
            .map(|editor| editor.sql.text.clone())
        else {
            return;
        };
        let Some((connection_id, database, _, _)) = self.query_context(tab_id) else {
            return;
        };
        self.bottom.plan_loading = true;
        self.bottom.plan_error = None;
        self.bottom.plan_mode = mode;
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = registry
                .explain_query(
                    &connection_id,
                    Query::new(sql).with_database(database),
                    mode,
                )
                .await
                .map_err(|error| error.to_string())
                .map(Box::new);
            bridge.send(AppEvent::ExplainFinished { tab_id, result });
        });
    }

    /// Detected placeholders, keeping already-typed values across runs.
    fn parameters_for(
        &mut self,
        tab_id: u64,
        _connection_id: &str,
        _database: &str,
        sql: &str,
    ) -> Result<Vec<QueryParam>, String> {
        let Some(engine) = self.query_context(tab_id).map(|(_, _, engine, _)| engine) else {
            return Ok(Vec::new());
        };
        let prepared = cellar_sql::prepare(sql, engine).map_err(|error| error.to_string())?;
        if prepared.parameters.is_empty() {
            if let Some(editor) = self.query_editors.get_mut(&tab_key(tab_id)) {
                editor.parameters.clear();
                editor.parameter_error = None;
            }
            return Ok(Vec::new());
        }
        if engine.family() != cellar_core::driver::Engine::Postgres {
            return Err(format!(
                "bound query parameters are not supported for {} yet",
                engine.as_str()
            ));
        }
        let editor = self.query_editor_mut(tab_id);
        let matches = editor.parameters.len() == prepared.parameters.len()
            && editor
                .parameters
                .iter()
                .zip(&prepared.parameters)
                .all(|(input, parameter)| input.name == parameter.name);
        if !matches {
            editor.parameters = prepared
                .parameters
                .iter()
                .map(
                    |parameter| crate::state::workspace_ui::QueryParameterInput {
                        name: parameter.name.clone(),
                        placeholder: parameter.placeholder.clone(),
                        ordinal: parameter.ordinal,
                        column_hint: parameter.column_hint.clone(),
                        kind: ParamKind::Text,
                        value: rune::TextEdit::new(""),
                    },
                )
                .collect();
        }
        let mut params = Vec::with_capacity(editor.parameters.len());
        for input in &editor.parameters {
            let raw = input.value.text.trim();
            if raw.is_empty() {
                editor.parameter_error =
                    Some(format!("Fill in the value for {}", input.placeholder));
                return Err(format!("Fill in the value for {}", input.placeholder));
            }
            let value = parameter_value(input.kind, &input.placeholder, raw)?;
            params.push(QueryParam {
                name: input.name.clone(),
                value,
            });
        }
        editor.parameter_error = None;
        Ok(params)
    }

    /// `(connection id, database, engine, production?)` for a query tab.
    pub fn query_context(
        &self,
        tab_id: u64,
    ) -> Option<(String, String, cellar_core::driver::Engine, bool)> {
        let tab = self.model.tabs().iter().find(|tab| tab.id == tab_id)?;
        let TabKind::Query { target, .. } = &tab.kind else {
            return None;
        };
        let config = self.connection(&target.connection_id)?;
        Some((
            target.connection_id.clone(),
            target.database.clone(),
            config.engine,
            config.env_tag == Some(cellar_core::driver::EnvTag::Prod),
        ))
    }

    /// Bumps and returns this tab's query generation.
    pub fn next_query_generation(&mut self, tab_id: u64) -> u64 {
        let editor = self.query_editor_mut(tab_id);
        editor.generation = editor.generation.wrapping_add(1);
        editor.generation
    }

    /// Record a failure without a round trip, and mark the tab errored.
    pub fn finish_query_with_error(&mut self, tab_id: u64, message: String) {
        if let Some(editor) = self.query_editors.get_mut(&tab_key(tab_id)) {
            editor.running = false;
            editor.cancel_token = None;
            editor.error_line = Some(1);
            editor.error_message = Some(message.clone());
        }
        self.model.finish_query(tab_id, Err(message));
    }

    /// True while the tab has a statement in flight.
    pub fn query_running(&self, tab_id: u64) -> bool {
        matches!(
            self.model
                .tabs()
                .iter()
                .find(|tab| tab.id == tab_id)
                .map(|tab| &tab.kind),
            Some(TabKind::Query {
                state: QueryState::Running { .. },
                ..
            })
        )
    }
}
