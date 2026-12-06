//! Folds one [`AppEvent`] into [`CellarApp`]. Stale results are dropped, never
//! merged: every branch checks the revision or generation the event carries.

use cellar_app_core::grid::editing::EditableGrid;
use cellar_app_core::session::BottomPanelTab;

use super::{AppEvent, resume_table_loads};
use crate::state::CellarApp;
use crate::state::modals::{ConfirmAction, ConfirmDialogState, SshRetry, SshTrustPrompt};
use crate::state::workspace_ui::{TableGridState, tab_key};

pub(super) fn apply(app: &mut CellarApp, event: AppEvent) -> bool {
    match event {
        AppEvent::Connected {
            connection_id,
            revision,
            result,
        } => connected(app, connection_id, revision, result),
        AppEvent::Disconnected {
            connection_id,
            revision,
            result,
        } => disconnected(app, connection_id, revision, result),
        AppEvent::ConnectionTested {
            connection_id,
            generation,
            result,
        } => connection_tested(app, connection_id, generation, result),
        AppEvent::SchemaLoaded {
            connection_id,
            revision,
            result,
        } => schema_loaded(app, connection_id, revision, result),
        AppEvent::DatabasesLoaded { .. } => false,
        AppEvent::TablePageLoaded {
            tab_id,
            generation,
            result,
        } => table_page(app, tab_id, generation, result),
        AppEvent::QueryChunk {
            tab_id,
            generation,
            page,
        } => query_chunk(app, tab_id, generation, page),
        AppEvent::QueryFinished {
            tab_id,
            generation,
            summary,
        } => query_finished(app, tab_id, generation, *summary),
        AppEvent::QueryFailed {
            tab_id,
            generation,
            message,
        } => query_failed(app, tab_id, generation, message),
        AppEvent::ExplainFinished { tab_id, result } => explain_finished(app, tab_id, result),
        AppEvent::CommitFinished { tab_id, result } => commit_finished(app, tab_id, result),
        AppEvent::ErDiagramLoaded { tab_id, result } => er_loaded(app, tab_id, result),
        AppEvent::SchemaCompareFinished { tab_id, result } => compare_finished(app, tab_id, result),
        AppEvent::FindUsagesFinished { generation, result } => {
            find_usages_finished(app, generation, result)
        }
        AppEvent::AiModelsLoaded { models } => ai_models(app, models),
        AppEvent::AiKeySaved { provider, result } => ai_key_saved(app, provider, result),
        AppEvent::AiKeyDeleted { provider, result } => ai_key_deleted(app, provider, result),
        AppEvent::AiKeyStatus { provider, result } => ai_key_status(app, provider, result),
        AppEvent::SchemaSnapshotSaved { result } => schema_snapshot_saved(app, result),
        AppEvent::AiChunk { generation, text } => ai_chunk(app, generation, text),
        AppEvent::AiFinished {
            generation,
            text,
            total_tokens,
        } => ai_finished(app, generation, text, total_tokens),
        AppEvent::AiError {
            generation,
            message,
        } => ai_error(app, generation, message),
        AppEvent::SshTrustPrompt {
            connection_id,
            revision,
            key,
            retry,
        } => ssh_trust(app, connection_id, revision, *key, retry),
        AppEvent::UpdateCheckFinished { result } => update_checked(app, result),
        AppEvent::UpdateInstallProgress { fraction } => {
            app.modals.updater.status =
                cellar_app_core::domain::updater_core::UpdateStatus::Downloading(fraction);
            true
        }
        AppEvent::UpdateInstalled { result } => update_installed(app, result),
        AppEvent::SqliteFileOpened { path, result } => sqlite_opened(app, path, result),
        AppEvent::ConnectionSaved { result, connect } => connection_saved(app, result, connect),
        AppEvent::ConnectionDeleted {
            connection_id,
            result,
        } => connection_deleted(app, connection_id, result),
        AppEvent::SessionSaved { result } => {
            if let Err(error) = result {
                app.bottom
                    .push_message(format!("Session save failed: {error}"));
                return true;
            }
            false
        }
    }
}

fn connected(
    app: &mut CellarApp,
    connection_id: String,
    revision: u64,
    result: Result<super::ConnectedPayload, String>,
) -> bool {
    if !app
        .model
        .connection_revision_is_current(&connection_id, revision)
    {
        return false;
    }
    match result {
        Ok(payload) => {
            app.driver_infos.insert(connection_id.clone(), payload.info);
            app.model
                .finish_connect(&connection_id, Ok(payload.databases));
            resume_table_loads(app, &connection_id);
        }
        Err(error) => {
            app.driver_infos.remove(&connection_id);
            app.model.finish_connect(&connection_id, Err(error.clone()));
            app.modals.defer_connection_error(connection_id, error);
        }
    }
    app.show_next_connection_error();
    true
}

fn disconnected(
    app: &mut CellarApp,
    connection_id: String,
    revision: u64,
    result: Result<(), String>,
) -> bool {
    if !app
        .model
        .connection_revision_is_current(&connection_id, revision)
    {
        return false;
    }
    app.driver_infos.remove(&connection_id);
    match result {
        Ok(()) => app.model.finish_disconnect(&connection_id),
        Err(error) => {
            app.model.finish_connect(&connection_id, Err(error.clone()));
            app.modals.defer_connection_error(connection_id, error);
            app.show_next_connection_error();
        }
    }
    true
}

fn connection_tested(
    app: &mut CellarApp,
    _connection_id: String,
    _generation: u64,
    result: Result<cellar_core::driver::DriverInfo, String>,
) -> bool {
    let Some(editor) = app.modals.connection_editor.as_mut() else {
        return false;
    };
    editor.busy = None;
    editor.message = Some(match result {
        Ok(info) => Ok(format!("Connected to {}", info.version)),
        Err(error) => Err(error),
    });
    true
}

fn schema_loaded(
    app: &mut CellarApp,
    connection_id: String,
    revision: u64,
    result: Result<Vec<cellar_core::schema::Database>, String>,
) -> bool {
    if !app
        .model
        .connection_revision_is_current(&connection_id, revision)
    {
        return false;
    }
    match result {
        Ok(databases) => {
            app.model.finish_connect(&connection_id, Ok(databases));
            resume_table_loads(app, &connection_id);
        }
        Err(error) => {
            app.model.finish_connect(&connection_id, Err(error.clone()));
            app.modals.defer_connection_error(connection_id, error);
            app.show_next_connection_error();
        }
    }
    true
}

fn table_page(
    app: &mut CellarApp,
    tab_id: u64,
    generation: u64,
    result: Result<cellar_core::query::QueryResult, String>,
) -> bool {
    let key = tab_key(tab_id);
    match result {
        Ok(result) => {
            let rows = result.rows.len().min(u32::MAX as usize) as u32;
            let total = result.total_rows;
            if !app
                .model
                .finish_table_load(tab_id, generation, Ok((rows, total)))
            {
                return false;
            }
            let editable = app.table_target(tab_id).and_then(|target| {
                let table = app.model.table(&target)?.clone();
                let engine = app
                    .connection(&target.connection_id)
                    .map(|config| config.engine)
                    .unwrap_or(cellar_core::driver::Engine::Postgres);
                Some(EditableGrid::new_with_source_engine(
                    target, table, &result, engine,
                ))
            });
            let grid = app
                .table_grids
                .entry(key)
                .or_insert_with(|| TableGridState::new(format!("grid-{tab_id}")));
            grid.columns = result.columns.clone();
            grid.rows = result.rows.clone();
            grid.summary = None;
            grid.grid = editable;
            grid.loading = false;
            grid.error = None;
        }
        Err(error) => {
            if !app
                .model
                .finish_table_load(tab_id, generation, Err(error.clone()))
            {
                return false;
            }
            let grid = app
                .table_grids
                .entry(key)
                .or_insert_with(|| TableGridState::new(format!("grid-{tab_id}")));
            grid.loading = false;
            grid.error = Some(error);
        }
    }
    true
}

fn query_chunk(
    app: &mut CellarApp,
    tab_id: u64,
    generation: u64,
    page: cellar_core::query::QueryResultPage,
) -> bool {
    let Some(editor) = app.query_editor(tab_id) else {
        return false;
    };
    if editor.generation != generation {
        return false;
    }
    let row_count = page.rows.len() as u64;
    let key = tab_key(tab_id);
    match app.query_editors.get_mut(&key) {
        Some(editor) => editor.result.append(&page.columns, &page.rows),
        None => return false,
    }
    app.model.receive_query_page(tab_id, row_count);
    app.panels.bottom_panel_open = true;
    app.bottom_panel_tab = BottomPanelTab::Results;
    true
}

fn query_finished(
    app: &mut CellarApp,
    tab_id: u64,
    generation: u64,
    summary: cellar_core::query::QueryResultSummary,
) -> bool {
    let key = tab_key(tab_id);
    let Some(editor) = app.query_editors.get_mut(&key) else {
        return false;
    };
    if editor.generation != generation {
        return false;
    }
    editor.running = false;
    editor.cancel_token = None;
    editor.clear_diagnostics();
    editor.result.summary = Some(summary.clone());
    let row_count = summary.row_count;
    let duration_ms = summary.duration_ms;
    app.model.finish_query(tab_id, Ok((row_count, duration_ms)));
    app.panels.bottom_panel_open = true;
    app.bottom_panel_tab = BottomPanelTab::Results;
    true
}

fn query_failed(app: &mut CellarApp, tab_id: u64, generation: u64, message: String) -> bool {
    let key = tab_key(tab_id);
    if let Some(editor) = app.query_editors.get_mut(&key) {
        if generation != 0 && editor.generation != generation {
            return false;
        }
        editor.running = false;
        editor.cancel_token = None;
        editor.error_line = Some(1);
        editor.error_message = Some(message.clone());
    }
    app.model.finish_query(tab_id, Err(message.clone()));
    app.bottom.push_message(message);
    app.panels.bottom_panel_open = true;
    true
}

fn explain_finished(
    app: &mut CellarApp,
    _tab_id: u64,
    result: Result<Box<cellar_core::query::QueryPlan>, String>,
) -> bool {
    app.bottom.plan_loading = false;
    match result {
        Ok(plan) => {
            app.bottom.active_plan = Some(*plan);
            app.bottom.plan_error = None;
            app.bottom_panel_tab = BottomPanelTab::Plan;
        }
        Err(error) => {
            app.bottom.active_plan = None;
            app.bottom.plan_error = Some(error);
        }
    }
    app.panels.bottom_panel_open = true;
    true
}

fn commit_finished(
    app: &mut CellarApp,
    tab_id: u64,
    result: Result<super::CommitOutcome, String>,
) -> bool {
    match result {
        Ok(outcome) => {
            app.modals.commit_review = None;
            if let Some(grid) = app.table_grids.get_mut(&tab_key(tab_id))
                && let Some(editable) = grid.grid.as_mut()
            {
                editable.clear();
            }
            app.bottom.push_message(format!(
                "Committed {} row(s) in {} ms",
                outcome.rows_affected, outcome.duration_ms
            ));
            app.spawn_reload_table(tab_id);
        }
        Err(error) => {
            if let Some(review) = app.modals.commit_review.as_mut() {
                review.committing = false;
                review.error = Some(error);
            }
        }
    }
    true
}

fn er_loaded(
    app: &mut CellarApp,
    tab_id: u64,
    result: Result<cellar_core::er::ErGraph, String>,
) -> bool {
    app.model.finish_er_diagram(tab_id, result.clone());
    let view = app.er_view_mut(tab_id);
    match result {
        Ok(graph) => {
            view.nodes = graph
                .nodes
                .iter()
                .map(|node| crate::state::workspace_ui::ErNodeBox {
                    id: node.id.clone(),
                    schema: node.schema.clone(),
                    name: node.name.clone(),
                    x: 0.0,
                    y: 0.0,
                    width: 220.0,
                    height: 26.0 + node.columns.len() as f32 * 18.0,
                    columns: node
                        .columns
                        .iter()
                        .map(|column| column.name.clone())
                        .collect(),
                    primary_key: node.primary_key.clone(),
                })
                .collect();
            view.edges = graph
                .edges
                .iter()
                .map(|edge| crate::state::workspace_ui::ErEdgeLine {
                    id: edge.id.clone(),
                    from: (0.0, 0.0),
                    to: (0.0, 0.0),
                })
                .collect();
            view.error = None;
            view.graph = Some(graph);
        }
        Err(error) => {
            view.error = Some(error);
            view.graph = None;
        }
    }
    true
}

fn compare_finished(
    app: &mut CellarApp,
    tab_id: u64,
    result: Result<Box<cellar_schema_diff::SchemaComparison>, String>,
) -> bool {
    match &result {
        Ok(_) => app.model.finish_schema_compare(tab_id, Ok(())),
        Err(error) => app.model.finish_schema_compare(tab_id, Err(error.clone())),
    }
    let view = app.compare_view_mut(tab_id);
    match result {
        Ok(comparison) => {
            view.selected_statements = comparison
                .statements
                .iter()
                .map(|statement| statement.id.clone())
                .collect();
            view.migration_sql = rune::TextEdit::new(cellar_schema_diff::assemble_script(
                &comparison.statements,
                comparison.dialect,
                view.wrap,
            ));
            view.comparison = Some(*comparison);
            view.message = None;
        }
        Err(error) => {
            view.comparison = None;
            view.message = Some(Err(error));
        }
    }
    true
}

fn find_usages_finished(
    app: &mut CellarApp,
    generation: u64,
    result: Result<Vec<cellar_core::schema::UsageReference>, String>,
) -> bool {
    if app.bottom.history_generation != generation {
        return false;
    }
    let Some(state) = app.bottom.find_usages.as_mut() else {
        return false;
    };
    state.loading = false;
    match result {
        Ok(results) => {
            state.results = results;
            state.error = None;
        }
        Err(error) => {
            state.results.clear();
            state.error = Some(error);
        }
    }
    true
}

fn ai_models(
    app: &mut CellarApp,
    result: Result<Vec<cellar_app_core::domain::ai_config::AiModel>, String>,
) -> bool {
    app.ai.models_loading = false;
    match result {
        Ok(models) => {
            let current = app.ai.config.model_id.clone();
            app.ai.config.model_id =
                cellar_app_core::domain::ai_config::reconcile_model_id(&models, current.as_deref());
            app.ai.models = models;
            app.ai.error = None;
        }
        Err(error) => app.ai.error = Some(error),
    }
    true
}

fn ai_key_saved(app: &mut CellarApp, provider: String, result: Result<(), String>) -> bool {
    app.ai.models_loading = false;
    // A result for a provider the user switched away from is stale.
    if provider != app.ai.config.provider.id() {
        return false;
    }
    match result {
        Ok(()) => {
            app.ai.configured = true;
            app.ai.error = None;
            if let Some(settings) = app.modals.settings.as_mut() {
                settings.ai_key.replace_text(String::new());
                settings.ai_message = Some(Ok(format!("Key saved for {provider}")));
            }
            app.refresh_ai_models();
        }
        Err(error) => {
            app.ai.error = Some(error.clone());
            if let Some(settings) = app.modals.settings.as_mut() {
                settings.ai_message = Some(Err(error));
            }
        }
    }
    true
}

fn ai_key_deleted(app: &mut CellarApp, provider: String, result: Result<(), String>) -> bool {
    if provider != app.ai.config.provider.id() {
        return false;
    }
    match result {
        Ok(()) => {
            app.ai.configured = false;
            if let Some(settings) = app.modals.settings.as_mut() {
                settings.ai_message = Some(Ok(format!("Key removed for {provider}")));
            }
        }
        Err(error) => {
            if let Some(settings) = app.modals.settings.as_mut() {
                settings.ai_message = Some(Err(error));
            }
        }
    }
    true
}

fn ai_key_status(app: &mut CellarApp, provider: String, result: Result<bool, String>) -> bool {
    if provider != app.ai.config.provider.id() {
        return false;
    }
    match result {
        Ok(configured) if app.ai.configured != configured => {
            app.ai.configured = configured;
            true
        }
        _ => false,
    }
}

fn schema_snapshot_saved(app: &mut CellarApp, result: Result<String, String>) -> bool {
    if let Some(dialog) = app.modals.schema_compare.as_mut() {
        dialog.busy = false;
        dialog.error = None;
    }
    match result {
        Ok(label) => {
            crate::modals::invalidate_snapshots();
            if let Some(dialog) = app.modals.schema_compare.as_mut() {
                dialog.message = Some(format!("Saved snapshot: {label}"));
            }
        }
        Err(error) => {
            if let Some(dialog) = app.modals.schema_compare.as_mut() {
                dialog.error = Some(error);
            }
        }
    }
    true
}

fn ai_chunk(app: &mut CellarApp, generation: u64, text: String) -> bool {
    if app.ai.generation != generation {
        return false;
    }
    let index = match app.ai.streaming_message {
        Some(index) => index,
        None => return false,
    };
    match app.ai.messages.get_mut(index) {
        Some(message) => message.content.push_str(&text),
        None => {
            app.ai
                .messages
                .push(cellar_app_core::domain::ai_message::AiMessage {
                    role: cellar_app_core::domain::ai_message::AiRole::Model,
                    content: text,
                    api_content: None,
                    error: false,
                    total_tokens: None,
                    model: None,
                });
        }
    }
    app.panels.ai_panel_open = true;
    true
}

fn ai_finished(
    app: &mut CellarApp,
    generation: u64,
    text: String,
    total_tokens: Option<u64>,
) -> bool {
    if app.ai.generation != generation {
        return false;
    }
    app.ai.streaming = false;
    let index = app.ai.streaming_message.take();
    if let Some(message) = index.and_then(|index| app.ai.messages.get_mut(index)) {
        message.content = text;
        message.total_tokens = total_tokens;
        message.model = app.ai.config.model_id.clone();
    }
    true
}

fn ai_error(app: &mut CellarApp, generation: u64, message: String) -> bool {
    if app.ai.generation != generation {
        return false;
    }
    app.ai.streaming = false;
    if let Some(index) = app.ai.streaming_message.take()
        && let Some(entry) = app.ai.messages.get_mut(index)
    {
        entry.content = message.clone();
        entry.error = true;
    }
    app.ai.error = Some(message);
    true
}

fn ssh_trust(
    app: &mut CellarApp,
    connection_id: String,
    revision: u64,
    key: cellar_core::error::SshHostKey,
    retry: SshRetry,
) -> bool {
    if app
        .model
        .connection_revision_is_current(&connection_id, revision)
    {
        app.model.finish_connect(
            &connection_id,
            Err("SSH host key is not trusted yet".into()),
        );
    }
    let retry = match retry {
        SshRetry::Saved {
            reconnect, refresh, ..
        } => SshRetry::Saved {
            connection_id: connection_id.clone(),
            revision,
            reconnect,
            refresh,
        },
        other => other,
    };
    let prompt = SshTrustPrompt { key, retry };
    let mut dialog = ConfirmDialogState::new(
        prompt.title(),
        prompt.message(),
        prompt.confirm_label(),
        ConfirmAction::TrustSsh(prompt.clone()),
    );
    dialog.cancel_label = "Cancel".into();
    app.modals.confirm = Some(dialog);
    app.modals.ssh_trust.push_back(prompt);
    true
}

fn update_checked(
    app: &mut CellarApp,
    result: Result<Option<cellar_app_core::domain::updater_core::UpdateInfo>, String>,
) -> bool {
    use cellar_app_core::domain::updater_core::UpdateStatus;
    app.modals.updater.last_checked = Some(chrono::Local::now().to_rfc3339());
    if let Some(settings) = app.modals.settings.as_mut() {
        settings.update_status = UpdateStatus::Idle;
        settings.updating = false;
    }
    app.modals.updater.status = match result {
        Ok(Some(update)) => UpdateStatus::Available(update),
        Ok(None) => UpdateStatus::UpToDate,
        Err(error) => UpdateStatus::Error(error),
    };
    true
}

fn update_installed(app: &mut CellarApp, result: Result<String, String>) -> bool {
    use cellar_app_core::domain::updater_core::UpdateStatus;
    app.modals.updater.installing = false;
    app.modals.updater.status = match result {
        Ok(path) => {
            app.bottom.push_message(format!("Update staged at {path}"));
            UpdateStatus::Idle
        }
        Err(error) => UpdateStatus::Error(error),
    };
    true
}

fn sqlite_opened(
    app: &mut CellarApp,
    path: std::path::PathBuf,
    result: Result<cellar_core::driver::ConnectionConfig, String>,
) -> bool {
    match result {
        Ok(config) => {
            let id = config.id.clone();
            app.model.upsert_connection(config);
            app.model.toggle_connection_expanded(&id);
            app.model.select_connection(&id);
            app.spawn_connect(id);
        }
        Err(error) => {
            app.bottom
                .push_message(format!("Could not open {}: {error}", path.display()));
        }
    }
    true
}

fn connection_saved(
    app: &mut CellarApp,
    result: Result<cellar_core::driver::ConnectionConfig, String>,
    connect: bool,
) -> bool {
    match result {
        Ok(config) => {
            let id = config.id.clone();
            app.model.upsert_connection(config);
            if let Some(editor) = app.modals.connection_editor.as_mut() {
                editor.busy = None;
                editor.message = Some(Ok("Saved".into()));
            }
            app.modals.connection_editor = None;
            if connect {
                app.spawn_connect(id);
            }
        }
        Err(error) => {
            if let Some(editor) = app.modals.connection_editor.as_mut() {
                editor.busy = None;
                editor.message = Some(Err(error));
            }
        }
    }
    true
}

fn connection_deleted(
    app: &mut CellarApp,
    connection_id: String,
    result: Result<(), String>,
) -> bool {
    match result {
        Ok(()) => {
            app.model.remove_connection(&connection_id);
            app.modals.menus.connection = None;
            app.prune_tab_state();
        }
        Err(error) => app
            .bottom
            .push_message(format!("Could not delete the connection: {error}")),
    }
    true
}
