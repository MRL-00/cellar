//! Grid interaction tests driven through Rune's headless runtime: selecting rows
//! with the pointer, copying with the platform shortcut, auto-fitting columns,
//! and scrolling a wide grid sideways.

use cellar_core::{
    query::{NoticeCapture, QueryResult},
    value::{CellValue, ColumnMeta},
};
use cellar_desktop_rune::grid::{fit_all_columns, render_table_workspace};
use cellar_desktop_rune::state::CellarApp;
use cellar_desktop_rune::state::workspace_ui::TableGridState;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, PhysicalInput, Runtime};

fn column(name: &str, data_type: &str) -> ColumnMeta {
    ColumnMeta {
        name: name.into(),
        data_type: data_type.into(),
        nullable: true,
    }
}

fn sample_result() -> QueryResult {
    QueryResult {
        columns: vec![
            column("mssite", "nvarchar(64)"),
            column("Email", "nvarchar(128)"),
            column("Phone", "nvarchar(32)"),
        ],
        rows: vec![
            vec![
                CellValue::Text("2f0c0fc6-9a7c-4f3b-9d10-6d0a1f3e8b21".into()),
                CellValue::Text("jack@epiczone.me".into()),
                CellValue::Null,
            ],
            vec![
                CellValue::Text("8dfada7c-6bf2-4d5e-9f13-22b7c9e0a441".into()),
                CellValue::Text("thegtand@gmail.co.nz".into()),
                CellValue::Text("+6495614222".into()),
            ],
        ],
        notices: Vec::new(),
        notice_capture: NoticeCapture::unsupported("test"),
        rows_affected: None,
        duration_ms: 0,
        truncated: false,
        total_rows: None,
    }
}

fn wide_result() -> QueryResult {
    let names = (0..40)
        .map(|index| format!("c{index:02}"))
        .collect::<Vec<_>>();
    QueryResult {
        columns: names.iter().map(|name| column(name, "text")).collect(),
        rows: vec![
            names
                .iter()
                .map(|name| CellValue::Text(format!("{name}-value")))
                .collect(),
        ],
        ..sample_result()
    }
}

fn app_with(result: QueryResult, key: &str) -> (CellarApp, u64) {
    let mut app = CellarApp::headless(Vec::new());
    let target = cellar_app_core::model::TableTarget {
        connection_id: "conn".into(),
        database: "app".into(),
        schema: "public".into(),
        table: "people".into(),
    };
    let (tab_id, _) = app.model.open_table(target);
    let mut grid = TableGridState::new(key);
    grid.columns = result.columns.clone();
    grid.rows = result.rows.clone();
    app.table_grids.insert(key.to_owned(), grid);
    (app, tab_id)
}

fn table_view(app: &CellarApp, cx: &mut Cx<CellarApp>) -> El {
    let mut layer = Vec::new();
    let body = render_table_workspace(app, "grid-1", cx, &mut layer);
    rune_kit::root(body, layer).w_full().h_full()
}

fn grid_runtime(result: QueryResult) -> Runtime<CellarApp> {
    let (app, _) = app_with(result, "grid-1");
    let mut runtime = Runtime::new(app, table_view, (1200.0, 720.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime
}

fn secondary(character: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(character),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    }
}

fn copied(runtime: &Runtime<CellarApp>) -> String {
    runtime
        .copy_request
        .as_ref()
        .map(|write| write.content().text().to_owned())
        .unwrap_or_default()
}

fn first_row_gutter(runtime: &Runtime<CellarApp>) -> (f32, f32) {
    runtime
        .find("row-num-0")
        .expect("the first row's gutter cell is mounted")
}

#[test]
fn selecting_a_row_and_pressing_the_copy_shortcut_writes_json() {
    let mut runtime = grid_runtime(sample_result());
    let (x, y) = first_row_gutter(&runtime);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    runtime.key(secondary('c'));
    runtime.frame(0.0);

    let text = copied(&runtime);
    let rows: serde_json::Value = serde_json::from_str(&text).expect("clipboard holds JSON");
    let rows = rows.as_array().expect("JSON array of rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["mssite"], "2f0c0fc6-9a7c-4f3b-9d10-6d0a1f3e8b21");
    assert_eq!(rows[0]["Email"], "jack@epiczone.me");
    assert!(rows[0]["Phone"].is_null());
}

#[test]
fn a_second_gutter_click_extends_the_json_selection() {
    let mut runtime = grid_runtime(sample_result());
    let first = first_row_gutter(&runtime);
    let second = (first.0, first.1 + 25.0);
    runtime.pointer_down(first.0, first.1);
    runtime.pointer_up(first.0, first.1);
    runtime.frame(0.0);
    runtime.pointer_down(second.0, second.1);
    runtime.pointer_up(second.0, second.1);
    runtime.frame(0.0);
    runtime.key(secondary('c'));
    runtime.frame(0.0);
    let rows: serde_json::Value =
        serde_json::from_str(&copied(&runtime)).expect("clipboard holds JSON");
    assert_eq!(rows.as_array().expect("rows").len(), 1);

    // Shift-click extends the range, so both rows are copied.
    runtime.pointer_down(first.0, first.1);
    runtime.pointer_up(first.0, first.1);
    runtime.frame(0.0);
    runtime.physical_input(PhysicalInput::Modifiers(Mods {
        shift: true,
        ..Mods::default()
    }));
    runtime.pointer_down(second.0, second.1);
    runtime.pointer_up(second.0, second.1);
    runtime.frame(0.0);
    runtime.physical_input(PhysicalInput::Modifiers(Mods::default()));
    runtime.key(secondary('c'));
    runtime.frame(0.0);
    let rows: serde_json::Value =
        serde_json::from_str(&copied(&runtime)).expect("clipboard holds JSON");
    assert_eq!(rows.as_array().expect("rows").len(), 2);
}

#[test]
fn the_row_menu_copy_action_copies_the_selection() {
    let mut runtime = grid_runtime(sample_result());
    let (x, y) = first_row_gutter(&runtime);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    // A secondary press opens the row menu; its first item copies the row.
    runtime.secondary_down(x, y);
    runtime.secondary_up(x, y);
    runtime.frame(0.0);
    runtime.frame(0.0);
    let copy_item = runtime
        .elements()
        .into_iter()
        .find(|element| {
            element
                .text
                .as_deref()
                .is_some_and(|text| text.starts_with("Copy row as JSON"))
        })
        .map(|element| {
            (
                element.rect[0] + element.rect[2] / 2.0,
                element.rect[1] + element.rect[3] / 2.0,
            )
        })
        .expect("the row menu offers a JSON copy");
    runtime.pointer_down(copy_item.0, copy_item.1);
    runtime.pointer_up(copy_item.0, copy_item.1);
    runtime.frame(0.0);
    let rows: serde_json::Value =
        serde_json::from_str(&copied(&runtime)).expect("clipboard holds JSON");
    assert_eq!(rows.as_array().expect("rows").len(), 1);
}

#[test]
fn the_workspace_chrome_wraps_the_grid() {
    let runtime = grid_runtime(sample_result());
    for key in [
        "table-workspace",
        "table-toolbar",
        "table-filter-bar",
        "table-quick-filter",
        "table-refresh",
        "data-grid",
        "data-grid-header",
        "table-footer",
        "grid-prev",
        "grid-next",
        "grid-reload",
    ] {
        assert!(runtime.find(key).is_some(), "missing {key}");
    }
}

#[test]
fn a_fresh_grid_fits_columns_to_their_values() {
    let (mut app, _) = app_with(sample_result(), "grid-1");
    fit_all_columns(&mut app, "grid-1");
    let grid = app
        .table_grids
        .get("grid-1")
        .expect("the grid is registered");
    let mssite = grid.table.column_width("c0").unwrap_or_default();
    let email = grid.table.column_width("c1").unwrap_or_default();
    assert!(
        mssite > email,
        "expected the uuid column to be widest, got mssite={mssite} email={email}"
    );
    assert!(
        email > 150.0,
        "expected the email column to fit its values, got {email}"
    );
}

#[test]
fn a_clicked_cell_copies_tsv_with_a_header() {
    let mut runtime = grid_runtime(sample_result());
    let (x, y) = runtime
        .find("grid-1-cell-0-0")
        .expect("the first cell is mounted");
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    runtime.key(secondary('c'));
    runtime.frame(0.0);

    assert_eq!(
        copied(&runtime),
        "mssite\r\n2f0c0fc6-9a7c-4f3b-9d10-6d0a1f3e8b21"
    );
}

/// Scrolls sideways at `x`, then reports which column a click at a fixed point
/// copies, which identifies the horizontal scroll position.
fn column_after_scroll(runtime: &mut Runtime<CellarApp>, second_x: f32) -> String {
    let row_y = first_row_gutter(runtime).1;
    for x in [200.0, second_x] {
        runtime.wheel_xy(x, row_y, -300.0, 0.0);
        runtime.frame(0.0);
    }
    runtime.pointer_down(200.0, row_y);
    runtime.pointer_up(200.0, row_y);
    runtime.frame(0.0);
    runtime.key(secondary('c'));
    runtime.frame(0.0);
    copied(runtime)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn a_wide_grid_scrolls_columns_wherever_the_pointer_is() {
    let mut runtime = grid_runtime(wide_result());
    let near_left = column_after_scroll(&mut runtime, 200.0);
    let mut runtime = grid_runtime(wide_result());
    let near_right = column_after_scroll(&mut runtime, 1100.0);
    assert_ne!(
        near_left, "c00",
        "the wheel did not scroll the grid sideways"
    );
    assert_eq!(
        near_right, near_left,
        "the wheel catcher moved with the content"
    );
}
