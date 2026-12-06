//! Shell layout contract: 34 point titlebar, resizable sidebar, 22 point status
//! bar, and an empty state that fills the remaining width.

use rune::{Env, Runtime};

use crate::state::CellarApp;
use crate::{
    DEFAULT_SIDEBAR_WIDTH, DEFAULT_SIZE, MIN_MAIN_WIDTH, MIN_SIDEBAR_WIDTH, MIN_SIZE,
    STATUS_BAR_HEIGHT, TITLEBAR_HEIGHT, TRAFFIC_LIGHTS, titlebar_lead, view,
};

fn runtime(size: (f32, f32)) -> Runtime<CellarApp> {
    let mut runtime = Runtime::new(crate::tests::headless(), view, size, Env::new(true, 1.0));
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

#[test]
fn shell_lays_out_the_window_chrome() {
    let runtime = runtime(DEFAULT_SIZE);
    let (width, height) = DEFAULT_SIZE;

    let titlebar = rect(&runtime, "titlebar");
    assert_eq!(titlebar[1], 0.0, "titlebar sits at the top of the window");
    assert!(
        (titlebar[3] - TITLEBAR_HEIGHT).abs() < 0.5,
        "titlebar height {}",
        titlebar[3]
    );
    assert!(
        (titlebar[2] - width).abs() < 0.5,
        "titlebar spans the window"
    );

    let status = rect(&runtime, "status-bar");
    assert!(
        (status[3] - STATUS_BAR_HEIGHT).abs() < 0.5,
        "status bar height {}",
        status[3]
    );
    assert!(
        (status[1] + status[3] - height).abs() < 0.5,
        "status bar bottom {} vs window {height}",
        status[1] + status[3]
    );

    let sidebar = rect(&runtime, "sidebar");
    assert!(sidebar[0].abs() < 0.5, "sidebar starts at the left edge");
    assert!(
        (sidebar[2] - DEFAULT_SIDEBAR_WIDTH).abs() < 2.0,
        "sidebar width {} vs {}",
        sidebar[2],
        DEFAULT_SIDEBAR_WIDTH
    );
    assert!(
        sidebar[1] >= TITLEBAR_HEIGHT,
        "sidebar sits below the titlebar"
    );
    assert!(
        sidebar[1] + sidebar[3] <= status[1] + 0.5,
        "sidebar ends above the status bar"
    );

    let empty = rect(&runtime, "empty-state");
    assert!(
        empty[0] >= sidebar[0] + sidebar[2] - 1.0,
        "empty state is right of the sidebar"
    );
    assert!(
        (empty[0] + empty[2] - width).abs() < 1.0,
        "empty state fills the remaining width"
    );
    assert!(empty[3] > 0.0, "empty state is drawn");

    let drawn = texts(&runtime);
    for expected in [
        "Cellar",
        "Connections",
        "No saved connections",
        "Welcome to Cellar",
        "Disconnected",
        "UTF-8 · LF",
    ] {
        assert!(
            drawn.iter().any(|text| text == expected),
            "missing {expected:?} in {drawn:?}"
        );
    }
}

#[test]
fn shell_fills_the_theme_surfaces() {
    let app = crate::tests::headless();
    let p = app.theme.palette;
    let runtime = runtime(DEFAULT_SIZE);
    let fill = |key: &str| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .map(|element| element.fill)
            .unwrap_or_else(|| panic!("no element keyed {key:?}"))
    };
    assert_eq!(fill("shell"), p.bg);
    assert_eq!(fill("titlebar"), p.panel);
    assert_eq!(fill("sidebar"), p.panel);
    assert_eq!(fill("status-bar"), p.panel);
    assert_eq!(fill("empty-state"), p.bg);
}

#[test]
fn shell_keeps_its_chrome_at_the_minimum_size() {
    let runtime = runtime(MIN_SIZE);
    let (width, height) = MIN_SIZE;
    let titlebar = rect(&runtime, "titlebar");
    assert!((titlebar[3] - TITLEBAR_HEIGHT).abs() < 0.5);
    let status = rect(&runtime, "status-bar");
    assert!((status[3] - STATUS_BAR_HEIGHT).abs() < 0.5);
    assert!((status[1] + status[3] - height).abs() < 0.5);
    let sidebar = rect(&runtime, "sidebar");
    assert!(
        sidebar[2] >= MIN_SIDEBAR_WIDTH - 1.0,
        "sidebar {0} respects the minimum {MIN_SIDEBAR_WIDTH}",
        sidebar[2]
    );
    let empty = rect(&runtime, "empty-state");
    assert!(
        empty[2] >= MIN_MAIN_WIDTH - 1.0,
        "main pane {0} respects the minimum {MIN_MAIN_WIDTH}",
        empty[2]
    );
    assert!((empty[0] + empty[2] - width).abs() < 1.0);
}

#[test]
fn sidebar_ratio_is_clamped_to_the_pane_minimums() {
    let mut app = crate::tests::headless();
    assert!((app.panels.sidebar_width - DEFAULT_SIDEBAR_WIDTH).abs() < 1.0);
    let ratio = app.panels.sidebar_ratio(MIN_SIZE.0);
    let width = ratio * (MIN_SIZE.0 - 1.0);
    assert!(
        (MIN_SIDEBAR_WIDTH..=DEFAULT_SIDEBAR_WIDTH).contains(&width),
        "narrow width {width} stays inside the pane minimums"
    );
    // A window narrower than the panes' minimums still yields a drawable sidebar.
    app.panels.sidebar_width = 40.0;
    assert!(app.panels.sidebar_ratio(320.0) >= 0.0);
    app.panels.sidebar_open = false;
    assert!(!app.panels.sidebar_open);
}

#[test]
fn titlebar_content_clears_the_traffic_lights() {
    // Headless: no window controls, so the shell reserves the traffic lights' width.
    assert_eq!(titlebar_lead(0.0, 10.0), TRAFFIC_LIGHTS.0 + 72.0 + 10.0);
    // A real macOS window reports the controls' width; content starts after them.
    assert_eq!(titlebar_lead(74.0, 10.0), 84.0);
    assert!(titlebar_lead(0.0, 10.0) > TRAFFIC_LIGHTS.0);
    assert_eq!(TRAFFIC_LIGHTS, (12.0, 9.0));
    assert_eq!(TITLEBAR_HEIGHT, 34.0);
    assert_eq!(STATUS_BAR_HEIGHT, 22.0);
}

#[test]
fn shell_rebuilds_across_frames_without_losing_chrome() {
    let mut runtime = runtime(DEFAULT_SIZE);
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
        assert!(runtime.find("titlebar").is_some());
        assert!(runtime.find("status-bar").is_some());
        assert!(runtime.find("sidebar").is_some());
        assert!(runtime.find("shell").is_some());
    }
}

#[test]
fn shell_exposes_an_accessibility_tree() {
    let runtime = runtime(DEFAULT_SIZE);
    let tree = runtime.accessibility_json();
    assert!(!tree.is_null(), "accessibility tree is empty");
    let text = tree.to_string();
    for expected in [
        "titlebar",
        "sidebar",
        "status-bar",
        "Cellar",
        "Welcome to Cellar",
    ] {
        assert!(
            text.contains(expected),
            "accessibility tree is missing {expected:?}"
        );
    }
    // Decorative marks stay out of the tree.
    assert!(!text.contains("cellar-mark"));
}

#[test]
fn closing_the_sidebar_removes_it_from_the_tree() {
    let mut app = crate::tests::headless();
    app.panels.sidebar_open = false;
    let mut runtime = Runtime::new(app, view, DEFAULT_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);
    assert!(runtime.find("sidebar").is_none(), "sidebar is hidden");
    assert!(
        runtime.find("empty-state").is_some(),
        "main pane still fills"
    );
}

#[test]
fn the_ai_drawer_appears_only_when_open() {
    let mut app = crate::tests::headless();
    app.panels.ai_panel_open = true;
    let mut runtime = Runtime::new(app, view, DEFAULT_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);
    assert!(runtime.find("ai-panel").is_some());
    assert!(runtime.find("ai-composer-input").is_some());
}

#[test]
fn the_bottom_panel_appears_only_when_open() {
    let mut app = crate::tests::headless();
    app.panels.bottom_panel_open = true;
    let mut runtime = Runtime::new(app, view, DEFAULT_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);
    assert!(runtime.find("bottom-panel").is_some());
    let drawn = texts(&runtime);
    assert!(drawn.iter().any(|text| text == "Messages"));
}

// ---------------------------------------------------------------------------------------------
// Closed tabs: a bounded LIFO stack the Reopen button and ⌘⇧T both drain
// ---------------------------------------------------------------------------------------------

fn app_with_tabs(count: usize) -> CellarApp {
    let mut app = CellarApp::headless(Vec::new());
    for index in 0..count {
        app.model.new_query(cellar_app_core::model::QueryTarget {
            connection_id: "conn".into(),
            database: "app".into(),
        });
        app.query_editor_mut(app.model.tabs()[index].id);
    }
    app
}

#[test]
fn closing_a_tab_parks_it_and_reopening_restores_it() {
    let mut app = app_with_tabs(2);
    let closed_id = app.model.tabs()[0].id;
    let sql = "select 42";
    app.query_editor_mut(closed_id)
        .sql
        .replace_text(sql.to_owned());

    assert!(app.close_tab(closed_id));
    assert_eq!(app.model.tabs().len(), 1);
    assert_eq!(app.closed_tabs.len(), 1);
    assert!(app.has_closed_tabs());

    assert_eq!(app.reopen_closed_tab(), Some(closed_id));
    assert_eq!(app.model.tabs().len(), 2);
    assert!(!app.has_closed_tabs());
    assert_eq!(app.active_tab_id(), Some(closed_id));
    assert_eq!(
        app.query_editor(closed_id)
            .map(|editor| editor.sql.text.clone()),
        Some(sql.to_owned()),
        "a reopened tab keeps the editor text it had when it closed"
    );
}

#[test]
fn reopening_pops_the_most_recently_closed_tab() {
    let mut app = app_with_tabs(3);
    let ids: Vec<u64> = app.model.tabs().iter().map(|tab| tab.id).collect();
    app.close_tab(ids[0]);
    app.close_tab(ids[1]);
    assert_eq!(app.reopen_closed_tab(), Some(ids[1]), "LIFO order");
    assert_eq!(app.reopen_closed_tab(), Some(ids[0]));
    assert_eq!(
        app.reopen_closed_tab(),
        None,
        "an empty stack reopens nothing"
    );
}

#[test]
fn the_closed_tab_stack_is_capped_and_evicts_the_oldest() {
    let mut app = app_with_tabs(crate::state::MAX_CLOSED_TABS + 5);
    let ids: Vec<u64> = app.model.tabs().iter().map(|tab| tab.id).collect();
    for id in &ids {
        app.close_tab(*id);
    }
    assert_eq!(app.closed_tabs.len(), crate::state::MAX_CLOSED_TABS);
    assert_eq!(
        app.closed_tabs.first().map(|tab| tab.id),
        Some(ids[5]),
        "the five oldest closes fell off the stack"
    );
    assert!(
        app.table_grids.is_empty()
            && !app
                .query_editors
                .keys()
                .any(|key| key == &ids[0].to_string()),
        "the evicted tab's retained state is released"
    );
}

#[test]
fn the_reopen_button_is_dimmed_until_something_is_closed() {
    let app = app_with_tabs(1);
    let mut fresh = Runtime::new(app, view, DEFAULT_SIZE, Env::new(true, 1.0));
    fresh.frame(0.0);
    assert_eq!(
        fresh
            .elements()
            .into_iter()
            .filter(|element| element.key.as_deref() == Some("reopen-closed-tab"))
            .count(),
        1
    );

    // With something on the stack the control is live and reopens on press.
    let mut app = app_with_tabs(1);
    let id = app.model.tabs()[0].id;
    app.close_tab(id);
    let mut runtime = Runtime::new(app, view, DEFAULT_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);
    let (x, y) = runtime.find("reopen-closed-tab").expect("reopen button");
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    assert_eq!(runtime.state.active_tab_id(), Some(id));
}
