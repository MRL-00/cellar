//! The six bottom-panel tabs.

use super::*;

use crate::state::BottomPanelTabChoice;
use crate::state::workspace_ui::{FindUsagesState, HistoryRow, PanelNotice};
use cellar_app_core::domain::bottom_panel_helpers::MessageFilter;
use cellar_core::query::NoticeSeverity;
use cellar_core::query::{PlanDetail, PlanMode, PlanNode, QueryPlan, QueryResultSummary};
use cellar_core::schema::{UsageKind, UsageReference};

fn panel_app(tab: BottomPanelTabChoice) -> (CellarApp, u64) {
    let (mut app, tab_id) = app_with_query("select 1");
    app.panels.bottom_panel_open = true;
    app.bottom_panel_tab = tab;
    let editor = app.query_editor_mut(tab_id);
    editor.result.summary = Some(QueryResultSummary {
        notices: Vec::new(),
        notice_capture: cellar_core::query::NoticeCapture::supported(),
        rows_affected: None,
        duration_ms: 1_234,
        truncated: false,
        total_rows: None,
        row_count: 1_000,
    });
    (app, tab_id)
}

#[test]
fn the_bottom_header_shows_gpuis_six_tabs_with_badges() {
    let (mut app, _) = panel_app(BottomPanelTabChoice::Results);
    app.bottom.push_message("Connected");
    app.bottom.history.push(HistoryRow {
        id: 1,
        connection: "Local".into(),
        database: Some("app".into()),
        sql: "select 1".into(),
        duration_ms: 4,
        success: true,
        row_count: Some(1),
        error: None,
        created_at: 0,
    });
    let runtime = render(app);
    for tab in [
        BottomPanelTabChoice::Results,
        BottomPanelTabChoice::Messages,
        BottomPanelTabChoice::Plan,
        BottomPanelTabChoice::History,
        BottomPanelTabChoice::Notices,
        BottomPanelTabChoice::FindUsages,
    ] {
        assert!(
            runtime.find(&format!("bottom-tab-{}", tab.id())).is_some(),
            "missing tab {}",
            tab.label()
        );
    }
    // `Plan` keeps GPUI's short label, and `Structure` only appears when the
    // schema tree has revealed it.
    assert!(has_text(&runtime, "Plan"));
    assert!(!has_text(&runtime, "Execution Plan"));
    assert!(runtime.find("bottom-tab-structure").is_none());
    assert!(runtime.find("bottom-close").is_some());
    // The Results badge is the query's row count.
    assert!(has_text(&runtime, "1000"));
}

#[test]
fn the_results_tab_explains_that_table_rows_are_already_shown() {
    let mut app = connected_app();
    app.model.open_table(cellar_app_core::model::TableTarget {
        connection_id: "conn".into(),
        database: "app".into(),
        schema: "public".into(),
        table: "users".into(),
    });
    app.panels.bottom_panel_open = true;
    app.bottom_panel_tab = BottomPanelTabChoice::Results;
    let runtime = render(app);
    assert!(has_text(&runtime, "Table rows are already shown"));
    assert!(has_text(
        &runtime,
        "app.public.users is a table-browsing tab. The Results grid is reserved \
         for SQL query output — open a query tab and run a statement to use it."
    ));
}

#[test]
fn the_results_tab_reports_a_query_without_rows_yet() {
    let (app, _) = app_with_query("select 1");
    let mut app = app;
    app.panels.bottom_panel_open = true;
    app.bottom_panel_tab = BottomPanelTabChoice::Results;
    let runtime = render(app);
    assert!(has_text(&runtime, "Run a query to see results"));
}

#[test]
fn the_header_is_the_gpui_28pt_strip() {
    let (app, _) = panel_app(BottomPanelTabChoice::Results);
    let runtime = render(app);
    let header = rect(&runtime, "bottom-panel-header");
    assert!(
        (26.0..32.0).contains(&header[3]),
        "header is a 28pt strip, got {}",
        header[3]
    );
    assert!(runtime.find("bottom-breadcrumb").is_some());
    assert!(has_text(&runtime, "query tab"));
    // Icon-only actions: no "Clear" or "Collapse" text labels.
    assert!(runtime.find("bottom-export").is_some());
    assert!(runtime.find("bottom-expand").is_some());
    assert!(runtime.find("bottom-close").is_some());
    assert!(!has_text(&runtime, "Collapse"));
    assert!(!has_text(&runtime, "Clear"));
}

#[test]
fn messages_tab_reports_the_last_run() {
    let (app, _) = panel_app(BottomPanelTabChoice::Messages);
    let runtime = render(app);
    assert!(runtime.find("messages-list").is_some());
    assert!(has_text(&runtime, "Returned 1,000 rows in 1.23 s."));
}

#[test]
fn notices_tab_filters_by_severity() {
    let (mut app, _) = panel_app(BottomPanelTabChoice::Notices);
    app.bottom.notices = vec![
        PanelNotice {
            severity: NoticeSeverity::Warning,
            message: "relation exists, skipped".into(),
            timestamp: "2026-01-01T00:00:00Z".into(),
            retained: true,
        },
        PanelNotice {
            severity: NoticeSeverity::Error,
            message: "permission denied".into(),
            timestamp: "2026-01-01T00:00:01Z".into(),
            retained: false,
        },
    ];
    app.bottom.severity_filter = MessageFilter::Warning;
    let runtime = render(app);
    assert!(runtime.find("notice-filters").is_some());
    assert!(runtime.find("notices-warning").is_some());
    assert!(has_text(&runtime, "relation exists, skipped"));
    assert!(!has_text(&runtime, "permission denied"));
}

#[test]
fn history_tab_searches_and_opens_sql() {
    let (mut app, _) = panel_app(BottomPanelTabChoice::History);
    app.bottom.history = vec![
        HistoryRow {
            id: 1,
            connection: "Local".into(),
            database: Some("app".into()),
            sql: "select * from users".into(),
            duration_ms: 12,
            success: true,
            row_count: Some(3),
            error: None,
            created_at: 0,
        },
        HistoryRow {
            id: 2,
            connection: "Local".into(),
            database: Some("app".into()),
            sql: "select * from orders".into(),
            duration_ms: 40,
            success: false,
            row_count: None,
            error: Some("boom".into()),
            created_at: 0,
        },
    ];
    app.bottom.history_filter = rune::TextEdit::new("orders");
    let runtime = render(app);
    assert!(runtime.find("history-filter-input").is_some());
    assert!(has_text(&runtime, "select * from orders"));
    assert!(!has_text(&runtime, "select * from users"));
}

#[test]
fn plan_tab_renders_the_tree_metrics_and_collapses() {
    crate::workspaces::view_state::reset();
    crate::workspaces::view_state::reset();
    let (mut app, _) = panel_app(BottomPanelTabChoice::Plan);
    app.bottom.plan_mode = PlanMode::Estimate;
    app.bottom.active_plan = Some(QueryPlan {
        mode: PlanMode::Estimate,
        engine: "postgres".into(),
        database: Some("app".into()),
        sql: "select 1".into(),
        root: PlanNode {
            node_type: "Seq Scan".into(),
            relation_name: Some("users".into()),
            schema_name: Some("public".into()),
            alias: None,
            index_name: None,
            join_type: None,
            startup_cost: Some(0.0),
            total_cost: Some(12.5),
            plan_rows: Some(100),
            plan_width: Some(8),
            actual_startup_time_ms: None,
            actual_total_time_ms: None,
            actual_rows: None,
            actual_loops: None,
            details: vec![PlanDetail {
                label: "Filter".into(),
                value: "(id > 1)".into(),
            }],
            children: vec![PlanNode {
                node_type: "Index Scan".into(),
                relation_name: Some("orgs".into()),
                schema_name: Some("public".into()),
                alias: None,
                index_name: Some("orgs_pkey".into()),
                join_type: None,
                startup_cost: None,
                total_cost: Some(3.5),
                plan_rows: Some(2),
                plan_width: None,
                actual_startup_time_ms: Some(0.1),
                actual_total_time_ms: Some(0.4),
                actual_rows: Some(2.0),
                actual_loops: Some(1),
                details: Vec::new(),
                children: Vec::new(),
            }],
        },
        planning_time_ms: Some(0.2),
        execution_time_ms: None,
        duration_ms: 3,
        raw_json: serde_json::Value::Null,
    });
    let mut runtime = render(app);
    assert!(runtime.find("plan-toolbar").is_some());
    assert!(has_text(&runtime, "Seq Scan"));
    assert!(has_text(&runtime, "Index Scan"));
    assert!(has_text(&runtime, "public.users"));
    assert!(has_text(&runtime, "cost 12.50"));
    assert!(has_text(&runtime, "Filter: (id > 1)"));
    runtime.click("plan-node-plan:1:root");
    assert!(crate::workspaces::view_state::collapsed("plan:1:root"));
    let mut app = runtime.state;
    app.panels.bottom_panel_open = true;
    app.bottom_panel_tab = BottomPanelTabChoice::Plan;
    let runtime = render(app);
    assert!(runtime.find("plan-block-plan:1:root").is_some());
    assert!(!has_text(&runtime, "Index Scan"));
}

#[test]
fn structure_tab_lists_columns_indexes_and_ddl() {
    let mut app = connected_app();
    let (tab_id, _) = app.model.open_table(cellar_app_core::model::TableTarget {
        connection_id: "conn".into(),
        database: "app".into(),
        schema: "public".into(),
        table: "users".into(),
    });
    app.panels.bottom_panel_open = true;
    app.bottom_panel_tab = BottomPanelTabChoice::Structure;
    let runtime = render(app);
    assert!(runtime.find("structure-panel").is_some());
    assert!(runtime.find("structure-column-id").is_some());
    assert!(has_text(&runtime, "users_email_idx"));
    assert!(has_text(&runtime, "users_org_fk"));
    assert!(has_text(&runtime, "CREATE TABLE"));
    assert!(has_text(&runtime, "PK"));
    assert!(has_text(&runtime, "FK"));
    let _ = tab_id;
}

#[test]
fn find_usages_tab_lists_referencing_objects() {
    let (mut app, _) = panel_app(BottomPanelTabChoice::FindUsages);
    app.bottom.find_usages = Some(FindUsagesState {
        object_name: "users".into(),
        column_name: Some("id".into()),
        loading: false,
        error: None,
        results: vec![UsageReference {
            kind: UsageKind::View,
            schema: "public".into(),
            name: "active_users".into(),
            on_table: None,
            line: 3,
            snippet: "from users".into(),
            matched_column: Some("id".into()),
            definition: "create view active_users as select id from users".into(),
        }],
        selected: 0,
    });
    let runtime = render(app);
    assert!(runtime.find("usages-list").is_some());
    assert!(has_text(&runtime, "References to users.id"));
    assert!(has_text(&runtime, "active_users"));
    assert!(has_text(&runtime, "view"));
}
