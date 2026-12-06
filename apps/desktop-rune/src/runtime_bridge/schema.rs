//! Schema comparison, ER diagram loading, and "Find usages".

use std::sync::Arc;

use cellar_app_core::domain::schema_compare_helpers::compare_config;
use cellar_app_core::model::SchemaCompareConfig;

use crate::runtime_bridge::AppEvent;
use crate::state::CellarApp;
use crate::state::workspace_ui::FindUsagesState;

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
