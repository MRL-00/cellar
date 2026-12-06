//! The AI drawer's authoritative schema context, kept in step with the model.
//!
//! The transcript's inspectable "Schema context sent" panel and the header's
//! table count read `ai.context_preview` / `ai.context_chips`. Those used to be
//! filled only when a prompt was sent, so a freshly opened drawer reported
//! `0 tables` even with a schema loaded. This module recomputes them whenever
//! the active tab, its query text, or the loaded schema actually moves.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use cellar_app_core::domain::ai_config::{AiModel, AiProvider};
use cellar_app_core::domain::ai_context::{AiContextChip, ai_context};
use cellar_app_core::model::TabKind;

use crate::state::CellarApp;

/// The model a provider uses when nothing is persisted and discovery has not
/// answered yet. Never persisted on its own; discovery replaces it.
pub fn default_model_id(provider: AiProvider) -> &'static str {
    match provider {
        AiProvider::Google => "gemini-2.5-pro",
        AiProvider::Openai => "gpt-4.1",
        AiProvider::Deepseek => "deepseek-chat",
    }
}

/// A small provider catalog so the model picker is never empty while the
/// discovery round-trip is in flight. Replaced wholesale by real discovery.
pub fn default_models(provider: AiProvider) -> Vec<AiModel> {
    let ids: &[(&str, &str)] = match provider {
        AiProvider::Google => &[
            ("gemini-2.5-pro", "Gemini 2.5 Pro"),
            ("gemini-2.5-flash", "Gemini 2.5 Flash"),
        ],
        AiProvider::Openai => &[("gpt-4.1", "GPT-4.1"), ("gpt-4o", "GPT-4o")],
        AiProvider::Deepseek => &[
            ("deepseek-chat", "DeepSeek Chat"),
            ("deepseek-reasoner", "DeepSeek Reasoner"),
        ],
    };
    ids.iter()
        .map(|(id, label)| AiModel {
            id: (*id).into(),
            label: (*label).into(),
        })
        .collect()
}

impl CellarApp {
    /// The active query tab's SQL, when the active tab is a query.
    fn active_query_sql(&self) -> Option<String> {
        let tab = self.model.active_tab()?;
        self.query_editor(tab.id)
            .map(|editor| editor.sql.text.clone())
    }

    /// The schema context and chips for the active tab, computed on demand.
    pub fn ai_schema_context(&self) -> (String, Vec<AiContextChip>) {
        ai_context(&self.model, self.active_query_sql().as_deref())
    }

    /// A cheap digest of everything [`Self::ai_schema_context`] depends on: the
    /// active tab, its query text, and the shape of the loaded schema.
    pub fn ai_context_signature(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        let Some(tab) = self.model.active_tab() else {
            0u8.hash(&mut hasher);
            return hasher.finish();
        };
        tab.id.hash(&mut hasher);
        tab.title.hash(&mut hasher);
        let connection_id = match &tab.kind {
            TabKind::Table { target, .. } => {
                "table".hash(&mut hasher);
                hash_target(&mut hasher, &target.connection_id, &target.database);
                target.schema.hash(&mut hasher);
                target.table.hash(&mut hasher);
                target.connection_id.as_str()
            }
            TabKind::Query { target, .. } => {
                "query".hash(&mut hasher);
                hash_target(&mut hasher, &target.connection_id, &target.database);
                if let Some(editor) = self.query_editor(tab.id) {
                    editor.sql.text.hash(&mut hasher);
                }
                target.connection_id.as_str()
            }
            TabKind::ErDiagram { target, .. } => {
                "er".hash(&mut hasher);
                hash_target(&mut hasher, &target.connection_id, &target.database);
                target.connection_id.as_str()
            }
            TabKind::SchemaCompare { .. } => {
                // No schema context is offered for a comparison tab.
                "compare".hash(&mut hasher);
                return hasher.finish();
            }
        };
        let (databases, tables, columns) = self.schema_shape(connection_id);
        databases.hash(&mut hasher);
        tables.hash(&mut hasher);
        columns.hash(&mut hasher);
        hasher.finish()
    }

    /// `(databases, tables, columns)` loaded for a connection.
    fn schema_shape(&self, connection_id: &str) -> (usize, usize, usize) {
        let databases = self.model.databases(connection_id);
        let mut tables = 0;
        let mut columns = 0;
        for database in databases {
            for schema in &database.schemas {
                tables += schema.tables.len();
                columns += schema
                    .tables
                    .iter()
                    .map(|table| table.columns.len())
                    .sum::<usize>();
            }
        }
        (databases.len(), tables, columns)
    }

    /// Recompute the context chips and preview when its inputs moved.
    ///
    /// The first tick only adopts the current signature: a preview restored or
    /// seeded by a caller is left untouched until something it describes
    /// changes. Returns true when the drawer's context changed.
    pub fn refresh_ai_context(&mut self) -> bool {
        let signature = self.ai_context_signature();
        match self.ai.context_signature {
            Some(previous) if previous == signature => return false,
            // A preview restored or seeded by a caller describes the same tab
            // until something it names actually changes.
            None if !self.ai.context_preview.is_empty() => {
                self.ai.context_signature = Some(signature);
                return false;
            }
            _ => {}
        }
        self.ai.context_signature = Some(signature);
        let (context, chips) = self.ai_schema_context();
        self.ai.context_preview = context;
        self.ai.context_chips = chips
            .iter()
            .map(|chip| format!("{}: {}", chip.kind, chip.value))
            .collect();
        true
    }

    /// Forget the digest and recompute now, after a restore or a reset.
    pub fn reload_ai_context(&mut self) -> bool {
        self.ai.context_signature = None;
        self.ai.context_preview.clear();
        self.refresh_ai_context()
    }
}

fn hash_target(hasher: &mut DefaultHasher, connection_id: &str, database: &str) {
    connection_id.hash(hasher);
    database.hash(hasher);
}

#[cfg(test)]
mod tests {
    use super::{default_model_id, default_models};
    use cellar_app_core::domain::ai_config::AiProvider;
    use cellar_core::driver::{ConnectionConfig, Engine, SslMode};
    use cellar_core::schema::{Column, Database, Schema, Table};

    use crate::state::CellarApp;

    fn connection() -> ConnectionConfig {
        ConnectionConfig {
            id: "conn".into(),
            name: "Local".into(),
            engine: Engine::Postgres,
            host: "localhost".into(),
            port: 5432,
            database: "app".into(),
            user: "cellar".into(),
            ssl_mode: SslMode::Disable,
            ssh: None,
            env_tag: None,
            application_name: None,
            color: None,
        }
    }

    fn users() -> Table {
        Table {
            name: "users".into(),
            schema: "public".into(),
            row_count: None,
            columns: vec![Column {
                name: "id".into(),
                data_type: "int8".into(),
                nullable: false,
                default: None,
                is_primary_key: true,
                ordinal: 0,
                comment: None,
            }],
            primary_key: vec!["id".into()],
            foreign_keys: Vec::new(),
            indexes: Vec::new(),
        }
    }

    fn database() -> Database {
        Database {
            name: "app".into(),
            is_default: true,
            schemas: vec![Schema {
                name: "public".into(),
                tables: vec![users()],
                views: Vec::new(),
            }],
        }
    }

    #[test]
    fn opening_a_table_tab_populates_the_schema_context() {
        let mut app = CellarApp::headless(vec![connection()]);
        app.model.finish_connect("conn", Ok(vec![database()]));
        app.reload_ai_context();
        assert!(app.ai.context_preview.is_empty(), "no tab yet");

        let (tab_id, _) = app.model.open_table(cellar_app_core::model::TableTarget {
            connection_id: "conn".into(),
            database: "app".into(),
            schema: "public".into(),
            table: "users".into(),
        });
        app.model.select_tab(tab_id);
        assert!(app.refresh_ai_context(), "the tab switch recomputes");
        assert!(
            app.ai.context_preview.contains("public.users ("),
            "the sent context names the real table: {}",
            app.ai.context_preview
        );
        assert!(app.ai.context_preview.contains("id int8 [pk]"));
        assert_eq!(
            app.ai.context_chips,
            ["schema: public", "table: public.users"]
        );
        assert!(!app.refresh_ai_context(), "an unchanged frame is a no-op");

        // Late schema metadata (a reconnect that adds a table) refreshes it.
        let mut wider = database();
        wider.schemas[0].tables.push(Table {
            name: "orders".into(),
            ..users()
        });
        app.model.finish_connect("conn", Ok(vec![wider]));
        assert!(app.refresh_ai_context());
        assert!(app.ai.context_preview.contains("public.users ("));
    }

    #[test]
    fn a_seeded_preview_survives_until_its_inputs_change() {
        let mut app = CellarApp::headless(vec![connection()]);
        app.ai.context_preview = "seeded".into();
        assert!(!app.refresh_ai_context(), "the first tick only adopts");
        assert_eq!(app.ai.context_preview, "seeded");
        let (tab_id, _) = app.model.open_table(cellar_app_core::model::TableTarget {
            connection_id: "conn".into(),
            database: "app".into(),
            schema: "public".into(),
            table: "users".into(),
        });
        app.model.select_tab(tab_id);
        assert!(app.refresh_ai_context());
        assert_ne!(app.ai.context_preview, "seeded");
    }

    #[test]
    fn every_provider_has_a_model_before_discovery_answers() {
        for provider in [AiProvider::Google, AiProvider::Openai, AiProvider::Deepseek] {
            let models = default_models(provider);
            assert!(!models.is_empty());
            assert!(
                models
                    .iter()
                    .any(|model| model.id == default_model_id(provider)),
                "the default model is offered"
            );
        }
    }
}
