//! Schema compare: resolving both sides of a comparison and the labels the
//! dialog and statement list render.

use std::path::{Path, PathBuf};

use cellar_core::{
    driver::Engine,
    schema::{Column, Schema},
};
use cellar_runtime::ConnectionRegistry;
use cellar_schema_diff::{
    compare, ChangeStatus, Dialect, SchemaComparison, SchemaSnapshot, TableDiff,
};

use crate::model::{SchemaCompareConfig, SchemaCompareSource};
use crate::theme_tokens::{DynamicColor, FG_MUTED, INSERT, PROD, WARN};

/// A resolved comparison side: the schema, the label the dialog shows, and the
/// SQL dialect to generate statements in.
pub struct ResolvedSource {
    pub schema: Schema,
    pub label: String,
    pub dialect: Dialect,
}

/// Compares the configured source against the target, in the Cellar data
/// directory's snapshot store.
pub async fn compare_config(
    registry: &ConnectionRegistry,
    config: &SchemaCompareConfig,
) -> Result<SchemaComparison, String> {
    let base = cellar_runtime::cellar_dir().unwrap_or_default();
    compare_config_in(registry, config, &base).await
}

/// [`compare_config`] with an explicit snapshot directory.
pub async fn compare_config_in(
    registry: &ConnectionRegistry,
    config: &SchemaCompareConfig,
    snapshot_dir: &Path,
) -> Result<SchemaComparison, String> {
    let source = resolve_source(registry, &config.source, snapshot_dir).await?;
    let target = resolve_source(registry, &config.target, snapshot_dir).await?;
    let namespace = source.schema.name.clone();
    Ok(compare(
        &source.schema,
        &target.schema,
        source.label,
        target.label,
        &namespace,
        source.dialect,
    ))
}

/// Resolves one side of the comparison, reading a snapshot from disk when the
/// side is not live.
pub async fn resolve_source(
    registry: &ConnectionRegistry,
    source: &SchemaCompareSource,
    snapshot_dir: &Path,
) -> Result<ResolvedSource, String> {
    match source {
        SchemaCompareSource::Live {
            connection_id,
            database,
            schema,
            label,
        } => {
            let resolved = registry
                .schema_for(connection_id, database, schema)
                .await
                .map_err(|error| error.to_string())?;
            let dialect = dialect_for(registry.engine_for(connection_id).await);
            Ok(ResolvedSource {
                schema: resolved,
                label: label
                    .clone()
                    .unwrap_or_else(|| format!("{database} / {schema}")),
                dialect,
            })
        }
        SchemaCompareSource::Snapshot { id, schema, label } => {
            resolve_snapshot(snapshot_dir, id, schema, label.as_deref())
        }
    }
}

/// Reads a saved snapshot and returns the named schema from it.
pub fn resolve_snapshot(
    snapshot_dir: &Path,
    id: &str,
    schema: &str,
    label: Option<&str>,
) -> Result<ResolvedSource, String> {
    let path = snapshot_path(snapshot_dir, id)?;
    let raw = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let snapshot: SchemaSnapshot = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
    let resolved = snapshot
        .database
        .schemas
        .into_iter()
        .find(|candidate| candidate.name == *schema)
        .ok_or_else(|| format!("snapshot {id} does not contain schema {schema}"))?;
    Ok(ResolvedSource {
        schema: resolved,
        label: label
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{} / {schema}", snapshot.meta.label)),
        dialect: dialect_for_str(&snapshot.meta.engine),
    })
}

/// The on-disk path of a snapshot, refusing ids that could escape the store.
pub fn snapshot_path(snapshot_dir: &Path, id: &str) -> Result<PathBuf, String> {
    validate_snapshot_id(id)?;
    Ok(snapshot_dir.join(format!("{id}.json")))
}

/// Snapshot ids are file names, so they may only hold safe characters.
pub fn validate_snapshot_id(id: &str) -> Result<(), String> {
    if !id.is_empty()
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
    {
        Ok(())
    } else {
        Err(format!("invalid snapshot id: {id}"))
    }
}

/// The SQL dialect a connection's engine family generates.
pub fn dialect_for(engine: Option<Engine>) -> Dialect {
    match engine.map(|engine| engine.family()) {
        Some(Engine::MySql) => Dialect::MySql,
        Some(Engine::Sqlite) => Dialect::Sqlite,
        Some(Engine::Mssql) => Dialect::Mssql,
        _ => Dialect::Postgres,
    }
}

/// The SQL dialect a snapshot's recorded engine name generates.
pub fn dialect_for_str(engine: &str) -> Dialect {
    match engine {
        "mysql" => Dialect::MySql,
        "sqlite" => Dialect::Sqlite,
        "mssql" | "azure" => Dialect::Mssql,
        _ => Dialect::Postgres,
    }
}

/// One-line column description used on both sides of the table diff.
pub fn column_text(column: &Column) -> String {
    format!(
        "{}  {}{}",
        column.name,
        column.data_type,
        if column.nullable { "" } else { "  NOT NULL" }
    )
}

/// The columns a table row reveals when it is expanded. Unchanged tables show
/// nothing; modified tables show only the columns that changed.
pub fn visible_columns(table: &TableDiff) -> Vec<&cellar_schema_diff::ColumnDiff> {
    table
        .columns
        .iter()
        .filter(|column| table.status != ChangeStatus::Modified || column.status.is_change())
        .collect()
}

/// The badge text for a change status.
pub fn status_label(status: ChangeStatus) -> &'static str {
    match status {
        ChangeStatus::Added => "ADD",
        ChangeStatus::Removed => "DROP",
        ChangeStatus::Modified => "CHG",
        ChangeStatus::Unchanged => "—",
    }
}

/// The tint for a change status.
pub fn status_color(status: ChangeStatus) -> DynamicColor {
    match status {
        ChangeStatus::Added => INSERT,
        ChangeStatus::Removed => PROD,
        ChangeStatus::Modified => WARN,
        ChangeStatus::Unchanged => FG_MUTED,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        column_text, dialect_for, dialect_for_str, resolve_snapshot, snapshot_path, status_color,
        status_label, validate_snapshot_id, visible_columns,
    };
    use crate::theme_tokens::{FG_MUTED, INSERT, PROD, WARN};
    use cellar_core::{
        driver::Engine,
        schema::{Column, Database, Schema},
    };
    use cellar_schema_diff::{
        ChangeStatus, ColumnDiff, Dialect, SchemaSnapshot, SchemaSnapshotMeta, TableDiff,
    };

    fn column(name: &str, data_type: &str, nullable: bool) -> Column {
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

    fn column_diff(name: &str, status: ChangeStatus) -> ColumnDiff {
        ColumnDiff {
            name: name.into(),
            status,
            source: None,
            target: None,
            changes: Vec::new(),
        }
    }

    fn table_diff(status: ChangeStatus) -> TableDiff {
        TableDiff {
            name: "users".into(),
            status,
            columns: vec![
                column_diff("id", ChangeStatus::Unchanged),
                column_diff("email", ChangeStatus::Added),
            ],
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            primary_key: cellar_schema_diff::PrimaryKeyDiff {
                status: ChangeStatus::Unchanged,
                source: Vec::new(),
                target: Vec::new(),
            },
            source: None,
            target: None,
        }
    }

    #[test]
    fn snapshot_paths_cannot_escape_the_cellar_directory() {
        assert!(validate_snapshot_id("prod-123").is_ok());
        assert!(validate_snapshot_id("../prod").is_err());
        assert!(validate_snapshot_id("").is_err());
        assert!(validate_snapshot_id("a/b").is_err());
        assert_eq!(dialect_for_str("mysql"), Dialect::MySql);
    }

    #[test]
    fn dialects_follow_the_engine_family() {
        assert_eq!(dialect_for(Some(Engine::Postgres)), Dialect::Postgres);
        assert_eq!(dialect_for(Some(Engine::Neon)), Dialect::Postgres);
        assert_eq!(dialect_for(Some(Engine::MySql)), Dialect::MySql);
        assert_eq!(dialect_for(Some(Engine::Sqlite)), Dialect::Sqlite);
        assert_eq!(dialect_for(Some(Engine::Azure)), Dialect::Mssql);
        assert_eq!(dialect_for(None), Dialect::Postgres);
        assert_eq!(dialect_for_str("sqlite"), Dialect::Sqlite);
        assert_eq!(dialect_for_str("azure"), Dialect::Mssql);
        assert_eq!(dialect_for_str("unknown"), Dialect::Postgres);
    }

    #[test]
    fn column_text_marks_not_null() {
        assert_eq!(
            column_text(&column("id", "int8", false)),
            "id  int8  NOT NULL"
        );
        assert_eq!(column_text(&column("bio", "text", true)), "bio  text");
    }

    #[test]
    fn expanded_rows_show_only_the_changed_columns_of_modified_tables() {
        let modified = table_diff(ChangeStatus::Modified);
        let names = visible_columns(&modified)
            .into_iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["email"]);
        let added = table_diff(ChangeStatus::Added);
        assert_eq!(visible_columns(&added).len(), 2);
    }

    #[test]
    fn statuses_map_to_badges_and_tints() {
        assert_eq!(status_label(ChangeStatus::Added), "ADD");
        assert_eq!(status_label(ChangeStatus::Removed), "DROP");
        assert_eq!(status_label(ChangeStatus::Modified), "CHG");
        assert_eq!(status_label(ChangeStatus::Unchanged), "—");
        assert_eq!(status_color(ChangeStatus::Added), INSERT);
        assert_eq!(status_color(ChangeStatus::Removed), PROD);
        assert_eq!(status_color(ChangeStatus::Modified), WARN);
        assert_eq!(status_color(ChangeStatus::Unchanged), FG_MUTED);
    }

    #[test]
    fn snapshots_resolve_as_a_comparison_side() {
        let directory = tempfile::tempdir().expect("temp dir");
        let snapshot = SchemaSnapshot {
            meta: SchemaSnapshotMeta {
                id: "prod-1".into(),
                label: "Prod".into(),
                engine: "mysql".into(),
                connection_id: "c".into(),
                connection_name: "Prod".into(),
                database: "app".into(),
                schemas: vec!["public".into()],
                table_count: 0,
                created_at_ms: 0,
            },
            database: Database {
                name: "app".into(),
                is_default: true,
                schemas: vec![Schema {
                    name: "public".into(),
                    tables: Vec::new(),
                    views: Vec::new(),
                }],
            },
        };
        let path = snapshot_path(directory.path(), "prod-1").expect("path");
        std::fs::write(&path, serde_json::to_vec(&snapshot).expect("json")).expect("write");

        let resolved = resolve_snapshot(directory.path(), "prod-1", "public", None)
            .expect("resolved snapshot");
        assert_eq!(resolved.label, "Prod / public");
        assert_eq!(resolved.dialect, Dialect::MySql);
        assert_eq!(resolved.schema.name, "public");

        let labelled = resolve_snapshot(directory.path(), "prod-1", "public", Some("Pinned"))
            .expect("resolved snapshot");
        assert_eq!(labelled.label, "Pinned");

        assert!(resolve_snapshot(directory.path(), "prod-1", "missing", None).is_err());
        assert!(resolve_snapshot(directory.path(), "absent", "public", None).is_err());
        assert!(resolve_snapshot(directory.path(), "../escape", "public", None).is_err());

        std::fs::write(directory.path().join("broken.json"), b"not json").expect("write");
        assert!(resolve_snapshot(directory.path(), "broken", "public", None).is_err());
    }
}
