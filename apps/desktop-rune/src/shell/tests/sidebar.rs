//! Sidebar and schema-tree tests.

use super::*;

// Sidebar
// ---------------------------------------------------------------------------------------------

#[test]
fn sidebar_renders_header_filter_and_settings() {
    let mut app = crate::tests::headless();
    app.model = cellar_app_core::model::AppModel::new(vec![
        config("one", "Analytics"),
        config("two", "Billing"),
    ]);
    let runtime = runtime(app);
    assert!(runtime.find("sidebar-header").is_some());
    assert!(runtime.find("sidebar-filter").is_some());
    assert!(runtime.find("sidebar-menu").is_some());
    assert!(runtime.find("connection-one").is_some());
    assert!(runtime.find("connection-two").is_some());
    assert!(has_text(&runtime, "Connections"));
}

#[test]
fn sidebar_filter_narrows_connections() {
    let mut app = crate::tests::headless();
    app.model = cellar_app_core::model::AppModel::new(vec![
        config("one", "Analytics"),
        config("two", "Billing"),
    ]);
    app.sidebar.filter = rune::TextEdit::new("bill");
    let runtime = runtime(app);
    assert!(runtime.find("connection-two").is_some());
    assert!(runtime.find("connection-one").is_none());
}

#[test]
fn sidebar_shows_an_empty_hint_without_connections() {
    let runtime = runtime(crate::tests::headless());
    assert!(has_text(&runtime, "No saved connections"));
    assert!(has_text(&runtime, "Add one to browse a schema"));
}

#[test]
fn sidebar_folders_render_their_children() {
    let mut app = crate::tests::headless();
    app.model = cellar_app_core::model::AppModel::new(vec![config("one", "Analytics")]);
    app.sidebar_layout.items = vec![SidebarItem::Folder {
        id: "folder-1".into(),
        name: "Work".into(),
        collapsed: false,
        children: vec!["one".into()],
        color: Some("#4f8ff7".into()),
    }];
    let mut runtime = runtime(app);
    assert!(runtime.find("folder-folder-1").is_some());
    assert!(runtime.find("folder-actions-folder-1").is_some());
    assert!(runtime.find("connection-one").is_some());
    assert!(has_text(&runtime, "Work"));

    // A folder's `…` button stays hidden until the row is hovered, so unhovered
    // rows carry the chevron, colour, name and count only.
    let opacity = |runtime: &Runtime<CellarApp>, key: &str| {
        runtime
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no element keyed {key:?}"))
            .opacity
    };
    assert_eq!(opacity(&runtime, "folder-actions-folder-1"), 0.0);
    let [x, y, w, h] = rect(&runtime, "folder-folder-1");
    runtime.pointer_move(x + w / 2.0, y + h / 2.0);
    runtime.frame(0.0);
    assert_eq!(opacity(&runtime, "folder-actions-folder-1"), 1.0);
}

#[test]
fn sidebar_folders_collapse_and_hide_their_children() {
    let mut app = crate::tests::headless();
    app.model = cellar_app_core::model::AppModel::new(vec![config("one", "Analytics")]);
    app.sidebar_layout.items = vec![SidebarItem::Folder {
        id: "folder-1".into(),
        name: "Work".into(),
        collapsed: true,
        children: vec!["one".into()],
        color: None,
    }];
    let runtime = runtime(app);
    assert!(runtime.find("folder-folder-1").is_some());
    assert!(runtime.find("connection-one").is_none());
}

#[test]
fn sidebar_folder_rename_commits_the_draft() {
    let mut app = crate::tests::headless();
    app.sidebar_layout.items = vec![SidebarItem::Folder {
        id: "folder-1".into(),
        name: "Work".into(),
        collapsed: false,
        children: Vec::new(),
        color: None,
    }];
    crate::shell::commands::begin_folder_rename(&mut app, "folder-1");
    assert!(app.sidebar.folder_rename.is_some());
    if let Some(draft) = app.sidebar.folder_rename.as_mut() {
        draft.replace_text("Projects");
    }
    crate::shell::commands::commit_folder_rename(&mut app);
    assert!(matches!(
        app.sidebar_layout.items.as_slice(),
        [SidebarItem::Folder { name, .. }] if name == "Projects"
    ));
    assert!(app.sidebar.folder_rename.is_none());

    let renaming = runtime(app);
    assert!(renaming.find("folder-folder-1").is_some());
}

#[test]
fn sidebar_rename_input_renders_in_place() {
    let mut app = crate::tests::headless();
    app.sidebar_layout.items = vec![SidebarItem::Folder {
        id: "folder-1".into(),
        name: "Work".into(),
        collapsed: false,
        children: Vec::new(),
        color: None,
    }];
    crate::shell::commands::begin_folder_rename(&mut app, "folder-1");
    let runtime = runtime(app);
    assert!(runtime.find("folder-rename-input").is_some());
    assert!(runtime.find("folder-empty-folder-1").is_some());
}

#[test]
fn sidebar_drag_moves_a_connection_into_a_folder() {
    let mut app = crate::tests::headless();
    app.sidebar_layout.items = vec![
        SidebarItem::Connection { id: "one".into() },
        SidebarItem::Folder {
            id: "folder-1".into(),
            name: "Work".into(),
            collapsed: false,
            children: vec!["two".into()],
            color: None,
        },
    ];
    let drag = DraggedSidebarItem {
        kind: SidebarDragKind::Connection,
        id: "one".into(),
        label: "One".into(),
    };
    assert!(crate::shell::commands::apply_sidebar_drop(
        &mut app,
        &drag,
        SidebarDropTarget::Folder("folder-1".into(), 1),
    ));
    assert!(matches!(
        &app.sidebar_layout.items[0],
        SidebarItem::Folder { children, .. } if children == &["two", "one"]
    ));
    assert_eq!(app.sidebar_layout.items.len(), 1);
}

#[test]
fn sidebar_context_menu_opens_on_a_connection() {
    let mut app = crate::tests::headless();
    app.model = cellar_app_core::model::AppModel::new(vec![config("one", "Analytics")]);
    let mut runtime = runtime(app);
    let [x, y, w, h] = rect(&runtime, "connection-one");
    runtime.secondary_down(x + w / 2.0, y + h / 2.0);
    runtime.secondary_up(x + w / 2.0, y + h / 2.0);
    runtime.frame(0.0);
    let menu = runtime
        .state
        .modals
        .menus
        .connection
        .as_ref()
        .expect("connection menu state");
    assert_eq!(menu.connection_id, "one");
    assert!(runtime.find("connection-context-menu").is_some());
    assert!(has_text(&runtime, "Edit…"));
    assert!(has_text(&runtime, "Remove connection"));
}

#[test]
fn sidebar_actions_menu_lists_workspace_commands() {
    let mut app = crate::tests::headless();
    app.modals.menus.sidebar_actions =
        Some(crate::state::modals::SidebarActionsMenuState { x: 40.0, y: 40.0 });
    let runtime = runtime(app);
    for expected in ["New connection", "New folder", "Settings"] {
        assert!(has_text(&runtime, expected), "missing {expected}");
    }
}

#[test]
fn schema_tree_shows_databases_schemas_and_tables() {
    let runtime = runtime(connected_app());
    assert!(runtime.find("schema-tree-conn").is_some());
    assert!(runtime.find("tree-db-conn-app").is_some());
    assert!(runtime.find("tree-schema-conn-app-public").is_some());
    assert!(runtime.find("tree-group-conn-app-public-tables").is_some());
    assert!(runtime.find("tree-table-conn-app-public-users").is_some());
    assert!(has_text(&runtime, "users"));
    assert!(has_text(&runtime, "1.2k"));
}

#[test]
fn schema_tree_expands_a_table_into_its_columns() {
    let mut app = connected_app();
    app.model
        .toggle_node(cellar_app_core::model::SchemaNode::relation(&TableTarget {
            connection_id: "conn".into(),
            database: "app".into(),
            schema: "public".into(),
            table: "users".into(),
        }));
    let runtime = runtime(app);
    let drawn = texts(&runtime);
    for expected in ["id", "email", "int4", "text"] {
        assert!(
            drawn.iter().any(|text| text == expected),
            "missing {expected:?} in {drawn:?}"
        );
    }
}

#[test]
fn schema_tree_keys_move_focus_and_toggle_nodes() {
    let runtime_app = connected_app();
    let mut runtime = runtime(runtime_app);
    runtime.update(|_app: &mut CellarApp, tx: &mut rune::Tx| {
        tx.focus("tree-db-conn-app", true);
    });
    runtime.frame(0.0);
    assert!(runtime.state.sidebar.focused_node.is_none());

    runtime.key(KeyEvent::from(Key::Down));
    runtime.frame(0.0);
    assert_eq!(
        runtime.state.sidebar.focused_node.as_deref(),
        Some("tree-schema-conn-app-public")
    );

    runtime.key(KeyEvent::from(Key::Up));
    runtime.frame(0.0);
    assert_eq!(
        runtime.state.sidebar.focused_node.as_deref(),
        Some("tree-db-conn-app")
    );

    // Left collapses the database; Right expands it again.
    runtime.key(KeyEvent::from(Key::Left));
    runtime.frame(0.0);
    assert!(runtime.find("tree-schema-conn-app-public").is_none());
    runtime.key(KeyEvent::from(Key::Right));
    runtime.frame(0.0);
    assert!(runtime.find("tree-schema-conn-app-public").is_some());
}

#[test]
fn schema_tree_right_click_opens_the_table_menu() {
    let mut runtime = runtime(connected_app());
    let [x, y, w, h] = rect(&runtime, "tree-table-conn-app-public-users");
    runtime.secondary_down(x + w / 2.0, y + h / 2.0);
    runtime.secondary_up(x + w / 2.0, y + h / 2.0);
    runtime.frame(0.0);
    let menu = runtime
        .state
        .modals
        .menus
        .table
        .as_ref()
        .expect("table menu state");
    assert_eq!(menu.target.table, "users");
    assert!(has_text(&runtime, "Query SELECT *"));
    assert!(has_text(&runtime, "Find usages"));
}

#[test]
fn schema_tree_opens_a_table_on_click() {
    let mut runtime = runtime(connected_app());
    runtime.click("tree-table-conn-app-public-users");
    runtime.frame(0.0);
    assert!(
        runtime.state.model.tabs().iter().any(|tab| matches!(
            &tab.kind,
            cellar_app_core::model::TabKind::Table { target, .. }
                if target.table == "users"
        )),
        "clicking a table opens its tab"
    );
}

#[test]
fn dragging_a_connection_into_a_folder_moves_it() {
    let _drag = drag_guard();
    let mut app = crate::tests::headless();
    app.model = cellar_app_core::model::AppModel::new(vec![
        config("one", "Analytics"),
        config("two", "Billing"),
    ]);
    app.sidebar_layout.items = vec![
        SidebarItem::Connection { id: "one".into() },
        SidebarItem::Folder {
            id: "folder-1".into(),
            name: "Work".into(),
            collapsed: false,
            children: vec!["two".into()],
            color: None,
        },
    ];
    let mut runtime = runtime(app);
    let [x, y, w, h] = rect(&runtime, "connection-one");
    let [fx, fy, fw, fh] = rect(&runtime, "folder-folder-1");
    runtime.pointer_down(x + w / 2.0, y + h / 2.0);
    runtime.pointer_move(x + w / 2.0, y + h / 2.0 + 24.0);
    runtime.frame(0.0);
    runtime.pointer_move(fx + fw / 2.0, fy + fh / 2.0);
    runtime.frame(0.0);
    runtime.pointer_up(fx + fw / 2.0, fy + fh / 2.0);
    runtime.frame(0.0);

    assert_eq!(runtime.state.sidebar_layout.items.len(), 1);
    let SidebarItem::Folder { children, .. } = &runtime.state.sidebar_layout.items[0] else {
        panic!("the only item is the folder");
    };
    assert!(children.contains(&"one".to_string()));
    assert!(children.contains(&"two".to_string()));
}

#[test]
fn sidebar_filter_is_visible_with_a_placeholder_and_clear_button() {
    let mut app = crate::tests::headless();
    app.model = cellar_app_core::model::AppModel::new(vec![config("one", "Analytics")]);
    let runtime = runtime(app);

    // The filter box carries a hairline, not a strong outline: GPUI's row reads
    // as an inset well rather than a bright rectangle.
    let filter = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("sidebar-filter"))
        .expect("filter input");
    assert_eq!(filter.border_color, None, "the input itself draws no box");

    // The field names itself for accessibility and for the placeholder, and it
    // fills the bordered box rather than collapsing to its intrinsic width.
    let field = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("sidebar-filter"))
        .expect("filter input");
    assert_eq!(field.role, "textbox");
    assert!(
        field.rect[2] > runtime.state.theme.palette.px(180.),
        "filter input width {}",
        field.rect[2]
    );
    let named = runtime
        .elements()
        .into_iter()
        .any(|element| element.label.as_deref() == Some("Filter…"));
    assert!(named, "the filter input carries its placeholder name");
    // The empty field advertises the focus shortcut instead of a clear button.
    assert!(has_text(&runtime, "⌘F"), "{:?}", texts(&runtime));
    assert!(runtime.find("sidebar-filter-clear").is_none());

    // Typing shows the clear affordance; pressing it empties the filter.
    let mut runtime = runtime;
    runtime.update(|app: &mut CellarApp, _tx| app.sidebar.filter = rune::TextEdit::new("ana"));
    runtime.frame(0.0);
    assert!(runtime.find("sidebar-filter-clear").is_some());
    runtime.click("sidebar-filter-clear");
    runtime.frame(0.0);
    assert!(runtime.state.sidebar.filter.text.is_empty());
    assert!(runtime.find("sidebar-filter-clear").is_none());
}

#[test]
fn sidebar_tree_reaches_a_table_under_folders() {
    let mut app = crate::tests::headless();
    app.model = cellar_app_core::model::AppModel::new(vec![config("conn", "Epic Prod")]);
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
    app.sidebar_layout.items = vec![SidebarItem::Folder {
        id: "folder-1".into(),
        name: "Work".into(),
        collapsed: false,
        children: vec!["conn".into()],
        color: Some("#4f8ff7".into()),
    }];
    let runtime = runtime(app);
    assert!(runtime.find("tree-table-conn-app-public-users").is_some());
}
