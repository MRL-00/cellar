//! The async bridge: every completion the runtime produces, and the `poll` that
//! folds them back into [`CellarApp`].
//!
//! Each `spawn_*` method clones the registry handle, the Tokio runtime handle,
//! and a [`Bridge`] (sender + Rune waker), then returns immediately. Producers
//! enqueue *then* wake, so one wake drains a whole batch.

mod ai;
mod apply;
mod apply_ai;
mod commit;
mod connections;
mod files;
mod queries;
mod schema;
mod tables;
mod updates;

pub use schema::{UsageQuery, snapshot_directory, snapshot_slug, valid_snapshot_id};

use std::path::PathBuf;

use cellar_app_core::model::TableLookupContext;
use cellar_core::driver::{ConnectionConfig, DriverInfo};
use cellar_core::error::SshHostKey;
use cellar_core::query::{QueryPlan, QueryResult, QueryResultPage, QueryResultSummary};
use cellar_core::schema::{Database, UsageReference};
use cellar_schema_diff::SchemaComparison;

use crate::state::CellarApp as App;
pub use crate::state::modals::SshRetry;

/// A sender/waker pair a Tokio task can own without borrowing the app.
#[derive(Clone)]
pub struct Bridge {
    pub tx: std::sync::mpsc::Sender<AppEvent>,
    pub waker: Option<rune::Waker>,
}

impl Bridge {
    /// Enqueue then wake — the order matters: a wake for an empty queue would
    /// poll and find nothing, and the event would sit until the next input.
    pub fn send(&self, event: AppEvent) {
        if self.tx.send(event).is_ok()
            && let Some(waker) = &self.waker
        {
            waker();
        }
    }
}

/// How many queued events one frame absorbs before asking for another poll.
pub const MAX_EVENTS_PER_TURN: usize = 512;

/// A connection that finished opening and introspecting.
pub struct ConnectedPayload {
    pub info: DriverInfo,
    pub databases: Vec<Database>,
}

/// The result of a committed change set.
pub struct CommitOutcome {
    pub sql: String,
    pub rows_affected: u64,
    pub duration_ms: u64,
}

/// Every async completion the app can receive.
///
/// Each variant is self-describing: the id, the revision/generation it belongs
/// to, and the outcome. `apply` drops anything stale, so a slow task can never
/// overwrite newer state.
pub enum AppEvent {
    Connected {
        connection_id: String,
        revision: u64,
        result: Result<ConnectedPayload, String>,
    },
    Disconnected {
        connection_id: String,
        revision: u64,
        result: Result<(), String>,
    },
    ConnectionTested {
        connection_id: String,
        generation: u64,
        result: Result<DriverInfo, String>,
    },
    SchemaLoaded {
        connection_id: String,
        revision: u64,
        result: Result<Vec<Database>, String>,
    },
    DatabasesLoaded {
        connection_id: String,
        result: Result<Vec<Database>, String>,
    },
    TablePageLoaded {
        tab_id: u64,
        generation: u64,
        result: Result<QueryResult, String>,
    },
    QueryChunk {
        tab_id: u64,
        generation: u64,
        page: QueryResultPage,
    },
    QueryFinished {
        tab_id: u64,
        generation: u64,
        summary: Box<QueryResultSummary>,
    },
    QueryFailed {
        tab_id: u64,
        generation: u64,
        message: String,
    },
    ExplainFinished {
        tab_id: u64,
        result: Result<Box<QueryPlan>, String>,
    },
    CommitFinished {
        tab_id: u64,
        result: Result<CommitOutcome, String>,
    },
    ErDiagramLoaded {
        tab_id: u64,
        result: Result<cellar_core::er::ErGraph, String>,
    },
    SchemaCompareFinished {
        tab_id: u64,
        result: Result<Box<SchemaComparison>, String>,
    },
    FindUsagesFinished {
        generation: u64,
        result: Result<Vec<UsageReference>, String>,
    },
    AiModelsLoaded {
        models: Result<Vec<cellar_app_core::domain::ai_config::AiModel>, String>,
    },
    /// A keychain write attempted from Settings. The provider is echoed so a
    /// result for a provider the user has since switched away from is ignored.
    AiKeySaved {
        provider: String,
        result: Result<(), String>,
    },
    /// A keychain delete, with the same provider echo as [`AppEvent::AiKeySaved`].
    AiKeyDeleted {
        provider: String,
        result: Result<(), String>,
    },
    /// Whether the keychain holds a key for a provider, read once at boot.
    AiKeyStatus {
        provider: String,
        result: Result<bool, String>,
    },
    /// A schema snapshot written to `~/.cellar/snapshots/`.
    SchemaSnapshotSaved {
        result: Result<String, String>,
    },
    AiChunk {
        generation: u64,
        text: String,
    },
    AiFinished {
        generation: u64,
        text: String,
        total_tokens: Option<u64>,
    },
    AiError {
        generation: u64,
        message: String,
    },
    SshTrustPrompt {
        connection_id: String,
        revision: u64,
        key: Box<SshHostKey>,
        retry: SshRetry,
    },
    UpdateCheckFinished {
        result: Result<Option<cellar_app_core::domain::updater_core::UpdateInfo>, String>,
    },
    UpdateInstallProgress {
        fraction: f32,
    },
    UpdateInstalled {
        result: Result<String, String>,
    },
    SqliteFileOpened {
        path: PathBuf,
        result: Result<ConnectionConfig, String>,
    },
    ConnectionSaved {
        result: Result<ConnectionConfig, String>,
        connect: bool,
    },
    ConnectionDeleted {
        connection_id: String,
        result: Result<(), String>,
    },
    SessionSaved {
        result: Result<(), String>,
    },
}

/// Drain queued completions into the app. Called at the start of every frame.
///
/// Returns `true` when anything changed, which Rune turns into a recommit.
pub fn poll(app: &mut App, now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = app.sync_appearance();
    let mut batch = Vec::new();
    while let Ok(event) = app.event_rx.try_recv() {
        batch.push(event);
        if batch.len() >= MAX_EVENTS_PER_TURN {
            break;
        }
    }
    let saturated = batch.len() >= MAX_EVENTS_PER_TURN;
    for event in batch {
        changed |= apply::apply(app, event);
    }
    // State that follows the model rather than an event: the AI drawer's
    // schema context and the Structure summary track the active tab, a late
    // schema load, and a reconnect. Both are cheap no-ops when nothing moved.
    changed |= app.refresh_ai_context();
    changed |= app.sync_structure_info();
    changed |= app.tick_quick_filters(now, tx);
    if saturated {
        // Work is still queued; ask for another frame so it never waits on input.
        tx.request_poll();
        changed = true;
    }
    changed
}

/// Applies one event without a `Tx`. Exposed for tests and for handlers that
/// need to fold a completion immediately.
pub fn apply_event(app: &mut App, event: AppEvent) -> bool {
    apply::apply(app, event)
}

/// Table tabs restored from a session that have not loaded their first page.
pub(crate) fn resume_table_loads(app: &mut App, connection_id: &str) {
    let pending: Vec<u64> = app
        .model
        .tabs()
        .iter()
        .filter_map(|tab| match &tab.kind {
            cellar_app_core::model::TabKind::Table { target, state, .. }
                if target.connection_id == connection_id
                    && matches!(state, cellar_app_core::model::TableLoadState::Loading) =>
            {
                Some(tab.id)
            }
            _ => None,
        })
        .collect();
    for tab_id in pending {
        app.spawn_table_page(tab_id);
    }
}

/// Open files handed to the app by Finder, a drop, or a launch argument.
pub(crate) fn open_files(app: &mut App, paths: &[PathBuf]) {
    app.open_sqlite_files(paths);
}

/// Lookup context passed through to a table load, if the tab has one.
pub(crate) fn lookup_for(app: &App, tab_id: u64) -> Option<TableLookupContext> {
    app.model.table_lookup_context(tab_id).cloned()
}
