//! Demo rows, tables, and schemas the snapshot scenes paint.
//!
//! Nothing here talks to a database: the fixtures are built in memory so a
//! `--scene` render is byte-identical on any machine.

use cellar_core::driver::{ConnectionConfig, Engine, EnvTag, SslMode};
use cellar_core::query::{NoticeCapture, QueryResult};
use cellar_core::schema::{Column, Database, ForeignKey, Schema, Table, View};
use cellar_core::value::{CellValue, ColumnMeta, Row};

use super::{LOCAL, PROD, STAGING};

pub(super) fn demo_connections() -> Vec<ConnectionConfig> {
    vec![
        ConnectionConfig {
            id: PROD.into(),
            name: "Prod · Main".into(),
            engine: Engine::Postgres,
            host: "db.cellar.app".into(),
            port: 5432,
            database: "appdb".into(),
            user: "cellar_ro".into(),
            ssl_mode: SslMode::Require,
            ssh: None,
            env_tag: Some(EnvTag::Prod),
            application_name: Some("Cellar".into()),
            color: Some("#c44a4a".into()),
        },
        ConnectionConfig {
            id: STAGING.into(),
            name: "Staging".into(),
            engine: Engine::Postgres,
            host: "staging.cellar.app".into(),
            port: 5432,
            database: "appdb_staging".into(),
            user: "cellar".into(),
            ssl_mode: SslMode::Prefer,
            ssh: None,
            env_tag: Some(EnvTag::Staging),
            application_name: Some("Cellar".into()),
            color: Some("#e3b341".into()),
        },
        ConnectionConfig {
            id: LOCAL.into(),
            name: "Local scratch".into(),
            engine: Engine::Sqlite,
            host: String::new(),
            port: 0,
            database: "scratch.db".into(),
            user: String::new(),
            ssl_mode: SslMode::Disable,
            ssh: None,
            env_tag: Some(EnvTag::Local),
            application_name: None,
            color: Some("#4dd4d4".into()),
        },
    ]
}

pub(super) fn demo_databases() -> Vec<Database> {
    vec![
        Database {
            name: "appdb".into(),
            is_default: true,
            schemas: vec![
                Schema {
                    name: "public".into(),
                    tables: vec![
                        organizations_table(),
                        users_table(),
                        orders_table(),
                        invoices_table(),
                    ],
                    views: vec![View {
                        name: "active_users".into(),
                        schema: "public".into(),
                        columns: vec![column("id", "uuid", true), column("email", "text", false)],
                        definition: Some("SELECT id, email FROM users WHERE active".into()),
                    }],
                },
                Schema {
                    name: "auth".into(),
                    tables: vec![Table {
                        name: "sessions".into(),
                        schema: "auth".into(),
                        row_count: Some(4_182),
                        columns: vec![
                            column("id", "uuid", true),
                            column("user_id", "uuid", false),
                            column("expires_at", "timestamptz", false),
                        ],
                        primary_key: vec!["id".into()],
                        foreign_keys: vec![ForeignKey {
                            name: "sessions_user_id_fkey".into(),
                            columns: vec!["user_id".into()],
                            referenced_schema: "public".into(),
                            referenced_table: "users".into(),
                            referenced_columns: vec!["id".into()],
                        }],
                        indexes: Vec::new(),
                    }],
                    views: Vec::new(),
                },
            ],
        },
        Database {
            name: "analytics".into(),
            is_default: false,
            schemas: vec![Schema {
                name: "events".into(),
                tables: vec![Table {
                    name: "page_views".into(),
                    schema: "events".into(),
                    row_count: Some(9_284_113),
                    columns: vec![
                        column("id", "bigint", true),
                        column("path", "text", false),
                        column("payload", "jsonb", true),
                    ],
                    primary_key: vec!["id".into()],
                    foreign_keys: Vec::new(),
                    indexes: Vec::new(),
                }],
                views: Vec::new(),
            }],
        },
    ]
}

pub(super) fn column(name: &str, data_type: &str, nullable: bool) -> Column {
    Column {
        name: name.into(),
        data_type: data_type.into(),
        nullable,
        default: None,
        is_primary_key: false,
        ordinal: 1,
        comment: None,
    }
}

/// The foreign-key target for `users.org_id` and `orders.org_id`, so the grid's
/// link badge resolves instead of rendering as unavailable.
pub(super) fn organizations_table() -> Table {
    Table {
        name: "organizations".into(),
        schema: "public".into(),
        row_count: Some(2_184),
        columns: vec![
            pk("id", "uuid"),
            column("plan", "text", false),
            column("status", "text", false),
        ],
        primary_key: vec!["id".into()],
        foreign_keys: Vec::new(),
        indexes: Vec::new(),
    }
}

pub(super) fn users_table() -> Table {
    let columns = vec![
        pk("id", "uuid"),
        column("email", "text", false),
        column("full_name", "text", true),
        column("status", "text", false),
        column("plan", "text", false),
        foreign_key_column("org_id", "uuid"),
        column("avatar_url", "text", true),
        column("metadata", "jsonb", true),
        column("last_seen_at", "timestamptz", true),
        column("credits", "int4", false),
        column("created_at", "timestamptz", false),
        column("notes", "text", true),
    ];
    Table {
        name: "users".into(),
        schema: "public".into(),
        row_count: Some(128_402),
        columns,
        primary_key: vec!["id".into()],
        foreign_keys: vec![ForeignKey {
            name: "users_org_id_fkey".into(),
            columns: vec!["org_id".into()],
            referenced_schema: "public".into(),
            referenced_table: "organizations".into(),
            referenced_columns: vec!["id".into()],
        }],
        indexes: Vec::new(),
    }
}

pub(super) fn orders_table() -> Table {
    Table {
        name: "orders".into(),
        schema: "public".into(),
        row_count: Some(41_889),
        columns: vec![
            pk("id", "uuid"),
            foreign_key_column("user_id", "uuid"),
            column("total_cents", "int4", false),
            column("placed_at", "timestamptz", false),
        ],
        primary_key: vec!["id".into()],
        foreign_keys: vec![ForeignKey {
            name: "orders_user_id_fkey".into(),
            columns: vec!["user_id".into()],
            referenced_schema: "public".into(),
            referenced_table: "users".into(),
            referenced_columns: vec!["id".into()],
        }],
        indexes: Vec::new(),
    }
}

pub(super) fn invoices_table() -> Table {
    Table {
        name: "invoices".into(),
        schema: "public".into(),
        row_count: Some(9_811),
        columns: vec![
            pk("id", "uuid"),
            foreign_key_column("order_id", "uuid"),
            column("amount_cents", "int4", false),
            column("paid", "bool", false),
        ],
        primary_key: vec!["id".into()],
        foreign_keys: Vec::new(),
        indexes: Vec::new(),
    }
}

pub(super) fn pk(name: &str, data_type: &str) -> Column {
    Column {
        name: name.into(),
        data_type: data_type.into(),
        nullable: false,
        default: None,
        is_primary_key: true,
        ordinal: 0,
        comment: None,
    }
}

pub(super) fn foreign_key_column(name: &str, data_type: &str) -> Column {
    Column {
        name: name.into(),
        data_type: data_type.into(),
        nullable: true,
        default: None,
        is_primary_key: false,
        ordinal: 5,
        comment: Some("references another table".into()),
    }
}

pub(super) fn column_index(result: &QueryResult, name: &str) -> usize {
    result
        .columns
        .iter()
        .position(|column| column.name == name)
        .unwrap_or(0)
}

/// Twelve rows that exercise NULL, foreign-key, and JSON rendering.
pub(super) fn users_page() -> QueryResult {
    let columns = vec![
        meta("id", "uuid", false),
        meta("email", "text", false),
        meta("full_name", "text", true),
        meta("status", "text", false),
        meta("plan", "text", false),
        meta("org_id", "uuid", true),
        meta("avatar_url", "text", true),
        meta("metadata", "jsonb", true),
        meta("last_seen_at", "timestamptz", true),
        meta("credits", "int4", false),
        meta("created_at", "timestamptz", false),
        meta("notes", "text", true),
    ];
    let rows = (0..12).map(user_row).collect::<Vec<_>>();
    QueryResult {
        columns,
        rows,
        notices: Vec::new(),
        notice_capture: NoticeCapture::unsupported("snapshot scene"),
        rows_affected: None,
        duration_ms: 38,
        truncated: false,
        total_rows: Some(128_402),
    }
}

pub(super) fn meta(name: &str, data_type: &str, nullable: bool) -> ColumnMeta {
    ColumnMeta {
        name: name.into(),
        data_type: data_type.into(),
        nullable,
    }
}

pub(super) fn user_row(index: usize) -> Row {
    let people = [
        ("ada@cellar.dev", Some("Ada Whitfield"), "active", "team"),
        ("bo@cellar.dev", Some("Bo Ngata"), "active", "solo"),
        ("cai@cellar.dev", None, "invited", "trial"),
        ("dana@cellar.dev", Some("Dana Okafor"), "active", "team"),
        ("eli@cellar.dev", Some("Eli Marsh"), "paused", "scale"),
        ("fen@cellar.dev", None, "invited", "trial"),
        ("gia@cellar.dev", Some("Gia Rosso"), "active", "solo"),
        ("hue@cellar.dev", Some("Hue Tran"), "active", "team"),
        ("iri@cellar.dev", None, "disabled", "trial"),
        ("jo@cellar.dev", Some("Jo Amaru"), "active", "scale"),
        ("kai@cellar.dev", Some("Kai Latu"), "active", "team"),
        ("lin@cellar.dev", None, "active", "solo"),
    ];
    let (email, name, status, plan) = people[index];
    vec![
        CellValue::Text(format!("2f0c0fc6-9a7c-4f3b-9d10-6d0a1f{:08x}", index)),
        CellValue::Text(email.into()),
        name.map_or(CellValue::Null, |name| CellValue::Text(name.into())),
        CellValue::Text(status.into()),
        CellValue::Text(plan.into()),
        if index % 4 == 3 {
            CellValue::Null
        } else {
            CellValue::Text(format!("8dfada7c-6bf2-4d5e-9f13-22b7c9e0{:04x}", index))
        },
        if index.is_multiple_of(3) {
            CellValue::Text(format!("https://cdn.cellar.dev/avatars/{index}.png"))
        } else {
            CellValue::Null
        },
        CellValue::Json(serde_json::json!({
            "signup_source": "docs",
            "seats": index % 5 + 1,
            "flags": ["beta"],
        })),
        if index % 5 == 2 {
            CellValue::Null
        } else {
            CellValue::Text(format!(
                "2025-{:02}-{:02} 09:4{}:12+00",
                index % 9 + 1,
                index + 1,
                index % 6
            ))
        },
        CellValue::Int((index as i64 * 137) % 900 + 40),
        CellValue::Text(format!(
            "2024-{:02}-{:02} 08:15:00+00",
            10 + index % 2,
            index + 1
        )),
        if index % 3 == 1 {
            CellValue::Null
        } else {
            CellValue::Text("onboarding call booked".into())
        },
    ]
}
