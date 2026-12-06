//! The ER canvas and the schema comparison.

use super::*;

use crate::state::workspace_ui::{CompareCategory, ErEdgeLine, ErNodeBox, SchemaCompareUiState};
use cellar_app_core::model::TabKind;
use cellar_core::schema::Schema;
use cellar_schema_diff::{
    ChangeStatus, ColumnDiff, DiffSummary, PrimaryKeyDiff, SchemaComparison, SchemaDiff, TableDiff,
};

fn er_app() -> (CellarApp, u64, String) {
    let mut app = connected_app();
    let (tab_id, _) = app
        .model
        .open_er_diagram(cellar_app_core::model::ErDiagramTarget {
            connection_id: "conn".into(),
            database: "app".into(),
            schemas: None,
        });
    let view = app.er_view_mut(tab_id);
    view.graph = Some(cellar_core::er::ErGraph {
        database: "app".into(),
        schemas: vec!["public".into()],
        nodes: vec![
            cellar_core::er::ErNode {
                id: "public.users".into(),
                schema: "public".into(),
                name: "users".into(),
                columns: vec![
                    cellar_core::er::ErColumn {
                        name: "id".into(),
                        data_type: "int8".into(),
                        nullable: false,
                        is_primary_key: true,
                        is_foreign_key: false,
                    },
                    cellar_core::er::ErColumn {
                        name: "org_id".into(),
                        data_type: "int8".into(),
                        nullable: true,
                        is_primary_key: false,
                        is_foreign_key: true,
                    },
                ],
                primary_key: vec!["id".into()],
                row_count: Some(42),
            },
            cellar_core::er::ErNode {
                id: "public.orgs".into(),
                schema: "public".into(),
                name: "orgs".into(),
                columns: vec![cellar_core::er::ErColumn {
                    name: "id".into(),
                    data_type: "int8".into(),
                    nullable: false,
                    is_primary_key: true,
                    is_foreign_key: false,
                }],
                primary_key: vec!["id".into()],
                row_count: None,
            },
        ],
        edges: vec![cellar_core::er::ErEdge {
            id: "users_org_fk".into(),
            constraint_name: "users_org_fk".into(),
            source: "public.users".into(),
            target: "public.orgs".into(),
            source_columns: vec!["org_id".into()],
            target_columns: vec!["id".into()],
        }],
    });
    (app, tab_id, tab_key(tab_id))
}

#[test]
fn er_diagram_renders_cards_and_bezier_connectors() {
    let (app, _, _) = er_app();
    let runtime = render(app);
    assert!(runtime.find("er-workspace").is_some());
    assert!(runtime.find("er-canvas").is_some());
    assert!(runtime.find("er-node-public.users").is_some());
    assert!(runtime.find("er-node-public.orgs").is_some());
    assert!(runtime.find("er-connectors").is_some());
    assert!(has_text(&runtime, "public.users"));
    assert!(has_text(&runtime, "2 tables · 1 relationships"));
}

#[test]
fn er_zoom_and_schema_filter_change_the_view() {
    crate::workspaces::view_state::reset();
    let (app, tab_id, _) = er_app();
    let mut runtime = render(app);
    let before = runtime.state.er_views[&tab_key(tab_id)].view.zoom;
    runtime.click("er-zoom-in");
    let after = runtime.state.er_views[&tab_key(tab_id)].view.zoom;
    assert!(after > before, "{after} should exceed {before}");
    runtime.click("er-schema-filter");
    assert!(runtime.state.er_views[&tab_key(tab_id)].view.schema_menu);
    let mut runtime = render(runtime.state);
    assert!(runtime.find("er-schema-public").is_some());
    runtime.click("er-schema-public");
    assert!(
        runtime.state.er_views[&tab_key(tab_id)]
            .view
            .hidden_schemas
            .contains("public")
    );
}

#[test]
fn er_cards_can_be_dragged_and_auto_layout_resets_them() {
    let (app, tab_id, _) = er_app();
    let mut runtime = render(app);
    runtime
        .state
        .er_view_mut(tab_id)
        .view
        .overrides
        .insert("public.users".into(), (120.0, 80.0));
    let mut runtime = render(runtime.state);
    assert!(runtime.find("er-auto-layout").is_some());
    runtime.click("er-auto-layout");
    assert!(
        runtime.state.er_views[&tab_key(tab_id)]
            .view
            .overrides
            .is_empty()
    );
}

// ---------------------------------------------------------------------------------------------
// Schema compare
// ---------------------------------------------------------------------------------------------

fn compare_tab(app: &mut CellarApp) -> (u64, String) {
    let config = cellar_app_core::model::SchemaCompareConfig {
        source: cellar_app_core::model::SchemaCompareSource::Live {
            connection_id: "conn".into(),
            database: "app".into(),
            schema: "public".into(),
            label: Some("local / public".into()),
        },
        target: cellar_app_core::model::SchemaCompareSource::Snapshot {
            id: "prod-1".into(),
            schema: "public".into(),
            label: Some("prod / public".into()),
        },
    };
    let (tab_id, _) = app.model.open_schema_compare(config);
    (tab_id, tab_key(tab_id))
}

fn comparison() -> SchemaComparison {
    let empty = Schema {
        name: "public".into(),
        tables: Vec::new(),
        views: Vec::new(),
    };
    let target = Schema {
        name: "public".into(),
        tables: vec![Table {
            name: "users".into(),
            schema: "public".into(),
            row_count: None,
            columns: vec![column("id", "int8", true), column("email", "text", false)],
            primary_key: vec!["id".into()],
            foreign_keys: Vec::new(),
            indexes: Vec::new(),
        }],
        views: Vec::new(),
    };
    cellar_schema_diff::compare(
        &empty,
        &target,
        "local / public",
        "prod / public",
        "public",
        cellar_schema_diff::Dialect::Postgres,
    )
}

fn compare_app() -> (CellarApp, u64, String) {
    let mut app = connected_app();
    let (tab_id, key) = compare_tab(&mut app);
    app.compare_view_mut(tab_id);
    let comparison = comparison();
    let script =
        cellar_schema_diff::assemble_script(&comparison.statements, comparison.dialect, true);
    let view = &mut app.compare_views.get_mut(&key).expect("compare view");
    view.selected_statements = comparison
        .statements
        .iter()
        .map(|statement| statement.id.clone())
        .collect();
    view.migration_sql = rune::TextEdit::new(script);
    view.comparison = Some(comparison);
    view.category = CompareCategory::All;
    (app, tab_id, key)
}

#[test]
fn schema_compare_renders_the_tree_and_migration() {
    crate::workspaces::view_state::reset();
    let (app, _, _) = compare_app();
    let runtime = render(app);
    assert!(runtime.find("compare-workspace").is_some());
    assert!(runtime.find("compare-header").is_some());
    assert!(runtime.find("compare-tree").is_some());
    assert!(runtime.find("compare-table-users").is_some());
    assert!(runtime.find("compare-preview").is_some());
    assert!(runtime.find("compare-copy-sql").is_some());
    assert!(runtime.find("compare-open-query").is_some());
    assert!(has_text(&runtime, "local / public"));
    assert!(has_text(&runtime, "prod / public"));
    assert!(has_text(&runtime, "ADD"));
}

#[test]
fn compare_filters_narrow_the_tree() {
    crate::workspaces::view_state::reset();
    let (mut app, _, key) = compare_app();
    app.compare_views
        .get_mut(&key)
        .expect("view")
        .expanded
        .insert("users".into());
    let mut runtime = render(app);
    assert!(runtime.find("compare-column-users-email").is_some());
    assert!(runtime.find("compare-table-users").is_some());
    runtime.click("compare-filter-removed");
    assert!(crate::workspaces::view_state::flag(
        crate::workspaces::schema_compare::FILTER_REMOVED
    ));
    let runtime = render(runtime.state);
    assert!(runtime.find("compare-filters").is_some());
    assert!(
        runtime.find("compare-table-users").is_none(),
        "the added table is filtered out"
    );
    assert!(has_text(&runtime, "No differences match this filter."));
    crate::workspaces::view_state::reset();
}

#[test]
fn a_compare_tab_without_a_diff_shows_the_placeholder() {
    let mut app = connected_app();
    compare_tab(&mut app);
    let runtime = render(app);
    assert!(runtime.find("workspace-placeholder").is_some());
}

#[test]
fn er_state_types_stay_constructible() {
    // The ER UI state carries the fallback node/edge lists the bridge fills in;
    // keep them covered so a schema change cannot silently drop them.
    let node = ErNodeBox {
        id: "public.users".into(),
        schema: "public".into(),
        name: "users".into(),
        x: 0.0,
        y: 0.0,
        width: 220.0,
        height: 60.0,
        columns: vec!["id".into()],
        primary_key: vec!["id".into()],
    };
    let edge = ErEdgeLine {
        id: "fk".into(),
        from: (0.0, 0.0),
        to: (1.0, 1.0),
    };
    assert_eq!(node.primary_key.len(), 1);
    assert_eq!(edge.from, (0.0, 0.0));

    let _ = SchemaCompareUiState::new();
    let _ = DiffSummary::default();
    let _ = PrimaryKeyDiff {
        status: ChangeStatus::Unchanged,
        source: Vec::new(),
        target: Vec::new(),
    };
    let _ = SchemaDiff {
        source_label: "a".into(),
        target_label: "b".into(),
        source_schema: "public".into(),
        target_schema: "public".into(),
        tables: vec![TableDiff {
            name: "t".into(),
            status: ChangeStatus::Added,
            columns: vec![ColumnDiff {
                name: "id".into(),
                status: ChangeStatus::Added,
                source: None,
                target: Some(column("id", "int8", true)),
                changes: Vec::new(),
            }],
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            primary_key: PrimaryKeyDiff {
                status: ChangeStatus::Unchanged,
                source: Vec::new(),
                target: Vec::new(),
            },
            source: None,
            target: None,
        }],
        views: Vec::new(),
        summary: DiffSummary::default(),
    };
    let _ = TabKind::SchemaCompare {
        config: cellar_app_core::model::SchemaCompareConfig {
            source: cellar_app_core::model::SchemaCompareSource::Snapshot {
                id: "a".into(),
                schema: "public".into(),
                label: None,
            },
            target: cellar_app_core::model::SchemaCompareSource::Snapshot {
                id: "b".into(),
                schema: "public".into(),
                label: None,
            },
        },
        state: cellar_app_core::model::SchemaCompareState::Loading,
    };
}
