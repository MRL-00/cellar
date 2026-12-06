//! Named demo states for headless snapshots.
//!
//! `AppSpec::scenes` is Rune's own hook: `--scene <name>` builds the app, then
//! calls one of these with `&mut CellarApp` before the first frame. Every scene
//! replaces the booted app with a deterministic, disk-free one so a snapshot
//! never depends on the machine it ran on:
//!
//! ```sh
//! cargo run -p cellar-desktop-rune -- \
//!   --scene table-grid --size 1440x900 \
//!   --snap /tmp/cellar-snap-table-grid.png \
//!   --tree /tmp/cellar-snap-table-grid.json
//! ```
//!
//! The tree JSON carries `"warnings"`, which is empty when no two elements
//! commit with the same key — the check these scenes exist to make possible.

use cellar_app_core::domain::settings_search::SettingsCategory;
use cellar_app_core::domain::sidebar_layout::{self, SidebarItem};
use cellar_app_core::grid::editing::EditableGrid;
use cellar_app_core::model::{QueryTarget, SchemaNode, TableTarget};
use cellar_app_core::preferences::Theme;
use cellar_core::driver::Engine;
use cellar_core::query::{
    NoticeCapture, PlanDetail, PlanMode, PlanNode, QueryPlan, QueryResultSummary,
};
use cellar_core::value::{CellValue, Row};

use crate::state::modals::SettingsState;
use crate::state::workspace_ui::{QueryEditorState, TableGridState};
use crate::state::{BottomPanelTabChoice, CellarApp};
use cellar_app_core::domain::ai_message::{AiMessage, AiRole};

mod demo;
use demo::*;

/// One named scene: the name `--scene` takes and the state it builds.
pub type Scene = (&'static str, fn(&mut CellarApp));

/// The scenes `--scene` accepts, in the order `--list-scenes` prints them.
pub const SCENES: &[Scene] = &[
    ("empty-dark", empty_dark),
    ("empty-light", empty_light),
    ("table-grid", table_grid),
    ("query-ai", query_ai),
    ("connection-editor", connection_editor),
    ("settings", settings),
];

// ---------------------------------------------------------------------------------------------
// Scenes
// ---------------------------------------------------------------------------------------------

/// A fresh install, dark theme: the welcome card and an empty sidebar.
fn empty_dark(app: &mut CellarApp) {
    *app = base();
    app.preferences.theme = Theme::Dark;
    app.refresh_theme();
}

/// The same fresh install in the light theme.
fn empty_light(app: &mut CellarApp) {
    empty_dark(app);
    app.preferences.theme = Theme::Light;
    app.refresh_theme();
}

/// The main browsing surface: populated sidebar, table tab, editable grid with
/// one pending insert, one pending update, and one pending delete.
fn table_grid(app: &mut CellarApp) {
    *app = base();
    seed_sidebar(app);
    seed_table_tab(app);
}

/// A query tab with results, the Execution Plan panel open beneath it, and the
/// AI drawer open beside it with a Markdown reply carrying a SQL card.
fn query_ai(app: &mut CellarApp) {
    *app = base();
    seed_sidebar(app);
    seed_query_tab(app);
}

/// The connection editor over a populated workspace.
fn connection_editor(app: &mut CellarApp) {
    table_grid(app);
    app.open_connection_editor(None);
}

/// Settings, opened on Appearance so the accent swatches and the hex field show.
fn settings(app: &mut CellarApp) {
    *app = base();
    seed_sidebar(app);
    seed_table_tab(app);
    let mut state = SettingsState::new();
    state.sync_accent(&app.preferences.accent);
    app.modals.settings = Some(state);
    app.open_settings(SettingsCategory::Appearance);
}

// ---------------------------------------------------------------------------------------------
// Base state
// ---------------------------------------------------------------------------------------------

/// An app with three connections, one connected with schemas loaded, and no
/// tabs: every scene starts from this and adds what it needs.
fn base() -> CellarApp {
    let connections = demo_connections();
    let mut app = CellarApp::in_memory(connections.clone());
    app.preferences.theme = Theme::Dark;
    app.refresh_theme();
    app.panels.sidebar_open = true;
    app.panels.sidebar_width = 268.0;
    app.panels.ai_panel_width = 392.0;
    app.panels.bottom_panel_height = 226.0;
    app.window_size.set(crate::DEFAULT_SIZE);

    for config in &connections {
        if config.id == PROD {
            app.model.finish_connect(&config.id, Ok(demo_databases()));
        }
    }
    app.model.select_connection(PROD);
    app
}

const PROD: &str = "prod-main";
const STAGING: &str = "staging-pg";
const LOCAL: &str = "local-sqlite";

// ---------------------------------------------------------------------------------------------
// Sidebar
// ---------------------------------------------------------------------------------------------

/// Two folders, three connections, and the PROD tree opened down to `public`.
fn seed_sidebar(app: &mut CellarApp) {
    app.sidebar_layout = sidebar_layout::SidebarLayout {
        items: vec![
            SidebarItem::Folder {
                id: "folder-production".into(),
                name: "Production".into(),
                collapsed: false,
                children: vec![PROD.into()],
                color: Some("#c44a4a".into()),
            },
            SidebarItem::Folder {
                id: "folder-development".into(),
                name: "Development".into(),
                collapsed: false,
                children: vec![STAGING.into(), LOCAL.into()],
                color: Some("#4dd4d4".into()),
            },
        ],
        shell: None,
    };
    if !app.model.connection_expanded(PROD) {
        app.model.toggle_connection_expanded(PROD);
    }
    // `finish_connect` already expands the default database and its schemas, so
    // expanding here must be idempotent: a blind toggle would collapse them.
    expand(
        app,
        SchemaNode::Database {
            connection_id: PROD.into(),
            database: "appdb".into(),
        },
    );
    expand(
        app,
        SchemaNode::Schema {
            connection_id: PROD.into(),
            database: "appdb".into(),
            schema: "public".into(),
        },
    );
}

/// Expand a sidebar node unless it already is; a toggle would collapse it.
fn expand(app: &mut CellarApp, node: SchemaNode) {
    if !app.model.node_expanded(&node) {
        app.model.toggle_node(node);
    }
}

// ---------------------------------------------------------------------------------------------
// Table workspace
// ---------------------------------------------------------------------------------------------

/// The `users` table, its first page, and three rows in different pending states.
fn seed_table_tab(app: &mut CellarApp) {
    let target = TableTarget {
        connection_id: PROD.into(),
        database: "appdb".into(),
        schema: "public".into(),
        table: "users".into(),
    };
    let (tab_id, _) = app.model.open_table(target.clone());
    let mut result = users_page();
    let generation = app.model.next_table_load(tab_id);
    app.model
        .finish_table_load(tab_id, generation, Ok((12, Some(128_402))));

    let mut grid = TableGridState::new(format!("grid-{tab_id}"));
    grid.columns = result.columns.clone();
    grid.rows = result.rows.clone();
    grid.summary = Some(QueryResultSummary {
        notices: Vec::new(),
        notice_capture: NoticeCapture::unsupported("snapshot scene"),
        rows_affected: None,
        duration_ms: 38,
        truncated: false,
        total_rows: Some(128_402),
        row_count: 12,
    });
    let mut editable =
        EditableGrid::new_with_source_engine(target, users_table(), &result, Engine::Postgres);
    // One pending update, one pending insert, one pending delete.
    let _ = editable.set_value(
        1,
        column_index(&result, "plan"),
        Some("scale".into()),
        &result,
    );
    let _ = editable.set_value(
        4,
        column_index(&result, "notes"),
        Some("paused by support".into()),
        &result,
    );
    // A pending insert needs a row to paint, exactly as `grid::editing::add_row`
    // appends one. The blank row goes on the page *after* the editable model was
    // built from the loaded rows, so its key is an insert key, not a real one.
    let inserted_row = result.rows.len();
    editable.insert_row(inserted_row);
    result
        .rows
        .push(vec![CellValue::Null; result.columns.len()]);
    grid.rows = result.rows.clone();
    let _ = editable.set_value(
        inserted_row,
        column_index(&result, "email"),
        Some("new.person@cellar.dev".into()),
        &result,
    );
    editable.toggle_delete(10);
    grid.grid = Some(editable);
    // The snapshot must show the same widths a real load produces.
    grid.fit_content_widths();
    app.table_grids.insert(tab_id.to_string(), grid);
}

// ---------------------------------------------------------------------------------------------
// Query + AI
// ---------------------------------------------------------------------------------------------

const QUERY_SQL: &str = "-- Revenue by plan for the last 30 days\n\
SELECT p.plan,\n       count(*)                       AS accounts,\n       sum(o.total_cents) / 100.0     AS revenue,\n       avg(o.total_cents) / 100.0     AS avg_order\nFROM public.organizations AS p\nJOIN public.orders AS o ON o.org_id = p.id\nWHERE o.placed_at >= now() - interval '30 days'\n  AND p.status = 'active'\nGROUP BY p.plan\nORDER BY revenue DESC\nLIMIT 50;";

fn seed_query_tab(app: &mut CellarApp) {
    let target = QueryTarget {
        connection_id: PROD.into(),
        database: "appdb".into(),
    };
    let tab_id = app.model.new_query(target);
    let mut editor = QueryEditorState::new(QUERY_SQL);
    editor.wrap = true;
    editor.line_numbers = true;
    editor.result.columns = vec![
        meta("plan", "text", false),
        meta("accounts", "int8", false),
        meta("revenue", "numeric", true),
        meta("avg_order", "numeric", true),
    ];
    editor.result.rows = vec![
        row4("team", 412, "184,902.40", "448.31"),
        row4("scale", 188, "96,417.00", "512.86"),
        row4("solo", 1041, "41,208.15", "39.58"),
        row4("trial", 268, "4,980.00", "18.58"),
    ];
    editor.result.summary = Some(QueryResultSummary {
        notices: Vec::new(),
        notice_capture: NoticeCapture::unsupported("snapshot scene"),
        rows_affected: None,
        duration_ms: 128,
        truncated: false,
        total_rows: Some(4),
        row_count: 4,
    });
    editor.result.fit_content_widths();
    app.query_editors.insert(tab_id.to_string(), editor);
    app.model.finish_query(tab_id, Ok((4, 128)));

    app.reveal_bottom_panel(true, BottomPanelTabChoice::Plan);
    app.bottom.active_plan = Some(sample_plan());
    app.bottom.plan_mode = PlanMode::Analyze;

    app.panels.ai_panel_open = true;
    app.ai.config.model_id = Some("gemini-2.5-pro".into());
    app.ai.context_chips = vec![
        "schema: public.orders".into(),
        "schema: public.organizations".into(),
        "table: public.orders (41,889 rows)".into(),
    ];
    app.ai.context_preview = "public.orders(id uuid pk, org_id uuid fk, total_cents int4, \
                              placed_at timestamptz)\npublic.organizations(id uuid pk, plan text, \
                              status text)"
        .into();
    app.ai.messages = vec![
        AiMessage {
            role: AiRole::User,
            content: "Why is this query slow on prod?".into(),
            api_content: None,
            error: false,
            total_tokens: None,
            model: None,
        },
        ai_reply(),
    ];
}

fn row4(plan: &str, accounts: i64, revenue: &str, average: &str) -> Row {
    vec![
        CellValue::Text(plan.into()),
        CellValue::Int(accounts),
        CellValue::Text(revenue.into()),
        CellValue::Text(average.into()),
    ]
}

fn ai_reply() -> AiMessage {
    let content = "The plan below scans `orders` before it filters, so the 30-day window is \
applied to every row.\n\n\
**What to change**\n\n\
1. Add a covering index on `(org_id, placed_at)`.\n\
2. Push the date predicate into the join so the planner can stop early.\n\n\
```sql\n\
CREATE INDEX CONCURRENTLY orders_org_placed_idx\n\
    ON public.orders (org_id, placed_at DESC);\n\
```\n\n\
After that the estimate drops from ~1.2M rows to ~6.8k, and the aggregate becomes a\n\
single pass over an index-only scan.\n\n\
- Keep `CONCURRENTLY` so writes are not blocked.\n\
- Re-run `EXPLAIN (ANALYZE)` on staging before prod.";
    AiMessage {
        role: AiRole::Model,
        content: content.into(),
        api_content: None,
        error: false,
        total_tokens: Some(412),
        model: Some("gemini-2.5-pro".into()),
    }
}

fn sample_plan() -> QueryPlan {
    let scan = PlanNode {
        node_type: "Index Scan".into(),
        relation_name: Some("orders".into()),
        schema_name: Some("public".into()),
        alias: Some("o".into()),
        index_name: Some("orders_placed_at_idx".into()),
        join_type: None,
        startup_cost: Some(0.42),
        total_cost: Some(18_402.6),
        plan_rows: Some(128_402),
        plan_width: Some(64),
        actual_startup_time_ms: Some(0.61),
        actual_total_time_ms: Some(94.2),
        actual_rows: Some(6_812.0),
        actual_loops: Some(1),
        details: vec![PlanDetail {
            label: "Index Cond".into(),
            value: "(placed_at >= (now() - '30 days'::interval))".into(),
        }],
        children: Vec::new(),
    };
    let join = PlanNode {
        node_type: "Hash Join".into(),
        relation_name: None,
        schema_name: None,
        alias: None,
        index_name: None,
        join_type: Some("Inner".into()),
        startup_cost: Some(18_406.9),
        total_cost: Some(21_904.1),
        plan_rows: Some(6_812),
        plan_width: Some(96),
        actual_startup_time_ms: Some(95.4),
        actual_total_time_ms: Some(118.7),
        actual_rows: Some(6_812.0),
        actual_loops: Some(1),
        details: vec![PlanDetail {
            label: "Hash Cond".into(),
            value: "(o.org_id = p.id)".into(),
        }],
        children: vec![scan],
    };
    let group = PlanNode {
        node_type: "HashAggregate".into(),
        relation_name: None,
        schema_name: None,
        alias: None,
        index_name: None,
        join_type: None,
        startup_cost: Some(21_905.4),
        total_cost: Some(21_928.9),
        plan_rows: Some(4),
        plan_width: Some(48),
        actual_startup_time_ms: Some(119.2),
        actual_total_time_ms: Some(128.1),
        actual_rows: Some(4.0),
        actual_loops: Some(1),
        details: vec![PlanDetail {
            label: "Group Key".into(),
            value: "p.plan".into(),
        }],
        children: vec![join],
    };
    QueryPlan {
        mode: PlanMode::Analyze,
        engine: "postgres".into(),
        database: Some("appdb".into()),
        sql: QUERY_SQL.into(),
        root: group,
        planning_time_ms: Some(0.71),
        execution_time_ms: Some(128.1),
        duration_ms: 129,
        raw_json: serde_json::json!({ "Plan": { "Node Type": "HashAggregate" } }),
    }
}

#[cfg(test)]
mod tests {
    use super::SCENES;
    use crate::state::CellarApp;

    #[test]
    fn every_scene_builds_without_touching_the_disk() {
        for (name, build) in SCENES {
            let mut app = CellarApp::in_memory(Vec::new());
            build(&mut app);
            assert!(
                !app.model.tabs().is_empty()
                    || app.model.connections().is_empty()
                    || app.modals.settings.is_some()
                    || name.starts_with("empty"),
                "{name} should lay out a representative screen"
            );
        }
    }

    #[test]
    fn the_table_scene_has_pending_edits_and_always_a_grid() {
        let mut app = CellarApp::in_memory(Vec::new());
        super::table_grid(&mut app);
        let grid = app.table_grids.values().next().expect("a grid");
        assert_eq!(
            grid.rows.len(),
            13,
            "12 loaded rows plus the pending insert"
        );
        let editable = grid.grid.as_ref().expect("an editable grid");
        assert_eq!(editable.inserted_rows().len(), 1);
        assert_eq!(editable.deleted_rows().len(), 1);
        assert!(editable.pending_count() >= 4);
    }

    #[test]
    fn scene_names_are_unique_and_slug_safe() {
        let mut seen = std::collections::HashSet::new();
        for (name, _) in SCENES {
            assert!(seen.insert(*name), "duplicate scene {name}");
            assert!(
                name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{name} is not a slug"
            );
        }
    }
}
