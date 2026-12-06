//! Parity checks for the state that follows real database metadata: catalog
//! column types, the AI model selection, and the query results bridge.

use cellar_app_core::domain::ai_config::{AiModel, AiProvider};
use cellar_app_core::model::{QueryTarget, TableTarget};
use cellar_core::driver::{ConnectionConfig, Engine, SslMode};
use cellar_core::query::{NoticeCapture, QueryResult, QueryResultPage};
use cellar_core::schema::{Column, Database, ForeignKey, Index, Schema, Table};
use cellar_core::value::{CellValue, ColumnMeta};

use crate::runtime_bridge::{self, AppEvent};
use crate::state::CellarApp;

fn connection() -> ConnectionConfig {
    ConnectionConfig {
        id: "conn".into(),
        name: "epicdb".into(),
        engine: Engine::Mssql,
        host: "localhost".into(),
        port: 1433,
        database: "epicdb".into(),
        user: "cellar".into(),
        ssl_mode: SslMode::Disable,
        ssh: None,
        env_tag: None,
        application_name: None,
        color: None,
    }
}

fn column(name: &str, data_type: &str, nullable: bool, primary: bool) -> Column {
    Column {
        name: name.into(),
        data_type: data_type.into(),
        nullable,
        default: None,
        is_primary_key: primary,
        ordinal: 0,
        comment: None,
    }
}

fn compositions() -> Table {
    Table {
        name: "Compositions".into(),
        schema: "epiczone".into(),
        row_count: Some(11),
        columns: vec![
            column("Id", "uniqueidentifier", false, true),
            column("Enabled", "bit", false, false),
            column("JsonData", "nvarchar(max)", true, false),
            column("ExperienceId", "uniqueidentifier", true, false),
            column("TenantId", "uniqueidentifier", true, false),
            column("CreatedAt", "datetime2(7)", false, false),
        ],
        primary_key: vec!["Id".into()],
        foreign_keys: vec![ForeignKey {
            name: "FK_Compositions_Tenant".into(),
            columns: vec!["TenantId".into()],
            referenced_schema: "epiczone".into(),
            referenced_table: "Tenants".into(),
            referenced_columns: vec!["Id".into()],
        }],
        indexes: vec![Index {
            name: "PK_Compositions".into(),
            columns: vec!["Id".into()],
            unique: true,
            primary: true,
        }],
    }
}

fn database() -> Database {
    Database {
        name: "epicdb".into(),
        is_default: true,
        schemas: vec![Schema {
            name: "epiczone".into(),
            tables: vec![compositions()],
            views: Vec::new(),
        }],
    }
}

fn target() -> TableTarget {
    TableTarget {
        connection_id: "conn".into(),
        database: "epicdb".into(),
        schema: "epiczone".into(),
        table: "Compositions".into(),
    }
}

fn wire_meta(name: &str) -> ColumnMeta {
    ColumnMeta {
        name: name.into(),
        data_type: "guid".into(),
        nullable: true,
    }
}

/// What the SQL Server wire protocol reports for the table: no `bit`, no
/// `uniqueidentifier`, no length on the `nvarchar`.
fn wire_columns() -> Vec<ColumnMeta> {
    vec![
        wire_meta("Id"),
        ColumnMeta {
            name: "Enabled".into(),
            data_type: "bitn".into(),
            nullable: true,
        },
        ColumnMeta {
            name: "JsonData".into(),
            data_type: "nvarchar".into(),
            nullable: true,
        },
        wire_meta("ExperienceId"),
        wire_meta("TenantId"),
        ColumnMeta {
            name: "CreatedAt".into(),
            data_type: "datetimen".into(),
            nullable: true,
        },
    ]
}

fn connected() -> CellarApp {
    let mut app = CellarApp::headless(vec![connection()]);
    app.model.finish_connect("conn", Ok(vec![database()]));
    app
}

fn result(columns: Vec<ColumnMeta>, rows: Vec<Vec<CellValue>>) -> QueryResult {
    QueryResult {
        columns,
        rows,
        notices: Vec::new(),
        notice_capture: NoticeCapture::unsupported("test"),
        rows_affected: None,
        duration_ms: 3,
        truncated: true,
        total_rows: Some(11),
    }
}

#[test]
fn a_loaded_page_fits_uuid_and_json_columns_to_their_values() {
    let mut app = connected();
    let (tab_id, _) = app.model.open_table(target());
    app.model.select_tab(tab_id);
    assert!(app.model.begin_table_load(tab_id, None).is_some());
    let generation = app.model.next_table_load(tab_id);

    // The side-by-side shape: 36-character UUID keys and a wide JSON document.
    let uuid = "41b6fb5f-905e-478f-b25f-01c73d890a07";
    let json = r#"{"site":"epiczone","tier":"gold","flags":["beta","eu-west"]}"#;
    let page = result(
        vec![
            wire_meta("Id"),
            ColumnMeta {
                name: "JsonData".into(),
                data_type: "nvarchar".into(),
                nullable: true,
            },
        ],
        vec![vec![
            CellValue::Text(uuid.into()),
            CellValue::Text(json.into()),
        ]],
    );
    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::TablePageLoaded {
            tab_id,
            generation,
            result: Ok(page),
        }
    ));

    let grid = app.table_grid(tab_id).expect("grid state");
    let uuid_width = grid.table.column_width("c0").expect("fitted uuid width");
    let json_width = grid.table.column_width("c1").expect("fitted json width");
    assert!(
        uuid_width >= 240.,
        "a 36-char UUID shows in full, got {uuid_width}"
    );
    assert!(
        json_width >= 320.,
        "a wide JSON column is not squished, got {json_width}"
    );
    assert!(json_width > uuid_width);
}

#[test]
fn a_table_page_takes_its_exact_types_from_the_catalog() {
    let mut app = connected();
    let (tab_id, _) = app.model.open_table(target());
    app.model.select_tab(tab_id);
    // Mirror `spawn_table_page`: begin the load, then take its generation.
    assert!(app.model.begin_table_load(tab_id, None).is_some());
    let generation = app.model.next_table_load(tab_id);

    let page = result(
        wire_columns(),
        vec![vec![
            CellValue::Text("c1".into()),
            CellValue::Bool(true),
            CellValue::Text("{}".into()),
            CellValue::Null,
            CellValue::Text("t1".into()),
            CellValue::Text("2024-01-01".into()),
        ]],
    );
    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::TablePageLoaded {
            tab_id,
            generation,
            result: Ok(page),
        }
    ));

    let grid = app.table_grid(tab_id).expect("grid state");
    let types = grid
        .columns
        .iter()
        .map(|column| column.data_type.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        types,
        ["guid", "bit", "nvarchar", "guid", "guid", "datetime2(7)"],
        "only meaningless wire types take the catalog's name; the concise \
         display types GPUI renders (`guid`, `nvarchar`) survive"
    );
    assert!(
        !grid.columns[0].nullable,
        "the primary key is proven not-null"
    );
    assert!(grid.columns[2].nullable, "the JSON column stays nullable");
    // Every column is fitted to its header and values on load, the way GPUI
    // sizes a fresh grid, instead of sitting at the 170pt default.
    for index in 0..grid.columns.len() {
        let width = grid.table.column_width(&format!("c{index}"));
        assert!(
            width.is_some_and(|width| (64.0..=600.0).contains(&width)),
            "column {index} was not fitted: {width:?}"
        );
    }
    assert!(
        grid.table.column_width("c0").unwrap() >= 64.,
        "the width lives on the column id the grid draws with"
    );

    // The export path renders from this summary, so it must survive the page.
    let summary = grid.summary.as_ref().expect("summary");
    assert!(summary.truncated);
    assert_eq!(summary.total_rows, Some(11));
    assert_eq!(grid.to_result().total_rows, Some(11));
    assert!(grid.to_result().truncated);
}

#[test]
fn the_structure_summary_follows_the_active_table() {
    let mut app = connected();
    let (tab_id, _) = app.model.open_table(target());
    app.model.select_tab(tab_id);
    app.model.begin_table_load(tab_id, None);
    let generation = app.model.next_table_load(tab_id);
    runtime_bridge::apply_event(
        &mut app,
        AppEvent::TablePageLoaded {
            tab_id,
            generation,
            result: Ok(result(wire_columns(), Vec::new())),
        },
    );

    let info = app.bottom.structure_info.clone().expect("structure info");
    assert!(info.starts_with("epiczone.Compositions"));
    assert!(info.contains("6 columns, 1 index, 1 foreign key, pk (Id)"));
    assert!(info.contains("Enabled bit [not null]"));
    assert!(info.contains("JsonData nvarchar(max)"));
    assert!(info.contains("TenantId uniqueidentifier [fk]"));

    // No table tab, no structure.
    app.model.close_tab(tab_id);
    assert!(app.sync_structure_info());
    assert!(app.bottom.structure_info.is_none());
}

#[test]
fn a_select_star_result_is_enriched_from_the_matching_relation() {
    let mut app = connected();
    let tab_id = app.model.new_query(QueryTarget {
        connection_id: "conn".into(),
        database: "epicdb".into(),
    });
    app.model.select_tab(tab_id);
    app.query_editor_mut(tab_id);

    let page = QueryResultPage {
        columns: wire_columns(),
        rows: vec![vec![CellValue::Null, CellValue::Bool(false)]],
        offset: 0,
    };
    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::QueryChunk {
            tab_id,
            generation: 0,
            page,
        }
    ));

    let editor = app.query_editor(tab_id).expect("editor");
    assert_eq!(editor.result.columns[0].data_type, "guid");
    assert_eq!(editor.result.columns[1].data_type, "bit");
    assert_eq!(editor.result.columns[2].data_type, "nvarchar");
    assert_eq!(editor.result.rows.len(), 1);
}

#[test]
fn ai_selection_follows_the_configured_provider() {
    let mut app = connected();
    app.ai.config.provider = AiProvider::Google;
    app.ai.config.model_id = Some("gemini-2.5-pro".into());

    // Discovery offers models: the current one survives, or the first wins.
    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::AiModelsLoaded {
            models: Ok(vec![
                AiModel {
                    id: "gemini-2.5-flash".into(),
                    label: "Gemini 2.5 Flash".into(),
                },
                AiModel {
                    id: "gemini-2.5-pro".into(),
                    label: "Gemini 2.5 Pro".into(),
                },
            ]),
        }
    ));
    assert_eq!(app.ai.models.len(), 2);
    assert_eq!(app.ai.config.model_id.as_deref(), Some("gemini-2.5-pro"));
    assert!(app.ai.configured);

    // A provider with no key answers with no models: GPUI clears the selection,
    // so the composer reads `No model` and the empty state offers
    // `Configure a provider`.
    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::AiModelsLoaded { models: Ok(vec![]) }
    ));
    assert!(!app.ai.configured);
    assert_eq!(app.ai.config.model_id, None);
    assert!(app.ai.models.is_empty());

    // Switching provider seeds nothing: that provider's key is unknown until
    // the keychain and discovery answer.
    app.select_ai_provider(AiProvider::Deepseek);
    assert_eq!(app.ai.config.model_id, None);
    assert!(app.ai.models.is_empty());
}

#[test]
fn an_absent_key_status_leaves_the_drawer_unconfigured() {
    let mut app = connected();
    app.ai.config.model_id = Some("gpt-4.1".into());
    app.ai.config.provider = AiProvider::Openai;

    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::AiKeyStatus {
            provider: "openai".into(),
            result: Ok(true),
        }
    ));
    assert!(app.ai.configured);
    assert_eq!(app.ai.config.model_id.as_deref(), Some("gpt-4.1"));

    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::AiKeyStatus {
            provider: "openai".into(),
            result: Ok(false),
        }
    ));
    assert!(!app.ai.configured);
    assert_eq!(
        app.ai.config.model_id, None,
        "no key means no model, exactly as GPUI's empty discovery answers"
    );

    // A status echo for a provider the user moved away from is stale.
    assert!(!runtime_bridge::apply_event(
        &mut app,
        AppEvent::AiKeyStatus {
            provider: "google".into(),
            result: Ok(true),
        }
    ));
    assert!(!app.ai.configured);
}
