//! Schema comparison, ER diagram loading, "Find usages", and schema snapshots.

use std::path::PathBuf;
use std::sync::Arc;

use cellar_app_core::domain::schema_compare_helpers::compare_config;
use cellar_app_core::model::SchemaCompareConfig;
use cellar_schema_diff::{SchemaSnapshot, SchemaSnapshotMeta};

use crate::runtime_bridge::AppEvent;
use crate::state::CellarApp;
use crate::state::modals::CompareSourceKind;
use crate::state::workspace_ui::FindUsagesState;

/// The folder saved schema snapshots live in (`~/.cellar/snapshots`).
pub fn snapshot_directory() -> Option<PathBuf> {
    Some(cellar_runtime::cellar_dir()?.join("snapshots"))
}

/// A filesystem-safe slug for a snapshot id (`Prod / Main` -> `prod---main`).
pub fn snapshot_slug(value: &str) -> String {
    let slug = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect::<String>();
    let slug = slug.trim_matches('-').to_lowercase();
    if slug.is_empty() {
        "snapshot".into()
    } else {
        slug
    }
}

/// Whether an id read from disk is safe to join onto the snapshot directory.
pub fn valid_snapshot_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

/// One "Find usages" request.
#[derive(Clone, Debug)]
pub struct UsageQuery {
    pub connection_id: String,
    pub database: Option<String>,
    pub schema: String,
    pub object_name: String,
    pub column_name: Option<String>,
    pub all_schemas: bool,
}

impl CellarApp {
    /// Compare the configured schemas and generate the migration script.
    pub fn spawn_schema_compare(&mut self, tab_id: u64, config: SchemaCompareConfig) {
        self.model.start_schema_compare(tab_id);
        if let Some(view) = self
            .compare_views
            .get_mut(&crate::state::workspace_ui::tab_key(tab_id))
        {
            view.applying = false;
            view.confirming = false;
            view.message = None;
        }
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = compare_config(&registry, &config)
                .await
                .map_err(|error| format!("schema comparison task failed: {error}"))
                .map(Box::new);
            bridge.send(AppEvent::SchemaCompareFinished { tab_id, result });
        });
    }

    /// Search every catalog definition that references an object or column.
    pub fn spawn_find_usages(&mut self, query: UsageQuery) {
        self.bottom.history_generation = self.bottom.history_generation.wrapping_add(1);
        let generation = self.bottom.history_generation;
        self.bottom.find_usages = Some(FindUsagesState {
            object_name: query.object_name.clone(),
            column_name: query.column_name.clone(),
            loading: true,
            ..FindUsagesState::default()
        });
        self.panels.bottom_panel_open = true;
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = registry
                .find_usages(
                    &query.connection_id,
                    query.database,
                    query.schema,
                    query.object_name,
                    query.column_name,
                    query.all_schemas,
                )
                .await
                .map_err(|error| error.to_string());
            bridge.send(AppEvent::FindUsagesFinished { generation, result });
        });
    }

    /// Capture the live schema of the side the dialog is showing into
    /// `~/.cellar/snapshots/`, so it can be compared offline later.
    pub fn spawn_save_schema_snapshot(&mut self) {
        let Some(dialog) = self.modals.schema_compare.as_ref() else {
            return;
        };
        if dialog.busy {
            return;
        }
        let draft = match dialog.side {
            crate::state::modals::CompareSide::Source => &dialog.source,
            crate::state::modals::CompareSide::Target => &dialog.target,
        };
        if draft.kind != CompareSourceKind::Live {
            self.set_snapshot_error("Pick the Live connection side to capture a snapshot.");
            return;
        }
        let Some(connection_id) = draft.connection_id.clone() else {
            self.set_snapshot_error("Choose a connection to snapshot.");
            return;
        };
        let database = draft.database.trim().to_owned();
        if database.is_empty() {
            self.set_snapshot_error("Choose a database to snapshot.");
            return;
        }
        let Some(config) = self.connection(&connection_id).cloned() else {
            self.set_snapshot_error("That connection no longer exists.");
            return;
        };
        if let Some(dialog) = self.modals.schema_compare.as_mut() {
            dialog.busy = true;
            dialog.error = None;
        }
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = async {
                let tree = registry
                    .database_for(&connection_id, &database)
                    .await
                    .map_err(|error| error.to_string())?;
                let created_at_ms = chrono::Utc::now().timestamp_millis();
                let id = format!(
                    "{}-{created_at_ms}",
                    snapshot_slug(&format!("{}-{database}", config.name))
                );
                let meta = SchemaSnapshotMeta {
                    id: id.clone(),
                    label: format!("{} · {database}", config.name),
                    engine: config.engine.as_str().to_owned(),
                    connection_id,
                    connection_name: config.name,
                    database,
                    schemas: tree
                        .schemas
                        .iter()
                        .map(|schema| schema.name.clone())
                        .collect(),
                    table_count: tree
                        .schemas
                        .iter()
                        .map(|schema| schema.tables.len())
                        .sum::<usize>() as u32,
                    created_at_ms,
                };
                let label = meta.label.clone();
                let snapshot = SchemaSnapshot {
                    meta,
                    database: tree,
                };
                let directory = snapshot_directory()
                    .ok_or_else(|| "could not resolve Cellar data directory".to_owned())?;
                tokio::fs::create_dir_all(&directory)
                    .await
                    .map_err(|error| error.to_string())?;
                tokio::fs::write(
                    directory.join(format!("{id}.json")),
                    serde_json::to_vec_pretty(&snapshot).map_err(|error| error.to_string())?,
                )
                .await
                .map_err(|error| error.to_string())?;
                Ok::<String, String>(label)
            }
            .await;
            bridge.send(AppEvent::SchemaSnapshotSaved { result });
        });
    }

    fn set_snapshot_error(&mut self, message: &str) {
        if let Some(dialog) = self.modals.schema_compare.as_mut() {
            dialog.error = Some(message.to_owned());
        }
    }

    /// Load the ER graph for a diagram tab.
    pub fn spawn_er_diagram(&mut self, tab_id: u64) {
        use cellar_app_core::model::TabKind;
        let Some(target) = self.model.tabs().iter().find_map(|tab| {
            if tab.id != tab_id {
                return None;
            }
            match &tab.kind {
                TabKind::ErDiagram { target, .. } => Some(target.clone()),
                _ => None,
            }
        }) else {
            return;
        };
        self.model.start_er_diagram(tab_id);
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = async {
                let name = target.database.clone();
                let database = registry
                    .database_for(&target.connection_id, &name)
                    .await
                    .map_err(|error| error.to_string())?;
                cellar_core::er::build_er_graph(&[database], &name, target.schemas.as_deref())
                    .ok_or_else(|| format!("database {name} is not in the schema cache"))
            }
            .await;
            bridge.send(AppEvent::ErDiagramLoaded { tab_id, result });
        });
    }
}
