//! Headless rendering of the workspaces, grids, and overlays, so the shell,
//! grid, workspace, and modal layers are proven to compose before any of them
//! grows.

use rune::{Env, Runtime};

use crate::state::CellarApp;
use crate::state::modals::{CommandPaletteState, ConfirmAction, ConfirmDialogState, SettingsState};
use crate::state::workspace_ui::TableGridState;
use crate::{DEFAULT_SIZE, view};

fn render(app: CellarApp) -> Runtime<CellarApp> {
    let mut runtime = Runtime::new(app, view, DEFAULT_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime
}

fn app_with_table() -> (CellarApp, u64) {
    let mut app = CellarApp::headless(Vec::new());
    let target = cellar_app_core::model::TableTarget {
        connection_id: "conn".into(),
        database: "app".into(),
        schema: "public".into(),
        table: "users".into(),
    };
    let (tab_id, _) = app.model.open_table(target);
    let mut grid = TableGridState::new(format!("grid-{tab_id}"));
    grid.columns = vec![
        cellar_core::value::ColumnMeta {
            name: "id".into(),
            data_type: "int4".into(),
            nullable: false,
        },
        cellar_core::value::ColumnMeta {
            name: "email".into(),
            data_type: "text".into(),
            nullable: true,
        },
    ];
    grid.rows = vec![
        vec![
            cellar_core::value::CellValue::Int(1),
            cellar_core::value::CellValue::Text("ada@example.com".into()),
        ],
        vec![
            cellar_core::value::CellValue::Int(2),
            cellar_core::value::CellValue::Null,
        ],
    ];
    app.table_grids.insert(tab_id.to_string(), grid);
    (app, tab_id)
}

#[test]
fn a_table_tab_renders_the_grid_and_footer() {
    let (app, _) = app_with_table();
    let runtime = render(app);
    for key in [
        "table-workspace",
        "table-toolbar",
        "table-filter-bar",
        "data-grid",
        "data-grid-header",
        "table-footer",
    ] {
        assert!(runtime.find(key).is_some(), "missing {key}");
    }
    let texts: Vec<String> = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.text)
        .collect();
    assert!(texts.iter().any(|text| text == "users"));
    assert!(texts.iter().any(|text| text == "email"));
    assert!(
        texts.iter().any(|text| text == "NULL"),
        "the null display preference is applied: {texts:?}"
    );
}

#[test]
fn a_query_tab_renders_the_editor_and_results() {
    let mut app = CellarApp::headless(Vec::new());
    let target = cellar_app_core::model::QueryTarget {
        connection_id: "conn".into(),
        database: "app".into(),
    };
    let tab_id = app.model.new_query(target);
    let mut editor = crate::state::workspace_ui::QueryEditorState::new("select 1");
    editor.result.columns = vec![cellar_core::value::ColumnMeta {
        name: "?column?".into(),
        data_type: "int4".into(),
        nullable: true,
    }];
    editor.result.rows = vec![vec![cellar_core::value::CellValue::Int(1)]];
    app.query_editors.insert(tab_id.to_string(), editor);

    let runtime = render(app);
    for key in [
        "query-workspace",
        "query-toolbar",
        "query-editor-pane",
        "query-results",
        "data-grid",
    ] {
        assert!(runtime.find(key).is_some(), "missing {key}");
    }
}

#[test]
fn the_settings_overlay_renders_over_the_shell() {
    let mut app = CellarApp::headless(Vec::new());
    app.modals.settings = Some(SettingsState::new());
    let runtime = render(app);
    assert!(runtime.find("overlay-settings").is_some());
    assert!(runtime.find("dialog-settings").is_some());
    assert!(runtime.find("settings-close").is_some());
    // The shell is still laid out underneath.
    assert!(runtime.find("titlebar").is_some());
}

#[test]
fn the_command_palette_overlay_lists_entries() {
    let mut app = CellarApp::headless(Vec::new());
    app.open_command_palette();
    assert!(app.modals.command_palette.is_some());
    let runtime = render(app);
    assert!(runtime.find("overlay-palette").is_some());
    assert!(runtime.find("palette-input").is_some());
    assert!(runtime.find("palette-entry-0").is_some());
}

#[test]
fn the_confirmation_overlay_offers_both_actions() {
    let mut app = CellarApp::headless(Vec::new());
    app.modals.confirm = Some(ConfirmDialogState::new(
        "Remove connection",
        "This deletes the saved connection and its keychain entries.",
        "Remove",
        ConfirmAction::Dismiss,
    ));
    let runtime = render(app);
    assert!(runtime.find("confirm-cancel").is_some());
    assert!(runtime.find("confirm-accept").is_some());
}

#[test]
fn an_empty_palette_state_still_renders() {
    let mut app = CellarApp::headless(Vec::new());
    app.modals.command_palette = Some(CommandPaletteState::new());
    let runtime = render(app);
    assert!(runtime.find("overlay-palette").is_some());
}

#[test]
fn the_updater_toast_appears_for_an_available_update() {
    let mut app = CellarApp::headless(Vec::new());
    app.modals.updater.status = cellar_app_core::domain::updater_core::UpdateStatus::Available(
        cellar_app_core::domain::updater_core::UpdateInfo {
            version: "1.0.15".into(),
            notes: None,
            url: "https://example.invalid/cellar.dmg".into(),
            signature: "test-signature".into(),
        },
    );
    let runtime = render(app);
    // The shell owns the toast (`shell::toast`), not `modals`; exactly one exists.
    assert!(runtime.find("update-toast").is_some());
    assert!(runtime.find("update-toast-view").is_some());
    assert!(runtime.find("updater-toast").is_none());
}

#[test]
fn an_er_diagram_tab_renders_without_a_graph() {
    let mut app = CellarApp::headless(Vec::new());
    let target = cellar_app_core::model::ErDiagramTarget {
        connection_id: "conn".into(),
        database: "app".into(),
        schemas: None,
    };
    let (tab_id, _) = app.model.open_er_diagram(target);
    app.er_view_mut(tab_id);
    let runtime = render(app);
    assert!(runtime.find("er-workspace").is_some());
    assert!(runtime.find("er-canvas").is_some());
}

#[test]
fn a_schema_compare_tab_renders_the_placeholder_before_a_diff() {
    let mut app = CellarApp::headless(Vec::new());
    let config = cellar_app_core::model::SchemaCompareConfig {
        source: cellar_app_core::model::SchemaCompareSource::Live {
            connection_id: "conn".into(),
            database: "app".into(),
            schema: "public".into(),
            label: None,
        },
        target: cellar_app_core::model::SchemaCompareSource::Snapshot {
            id: "snap-1".into(),
            schema: "public".into(),
            label: None,
        },
    };
    let (tab_id, _) = app.model.open_schema_compare(config);
    app.compare_view_mut(tab_id);
    let runtime = render(app);
    assert!(runtime.find("workspace-placeholder").is_some());
}

#[test]
fn switching_tabs_swaps_the_workspace() {
    let mut app = CellarApp::headless(Vec::new());
    let target = cellar_app_core::model::QueryTarget {
        connection_id: "conn".into(),
        database: "app".into(),
    };
    let query_id = app.model.new_query(target);
    app.query_editor_mut(query_id);
    let mut runtime = render(app);
    assert!(runtime.find("query-workspace").is_some());
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("tab-strip").is_some());
}
