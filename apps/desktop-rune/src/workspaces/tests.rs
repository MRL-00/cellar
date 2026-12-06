//! Headless tests for every workspace: the query editor and its completion
//! menu, all six bottom-panel tabs, the AI drawer, the ER canvas, and the
//! schema comparison.
//!
//! The shared harness lives here; each area's assertions sit in a child module.

mod ai;
mod diagrams;
mod panels;
mod query;

use cellar_core::driver::{ConnectionConfig, Engine, EnvTag, SslMode};
use cellar_core::schema::{Column, Database, ForeignKey, Index, Schema, Table};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

use crate::DEFAULT_SIZE;
use crate::state::CellarApp;
use crate::state::workspace_ui::{QueryEditorState, tab_key};
use crate::view;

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
        env_tag: Some(EnvTag::Local),
        application_name: None,
        color: None,
    }
}

fn column(name: &str, data_type: &str, primary: bool) -> Column {
    Column {
        name: name.into(),
        data_type: data_type.into(),
        nullable: !primary,
        default: None,
        is_primary_key: primary,
        ordinal: 1,
        comment: None,
    }
}

fn users_table() -> Table {
    Table {
        name: "users".into(),
        schema: "public".into(),
        row_count: Some(42),
        columns: vec![
            column("id", "int8", true),
            column("email", "text", false),
            column("org_id", "int8", false),
        ],
        primary_key: vec!["id".into()],
        foreign_keys: vec![ForeignKey {
            name: "users_org_fk".into(),
            columns: vec!["org_id".into()],
            referenced_schema: "public".into(),
            referenced_table: "orgs".into(),
            referenced_columns: vec!["id".into()],
        }],
        indexes: vec![Index {
            name: "users_email_idx".into(),
            columns: vec!["email".into()],
            unique: true,
            primary: false,
        }],
    }
}

fn database() -> Database {
    Database {
        name: "app".into(),
        is_default: true,
        schemas: vec![Schema {
            name: "public".into(),
            tables: vec![users_table()],
            views: Vec::new(),
        }],
    }
}

/// An app with one connected Postgres connection and its schema loaded.
fn connected_app() -> CellarApp {
    let mut app = CellarApp::headless(vec![connection()]);
    app.model.finish_connect("conn", Ok(vec![database()]));
    app
}

fn app_with_query(sql: &str) -> (CellarApp, u64) {
    let mut app = connected_app();
    let tab_id = app.model.new_query(cellar_app_core::model::QueryTarget {
        connection_id: "conn".into(),
        database: "app".into(),
    });
    let mut editor = QueryEditorState::new(sql);
    editor.sql.set_caret(sql.len());
    app.query_editors.insert(tab_key(tab_id), editor);
    (app, tab_id)
}

fn render(app: CellarApp) -> Runtime<CellarApp> {
    let mut runtime = Runtime::new(app, view, DEFAULT_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime
}

fn texts(runtime: &Runtime<CellarApp>) -> Vec<String> {
    runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.text)
        .collect()
}

fn has_text(runtime: &Runtime<CellarApp>, needle: &str) -> bool {
    texts(runtime).iter().any(|text| text.contains(needle))
}

/// The drawn rect of the first element with `key`, for layout assertions.
fn rect(runtime: &Runtime<CellarApp>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .map(|element| element.rect)
        .unwrap_or_else(|| panic!("missing {key}"))
}

/// The drawn fill of the first element with `key`.
fn fill(runtime: &Runtime<CellarApp>, key: &str) -> rune::Color {
    runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .map(|element| element.fill)
        .unwrap_or_else(|| panic!("missing {key}"))
}

fn key(key: Key) -> KeyEvent {
    KeyEvent {
        key,
        mods: Mods::default(),
    }
}
