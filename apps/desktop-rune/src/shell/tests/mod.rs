//! Headless tests for the shell: title bar, sidebar, schema tree, tab strip,
//! splits, empty state, status bar, and the update toast.
//!
//! `rune::Runtime` lays out and paints the retained tree without opening a
//! window, so every assertion here runs in CI. Each area keeps its own file so
//! the helpers stay in one place.

mod sidebar;
mod tabs;

use cellar_app_core::domain::sidebar_drag::{
    DraggedSidebarItem, SidebarDragKind, SidebarDropTarget,
};
use cellar_app_core::domain::sidebar_layout::SidebarItem;
use cellar_app_core::grid::editing::EditableGrid;
use cellar_app_core::model::{QueryTarget, SplitOrientation, TableTarget};
use cellar_core::driver::{ConnectionConfig, DriverInfo, Engine, EnvTag, SslMode};
use cellar_core::query::QueryResult;
use cellar_core::schema::{Column, Database, Schema, Table};
use cellar_core::value::{CellValue, ColumnMeta};
use rune::{Cx, El, Env, Key, KeyEvent, Runtime};

use crate::state::CellarApp;
use crate::state::workspace_ui::TableGridState;
use crate::{DEFAULT_SIZE, STATUS_BAR_HEIGHT, TITLEBAR_HEIGHT, view};

fn runtime(app: CellarApp) -> Runtime<CellarApp> {
    let mut runtime = Runtime::new(app, view, DEFAULT_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime
}

fn rect(runtime: &Runtime<CellarApp>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element keyed {key:?}"))
        .rect
}

fn texts(runtime: &Runtime<CellarApp>) -> Vec<String> {
    runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.text)
        .collect()
}

fn has_text(runtime: &Runtime<CellarApp>, expected: &str) -> bool {
    texts(runtime).iter().any(|text| text == expected)
}

/// Rune keeps one in-app drag session per process, so pointer-drag tests take
/// this lock instead of running at the same time.
static DRAG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn drag_guard() -> std::sync::MutexGuard<'static, ()> {
    DRAG_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn config(id: &str, name: &str) -> ConnectionConfig {
    ConnectionConfig {
        id: id.into(),
        name: name.into(),
        engine: Engine::Postgres,
        host: "db.internal".into(),
        port: 5432,
        user: "cellar".into(),
        database: "app".into(),
        ssl_mode: SslMode::Prefer,
        ssh: None,
        env_tag: None,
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
        row_count: Some(1_240),
        columns: vec![column("id", "int4", true), column("email", "text", false)],
        primary_key: vec!["id".into()],
        foreign_keys: Vec::new(),
        indexes: Vec::new(),
    }
}

fn connected_app() -> CellarApp {
    let mut app = CellarApp::headless(vec![config("conn", "Epic Prod")]);
    app.model.finish_connect(
        "conn",
        Ok(vec![Database {
            name: "app".into(),
            is_default: true,
            schemas: vec![Schema {
                name: "public".into(),
                tables: vec![users_table()],
                views: Vec::new(),
            }],
        }]),
    );
    app.model.toggle_connection_expanded("conn");
    app
}

fn app_with_two_tabs() -> CellarApp {
    let mut app = connected_app();
    for table in ["users", "sessions"] {
        app.model.open_table(TableTarget {
            connection_id: "conn".into(),
            database: "app".into(),
            schema: "public".into(),
            table: table.into(),
        });
    }
    app
}

// ---------------------------------------------------------------------------------------------
// Title bar
// ---------------------------------------------------------------------------------------------

#[test]
fn titlebar_is_34_points_with_every_toggle() {
    let runtime = runtime(crate::tests::headless());
    let titlebar = rect(&runtime, "titlebar");
    assert!((titlebar[3] - TITLEBAR_HEIGHT).abs() < 0.5);
    assert!((titlebar[1]).abs() < 0.5, "titlebar sits at the top");
    assert!((titlebar[2] - DEFAULT_SIZE.0).abs() < 0.5);
    for key in [
        "titlebar",
        "open-command-palette",
        "toggle-left-panel",
        "toggle-bottom-panel",
        "toggle-right-panel",
        "toggle-settings",
    ] {
        assert!(runtime.find(key).is_some(), "missing {key}");
    }

    // The panel toggles are ghost buttons, as in GPUI: a 22 point rounded target
    // with no border at all, and the palette pill carries only a hairline.
    let border = |key: &str| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no element keyed {key:?}"))
            .border_color
    };
    for key in [
        "toggle-left-panel",
        "toggle-bottom-panel",
        "toggle-right-panel",
        "toggle-settings",
    ] {
        assert!(border(key).is_none(), "{key} draws a border box");
        let [w, h] = [rect(&runtime, key)[2], rect(&runtime, key)[3]];
        let p = runtime.state.theme.palette;
        assert!((w - p.px(22.)).abs() < 0.5 && (h - p.px(22.)).abs() < 0.5);
    }
    let p = runtime.state.theme.palette;
    assert_eq!(border("open-command-palette"), Some(p.border));
}

#[test]
fn titlebar_toggles_flip_the_panels() {
    let mut runtime = runtime(crate::tests::headless());
    assert!(runtime.find("sidebar").is_some());

    runtime.click("toggle-left-panel");
    runtime.frame(0.0);
    assert!(!runtime.state.panels.sidebar_open);
    assert!(runtime.find("sidebar").is_none());
    assert!(runtime.find("empty-state").is_some());

    runtime.click("toggle-left-panel");
    runtime.frame(0.0);
    assert!(runtime.state.panels.sidebar_open);
    assert!(runtime.find("sidebar").is_some());

    runtime.click("toggle-bottom-panel");
    runtime.frame(0.0);
    assert!(runtime.state.panels.bottom_panel_open);
    assert!(runtime.find("bottom-panel").is_some());

    runtime.click("toggle-right-panel");
    runtime.frame(0.0);
    assert!(runtime.state.panels.ai_panel_open);
    assert!(runtime.find("ai-panel").is_some());

    runtime.click("toggle-settings");
    runtime.frame(0.0);
    assert!(runtime.state.modals.settings.is_some());
}

#[test]
fn titlebar_breadcrumbs_follow_the_active_tab() {
    let mut app = connected_app();
    app.model.new_query(QueryTarget {
        connection_id: "conn".into(),
        database: "app".into(),
    });
    let runtime = runtime(app);
    assert!(runtime.find("titlebar-connection").is_some());
    assert!(runtime.find("switch-query-database").is_some());
    assert!(runtime.find("titlebar-context").is_some());
    let drawn = texts(&runtime);
    for expected in ["Epic Prod", "app", "untitled-1.sql"] {
        assert!(
            drawn.iter().any(|text| text == expected),
            "missing {expected:?} in {drawn:?}"
        );
    }
}

#[test]
fn query_database_popover_switches_the_tab() {
    let mut app = CellarApp::headless(vec![config("conn", "Epic Prod")]);
    app.model.finish_connect(
        "conn",
        Ok(vec![
            Database {
                name: "app".into(),
                is_default: true,
                schemas: vec![Schema {
                    name: "public".into(),
                    tables: vec![users_table()],
                    views: Vec::new(),
                }],
            },
            Database {
                name: "analytics".into(),
                is_default: false,
                schemas: Vec::new(),
            },
        ]),
    );
    let id = app.model.new_query(QueryTarget {
        connection_id: "conn".into(),
        database: "app".into(),
    });
    let mut runtime = runtime(app);

    runtime.click("switch-query-database");
    runtime.frame(0.0);
    let menu = runtime
        .state
        .modals
        .menus
        .query_database
        .as_ref()
        .expect("database popover state");
    assert_eq!(menu.tab_id, id);
    assert!(runtime.find("query-database-menu").is_some());
    assert!(has_text(&runtime, "analytics"));

    runtime.click("query-database-item1");
    runtime.frame(0.0);
    assert!(runtime.state.modals.menus.query_database.is_none());
    let database = runtime
        .state
        .model
        .tabs()
        .iter()
        .find_map(|tab| match &tab.kind {
            cellar_app_core::model::TabKind::Query { target, .. } => Some(target.database.clone()),
            _ => None,
        });
    assert_eq!(database.as_deref(), Some("analytics"));
}

#[test]
fn command_pill_opens_the_palette() {
    let mut runtime = runtime(crate::tests::headless());
    runtime.click("open-command-palette");
    runtime.frame(0.0);
    assert!(runtime.state.modals.command_palette.is_some());
}

// Empty state
// ---------------------------------------------------------------------------------------------

#[test]
fn empty_state_welcomes_a_fresh_install() {
    let runtime = runtime(crate::tests::headless());
    assert!(runtime.find("empty-state").is_some());
    assert!(runtime.find("empty-new-connection").is_some());
    assert!(runtime.find("empty-import-connections").is_some());
    assert!(runtime.find("empty-open-sqlite").is_some());
    for expected in ["Welcome to Cellar", "New connection", "Import connections"] {
        assert!(has_text(&runtime, expected), "missing {expected}");
    }
}

#[test]
fn empty_state_prompts_for_a_table_when_connections_exist() {
    let app = CellarApp::headless(vec![config("one", "Analytics")]);
    let runtime = runtime(app);
    assert!(has_text(&runtime, "Open a table to begin"));
    assert!(!has_text(&runtime, "Welcome to Cellar"));
    assert!(has_text(&runtime, "new connection"));
    assert!(has_text(&runtime, "command palette"));
}

#[test]
fn empty_state_fills_the_window_below_the_titlebar() {
    let runtime = runtime(crate::tests::headless());
    let empty = rect(&runtime, "empty-state");
    let titlebar = rect(&runtime, "titlebar");
    assert!(empty[1] >= titlebar[1] + titlebar[3] - 0.5);
    assert!((empty[0] + empty[2] - DEFAULT_SIZE.0).abs() < 1.0);
}

#[test]
fn empty_state_welcome_card_matches_the_gpui_metrics() {
    let runtime = runtime(crate::tests::headless());
    let p = runtime.state.theme.palette;
    let card = rect(&runtime, "empty-welcome-card");
    assert!(
        card[2] <= p.px(540.) + 0.5,
        "card width {} exceeds 540 points",
        card[2]
    );
    assert!(
        card[2] > p.px(400.),
        "card is not drawn at its designed width"
    );
    assert!(card[3] > p.px(300.), "card height {}", card[3]);
    // Centred in the pane below the titlebar.
    let empty = rect(&runtime, "empty-state");
    let left = card[0] - empty[0];
    let right = empty[0] + empty[2] - (card[0] + card[2]);
    assert!((left - right).abs() < 1.0, "card is not centred");
}

// ---------------------------------------------------------------------------------------------
// Status bar and toast
// ---------------------------------------------------------------------------------------------

#[test]
fn status_bar_describes_the_connection_and_query() {
    let mut app = connected_app();
    let mut prod = config("conn", "Epic Prod");
    prod.env_tag = Some(EnvTag::Prod);
    app.model = cellar_app_core::model::AppModel::new(vec![prod]);
    app.model.finish_connect(
        "conn",
        Ok(vec![Database {
            name: "app".into(),
            is_default: true,
            schemas: vec![Schema {
                name: "public".into(),
                tables: vec![users_table()],
                views: Vec::new(),
            }],
        }]),
    );
    app.driver_infos.insert(
        "conn".into(),
        DriverInfo {
            engine: Engine::Postgres,
            version: "PostgreSQL 16.2 on arm64".into(),
        },
    );
    app.model.open_table(TableTarget {
        connection_id: "conn".into(),
        database: "app".into(),
        schema: "public".into(),
        table: "users".into(),
    });
    let runtime = runtime(app);

    let status = rect(&runtime, "status-bar");
    assert!((status[3] - STATUS_BAR_HEIGHT).abs() < 0.5);
    for expected in [
        "Epic Prod",
        "POSTGRES",
        "PostgreSQL 16.2",
        "cellar@db.internal",
        "SSL · prefer",
        "PROD",
        "UTF-8 · LF",
    ] {
        assert!(has_text(&runtime, expected), "missing {expected}");
    }
}

#[test]
fn status_bar_shows_a_pending_edit_badge_that_reviews() {
    let mut app = connected_app();
    let target = TableTarget {
        connection_id: "conn".into(),
        database: "app".into(),
        schema: "public".into(),
        table: "users".into(),
    };
    let (tab_id, _) = app.model.open_table(target.clone());
    let result = QueryResult {
        columns: vec![
            ColumnMeta {
                name: "id".into(),
                data_type: "int4".into(),
                nullable: false,
            },
            ColumnMeta {
                name: "email".into(),
                data_type: "text".into(),
                nullable: true,
            },
        ],
        rows: vec![vec![
            CellValue::Int(1),
            CellValue::Text("ada@example.com".into()),
        ]],
        notices: Vec::new(),
        notice_capture: cellar_core::query::NoticeCapture::unsupported("test"),
        rows_affected: None,
        duration_ms: 3,
        truncated: false,
        total_rows: Some(1),
    };
    let mut grid = TableGridState::new(format!("grid-{tab_id}"));
    grid.columns = result.columns.clone();
    grid.rows = result.rows.clone();
    let mut editable =
        EditableGrid::new_with_source_engine(target, users_table(), &result, Engine::Postgres);
    editable
        .set_value(0, 1, Some("grace@example.com".into()), &result)
        .expect("text edit");
    assert_eq!(editable.pending_count(), 1);
    grid.grid = Some(editable);
    app.table_grids.insert(tab_id.to_string(), grid);

    let mut runtime = runtime(app);
    assert!(runtime.find("status-pending-edits").is_some());
    assert!(has_text(&runtime, "1 pending"));
    runtime.click("status-pending-edits");
    runtime.frame(0.0);
    assert!(runtime.state.modals.commit_review.is_some());
}

#[test]
fn update_toast_offers_view_and_dismiss() {
    let mut app = crate::tests::headless();
    app.modals.updater.status = cellar_app_core::domain::updater_core::UpdateStatus::Available(
        cellar_app_core::domain::updater_core::UpdateInfo {
            version: "1.2.0".into(),
            notes: None,
            url: "https://example.com/cellar.tar.gz".into(),
            signature: "sig".into(),
        },
    );
    let mut runtime = runtime(app);
    assert!(runtime.find("update-toast").is_some());
    assert!(runtime.find("update-toast-view").is_some());
    let toast = rect(&runtime, "update-toast");
    let expected = runtime.state.theme.palette.px(280.);
    assert!(
        (toast[2] - expected).abs() < 1.0,
        "toast width {}",
        toast[2]
    );
    assert!(has_text(&runtime, "Update"));
    assert!(has_text(&runtime, "Version 1.2.0 is ready to download."));

    runtime.click("update-toast-dismiss");
    runtime.frame(0.0);
    assert_eq!(
        runtime.state.modals.updater.dismissed_version.as_deref(),
        Some("1.2.0")
    );
    assert!(runtime.find("update-toast").is_none());
}

#[test]
fn bottom_panel_resize_stays_inside_its_bounds() {
    let mut app = connected_app();
    app.panels.bottom_panel_open = true;
    app.panels.bottom_panel_height = 200.0;
    let mut runtime = runtime(app);
    let panel = rect(&runtime, "bottom-panel");
    assert!(panel[3] > 0.0);

    let [x, y, w, h] = rect(&runtime, "bottom-panel-resizer");
    runtime.pointer_down(x + w / 2.0, y + h / 2.0);
    runtime.pointer_move(x + w / 2.0, y + h / 2.0 + 400.0);
    runtime.frame(0.0);
    runtime.pointer_up(x + w / 2.0, y + h / 2.0 + 400.0);
    runtime.frame(0.0);
    assert!(
        (runtime.state.panels.bottom_panel_height - super::BOTTOM_PANEL_MIN_HEIGHT).abs() < 1.0,
        "a long drag down lands on the floor, got {}",
        runtime.state.panels.bottom_panel_height
    );
}

#[test]
fn status_bar_and_chrome_survive_rebuilds() {
    let mut runtime = runtime(app_with_two_tabs());
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
        for key in ["shell", "titlebar", "sidebar", "status-bar", "tab-strip"] {
            assert!(runtime.find(key).is_some(), "lost {key}");
        }
    }
}

#[test]
fn the_bottom_panel_tab_order_is_stable() {
    assert_eq!(super::BOTTOM_TABS.len(), 5);
    assert_eq!(
        super::BOTTOM_TABS[0],
        crate::state::BottomPanelTabChoice::Results
    );
    assert_eq!(
        super::BOTTOM_TABS[4],
        crate::state::BottomPanelTabChoice::Notices
    );
}

#[test]
fn the_shell_view_is_a_pure_function_of_the_app() {
    fn shell_only(app: &CellarApp, cx: &mut Cx<CellarApp>) -> El {
        let mut layer = Vec::new();
        let body = super::render(app, cx, &mut layer);
        rune_kit::root(body, layer)
    }
    let mut runtime = Runtime::new(
        app_with_two_tabs(),
        shell_only,
        DEFAULT_SIZE,
        Env::new(true, 1.0),
    );
    runtime.frame(0.0);
    assert!(runtime.find("titlebar").is_some());
    assert!(runtime.find("status-bar").is_some());
}
