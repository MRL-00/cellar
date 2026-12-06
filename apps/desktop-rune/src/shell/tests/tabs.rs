//! Tab strip and split tests.

use super::*;

// Tabs and splits
// ---------------------------------------------------------------------------------------------

#[test]
fn tab_strip_renders_a_tab_per_open_table() {
    let runtime = runtime(app_with_two_tabs());
    assert!(runtime.find("tab-strip").is_some());
    assert!(runtime.find("tab-1").is_some());
    assert!(runtime.find("tab-2").is_some());
    assert!(runtime.find("tab-1-close").is_some());
    assert!(runtime.find("new-query").is_some());
    assert!(runtime.find("split-horizontal").is_some());
    assert!(runtime.find("split-vertical").is_some());
    assert!(has_text(&runtime, "users"));
    assert!(has_text(&runtime, "sessions"));
    let strip = rect(&runtime, "tab-strip");
    let palette = runtime.state.theme.palette;
    assert!(
        (strip[3] - palette.tab_height).abs() < 1.0,
        "strip height {}",
        strip[3]
    );
    let tab = rect(&runtime, "tab-1");
    assert!(tab[2] <= palette.px(260.) + 0.5, "tab width {}", tab[2]);
}

#[test]
fn tabs_switch_on_click_and_close_from_their_button() {
    let mut runtime = runtime(app_with_two_tabs());
    runtime.click("tab-1");
    runtime.frame(0.0);
    assert_eq!(runtime.state.model.active_tab().map(|tab| tab.id), Some(1));

    runtime.click("tab-1-close");
    runtime.frame(0.0);
    assert_eq!(runtime.state.model.tabs().len(), 1);
    assert!(runtime.find("tab-1").is_none());
    assert!(runtime.find("tab-2").is_some());
}

#[test]
fn inactive_tabs_reveal_their_close_button_only_on_hover() {
    let mut runtime = runtime(app_with_two_tabs());
    let opacity = |runtime: &Runtime<CellarApp>, key: &str| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no element keyed {key:?}"))
            .opacity
    };
    assert_eq!(opacity(&runtime, "tab-2-close"), 1.0, "active tab shows ×");
    assert_eq!(opacity(&runtime, "tab-1-close"), 0.0, "idle tab hides ×");

    let [x, y, w, h] = rect(&runtime, "tab-1");
    runtime.pointer_move(x + w / 2.0, y + h / 2.0);
    runtime.frame(0.0);
    assert_eq!(
        opacity(&runtime, "tab-1-close"),
        1.0,
        "hovering the tab reveals ×"
    );
}

#[test]
fn tab_plus_opens_a_query_editor() {
    let mut runtime = runtime(connected_app());
    let before = runtime.state.model.tabs().len();
    runtime.click("new-query");
    runtime.frame(0.0);
    assert_eq!(runtime.state.model.tabs().len(), before + 1);
    assert!(matches!(
        runtime
            .state
            .model
            .active_tab()
            .map(|tab| &tab.kind)
            .expect("new tab"),
        cellar_app_core::model::TabKind::Query { .. }
    ));
}

#[test]
fn tab_context_menu_offers_close_and_pin() {
    let mut runtime = runtime(app_with_two_tabs());
    let [x, y, w, h] = rect(&runtime, "tab-1");
    runtime.secondary_down(x + w / 2.0, y + h / 2.0);
    runtime.secondary_up(x + w / 2.0, y + h / 2.0);
    runtime.frame(0.0);
    assert_eq!(
        runtime
            .state
            .modals
            .menus
            .tab
            .as_ref()
            .map(|menu| menu.tab_id),
        Some(1)
    );
    let drawn = texts(&runtime);
    for expected in [
        "Close",
        "Close Others",
        "Close Tabs to the Right",
        "Pin tab",
    ] {
        assert!(
            drawn.iter().any(|text| text == expected),
            "missing {expected:?}"
        );
    }
}

#[test]
fn tab_reorder_moves_the_tab_in_the_model() {
    let mut app = app_with_two_tabs();
    assert!(app.model.reorder_tab(2, 1));
    let order: Vec<u64> = app.model.tabs().iter().map(|tab| tab.id).collect();
    assert_eq!(order, vec![2, 1]);
}

#[test]
fn splits_render_two_panes_with_their_own_strips() {
    let mut app = app_with_two_tabs();
    assert!(app.model.toggle_split(SplitOrientation::Vertical));
    let runtime = runtime(app);
    assert!(runtime.find("workspace-split-panes").is_some());
    assert!(runtime.find("workspace-pane-0").is_some());
    assert!(runtime.find("workspace-pane-1").is_some());
    assert!(runtime.find("tab-strip-0").is_some());
    assert!(runtime.find("tab-strip-1").is_some());
}

#[test]
fn split_toggles_flip_the_orientation() {
    let mut runtime = runtime(app_with_two_tabs());
    runtime.click("split-horizontal");
    runtime.frame(0.0);
    assert_eq!(
        runtime.state.model.split(),
        Some(SplitOrientation::Horizontal)
    );
    // In a split every strip keys its own buttons by pane.
    runtime.click("split-vertical-0");
    runtime.frame(0.0);
    assert_eq!(
        runtime.state.model.split(),
        Some(SplitOrientation::Vertical)
    );
    runtime.click("split-vertical-0");
    runtime.frame(0.0);
    assert_eq!(runtime.state.model.split(), None);
}

#[test]
fn a_dirty_query_tab_shows_its_dot() {
    let mut app = connected_app();
    let id = app.model.new_query(QueryTarget {
        connection_id: "conn".into(),
        database: "app".into(),
    });
    app.query_editor_mut(id).sql = rune::TextEdit::new("select 1");
    let runtime = runtime(app);
    assert!(runtime.find(&format!("tab-{id}-dirty")).is_some());
}

#[test]
fn dragging_a_tab_onto_another_reorders_it() {
    let _drag = drag_guard();
    let mut runtime = runtime(app_with_two_tabs());
    let [x1, y1, w1, h1] = rect(&runtime, "tab-1");
    let [x2, y2, w2, h2] = rect(&runtime, "tab-2");
    assert!(x1 < x2, "tab 1 starts left of tab 2");

    runtime.pointer_down(x2 + w2 / 2.0, y2 + h2 / 2.0);
    runtime.pointer_move(x2 + w2 / 2.0 - 24.0, y2 + h2 / 2.0);
    runtime.frame(0.0);
    runtime.pointer_move(x1 + w1 / 2.0, y1 + h1 / 2.0);
    runtime.frame(0.0);
    for zone in [
        "split-drop-left",
        "split-drop-right",
        "split-drop-top",
        "split-drop-bottom",
    ] {
        assert!(
            runtime.find(zone).is_some(),
            "missing {zone} while dragging"
        );
    }
    runtime.pointer_up(x1 + w1 / 2.0, y1 + h1 / 2.0);
    runtime.frame(0.0);

    let order: Vec<u64> = runtime
        .state
        .model
        .tabs()
        .iter()
        .map(|tab| tab.id)
        .collect();
    assert_eq!(order, vec![2, 1], "the dragged tab lands on the target");
    assert!(runtime.find("split-drop-left").is_none());
}

#[test]
fn dropping_a_tab_on_an_edge_splits_the_workspace() {
    let _drag = drag_guard();
    let mut runtime = runtime(app_with_two_tabs());
    let [x, y, w, h] = rect(&runtime, "tab-1");
    let content = rect(&runtime, "workspace-content");
    runtime.pointer_down(x + w / 2.0, y + h / 2.0);
    runtime.pointer_move(x + w / 2.0, y + h / 2.0 + 24.0);
    runtime.frame(0.0);
    let target_x = content[0] + content[2] * 0.92;
    let target_y = content[1] + content[3] * 0.5;
    runtime.pointer_move(target_x, target_y);
    runtime.frame(0.0);
    runtime.pointer_up(target_x, target_y);
    runtime.frame(0.0);
    assert_eq!(
        runtime.state.model.split(),
        Some(SplitOrientation::Vertical),
        "dropping on the right edge splits right"
    );
    assert!(runtime.find("workspace-split-panes").is_some());
}

#[test]
fn tab_strip_separates_tabs_and_buttons_from_the_strip() {
    let runtime = runtime(app_with_two_tabs());
    let p = runtime.state.theme.palette;
    // Tabs sit flush in a 30 point strip and share its height.
    let strip = rect(&runtime, "tab-strip");
    for key in ["tab-1", "tab-2"] {
        let tab = rect(&runtime, key);
        assert!(
            (tab[1] - strip[1]).abs() < 0.5,
            "{key} sits at the strip top"
        );
        assert!((tab[3] - p.tab_height).abs() < 0.5, "{key} fills the strip");
    }
    // The right-hand controls stay inside the strip and are hit-testable.
    for key in ["split-horizontal", "split-vertical", "reopen-closed-tab"] {
        let button = rect(&runtime, key);
        assert!(
            button[2] >= p.px(22.) - 0.5,
            "{key} is at least 22 points wide"
        );
        assert!(button[1] >= strip[1], "{key} is inside the strip");
        assert!(button[1] + button[3] <= strip[1] + strip[3] + 0.5);
        assert!(
            button[0] + button[2] <= strip[0] + strip[2] + 0.5,
            "{key} stays inside the strip"
        );
    }
}

#[test]
fn status_bar_leaves_the_tab_count_to_the_strip() {
    let mut app = connected_app();
    app.model.open_table(TableTarget {
        connection_id: "conn".into(),
        database: "app".into(),
        schema: "public".into(),
        table: "users".into(),
    });
    // GPUI's status bar carries metrics and encoding only: no tab census, and no
    // success tick ahead of the row count.
    let single = texts(&runtime(app));
    for absent in ["1 tab", "1 tabs", "✓"] {
        assert!(
            !single.iter().any(|text| text == absent),
            "{absent:?} in {single:?}"
        );
    }

    let pair = runtime(app_with_two_tabs());
    assert!(!has_text(&pair, "2 tabs"), "{:?}", texts(&pair));
}
