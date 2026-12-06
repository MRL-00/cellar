//! Query editor targets and database selection.

use cellar_core::schema::Database;

use crate::model::{QueryTarget, SchemaCompareSource, TabKind, WorkspaceTab};

/// An editor event a front end maps onto, so the crate can decide which ones
/// invalidate a tab's cached query parameters and error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryEditorEvent {
    Change,
    Focus,
    Blur,
}

/// Only content changes invalidate the query UI; moving focus must not.
pub fn invalidates_query_state(event: QueryEditorEvent) -> bool {
    match event {
        QueryEditorEvent::Change => true,
        QueryEditorEvent::Focus | QueryEditorEvent::Blur => false,
    }
}

/// The database a new query editor should attach to: the loaded default, else
/// the first loaded database, else whatever the connection was configured
/// with.
pub fn preferred_database(databases: &[Database], fallback: &str) -> String {
    databases
        .iter()
        .find(|database| database.is_default)
        .or_else(|| databases.first())
        .map(|database| database.name.clone())
        .unwrap_or_else(|| fallback.to_owned())
}

/// The connection and database a query opened from `tab` inherits. Schema
/// compare tabs use their first live side; snapshot-only comparisons yield
/// `None`.
pub fn query_target_for_tab(tab: &WorkspaceTab) -> Option<QueryTarget> {
    match &tab.kind {
        TabKind::Table { target, .. } => Some(QueryTarget {
            connection_id: target.connection_id.clone(),
            database: target.database.clone(),
        }),
        TabKind::Query { target, .. } => Some(target.clone()),
        TabKind::ErDiagram { target, .. } => Some(QueryTarget {
            connection_id: target.connection_id.clone(),
            database: target.database.clone(),
        }),
        TabKind::SchemaCompare { config, .. } => [&config.source, &config.target]
            .into_iter()
            .find_map(|source| match source {
                SchemaCompareSource::Live {
                    connection_id,
                    database,
                    ..
                } => Some(QueryTarget {
                    connection_id: connection_id.clone(),
                    database: database.clone(),
                }),
                SchemaCompareSource::Snapshot { .. } => None,
            }),
    }
}

#[cfg(test)]
mod tests {
    use cellar_core::schema::Database;

    use super::{
        invalidates_query_state, preferred_database, query_target_for_tab, QueryEditorEvent,
    };
    use crate::model::{
        QueryState, QueryTarget, SchemaCompareConfig, SchemaCompareSource, SchemaCompareState,
        TabKind, WorkspaceTab,
    };

    fn query_tab(kind: TabKind) -> WorkspaceTab {
        WorkspaceTab {
            id: 1,
            title: "tab".into(),
            pinned: false,
            kind,
        }
    }

    #[test]
    fn only_content_changes_invalidate_query_ui() {
        assert!(invalidates_query_state(QueryEditorEvent::Change));
        assert!(!invalidates_query_state(QueryEditorEvent::Blur));
        assert!(!invalidates_query_state(QueryEditorEvent::Focus));
    }

    #[test]
    fn new_queries_inherit_the_active_tab_target() {
        let target = QueryTarget {
            connection_id: "primary".into(),
            database: "analytics".into(),
        };
        let tab = query_tab(TabKind::Query {
            target: target.clone(),
            state: QueryState::Editing,
        });
        assert_eq!(query_target_for_tab(&tab), Some(target));
    }

    #[test]
    fn compare_tabs_borrow_the_first_live_side() {
        let live = SchemaCompareSource::Live {
            connection_id: "primary".into(),
            database: "analytics".into(),
            schema: "public".into(),
            label: None,
        };
        let snapshot = SchemaCompareSource::Snapshot {
            id: "snap".into(),
            schema: "public".into(),
            label: None,
        };
        let tab = query_tab(TabKind::SchemaCompare {
            config: SchemaCompareConfig {
                source: snapshot.clone(),
                target: live,
            },
            state: SchemaCompareState::Ready,
        });
        assert_eq!(
            query_target_for_tab(&tab).map(|target| target.connection_id),
            Some("primary".into())
        );
        let snapshot_only = query_tab(TabKind::SchemaCompare {
            config: SchemaCompareConfig {
                source: snapshot.clone(),
                target: snapshot,
            },
            state: SchemaCompareState::Ready,
        });
        assert_eq!(query_target_for_tab(&snapshot_only), None);
    }

    #[test]
    fn connection_queries_prefer_the_loaded_default_database() {
        let databases = [
            Database {
                name: "first".into(),
                is_default: false,
                schemas: vec![],
            },
            Database {
                name: "default".into(),
                is_default: true,
                schemas: vec![],
            },
        ];
        assert_eq!(preferred_database(&databases, "configured"), "default");
        assert_eq!(preferred_database(&databases[..1], "configured"), "first");
        assert_eq!(preferred_database(&[], "configured"), "configured");
    }
}
