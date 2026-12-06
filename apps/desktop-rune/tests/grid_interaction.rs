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

/// One real JSON value, as Postgres `jsonb` returns it.
fn json_result() -> QueryResult {
    QueryResult {
        columns: vec![column("meta", "jsonb")],
        rows: vec![vec![CellValue::Json(serde_json::json!({
            "merges": { "audio": { "file": "01-intro.mp3" } }
        }))]],
        ..sample_result()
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
    // The GPUI 1.0.14 table workspace was the filter bar, the grid, and the
    // footer: no second toolbar above them.
    let runtime = grid_runtime(sample_result());
    for key in [
        "table-workspace",
        "table-filter-bar",
        "table-quick-filter",
        "table-refresh",
        "data-grid",
        "data-grid-header",
        "table-footer",
        "grid-export",
        "grid-prev",
        "grid-next",
        "grid-reload",
    ] {
        assert!(runtime.find(key).is_some(), "missing {key}");
    }
    assert!(
        runtime.find("table-toolbar").is_none(),
        "the duplicated toolbar is gone"
    );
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

/// A grid with enough rows to scroll vertically.
fn tall_result() -> QueryResult {
    let rows = (0..400)
        .map(|index| {
            vec![
                CellValue::Text(format!("row-{index:03}")),
                CellValue::Text(format!("person{index}@cellar.dev")),
                CellValue::Int(index as i64),
            ]
        })
        .collect();
    QueryResult {
        rows,
        ..sample_result()
    }
}

/// Clicks the first element whose text is exactly `label`.
fn click_text(runtime: &mut Runtime<CellarApp>, label: &str) {
    let (x, y) = runtime
        .elements()
        .into_iter()
        .find(|element| element.text.as_deref() == Some(label))
        .map(|element| {
            (
                element.rect[0] + element.rect[2] / 2.0,
                element.rect[1] + element.rect[3] / 2.0,
            )
        })
        .unwrap_or_else(|| panic!("no element reads {label}"));
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
}

#[test]
fn the_gutter_scrolls_with_the_columns_until_columns_are_frozen() {
    // Nothing is frozen by default, so the row-number gutter travels with the
    // grid exactly as GPUI's did.
    let mut runtime = grid_runtime(wide_result());
    let (gutter_x, _) = first_row_gutter(&runtime);
    for _ in 0..3 {
        runtime.wheel_xy(700.0, 200.0, -400.0, 0.0);
        runtime.frame(0.0);
    }
    let gutter_after = runtime.find("row-num-0").map_or(f32::MIN, |rect| rect.0);
    assert!(
        gutter_after < gutter_x,
        "the gutter scrolls with the columns, was {gutter_x} now {gutter_after}"
    );

    // Freezing through the header menu pins the gutter and that column. A fresh
    // runtime starts with the band anchor the previous one left, so scroll back
    // to the left edge before reaching for the first column's header.
    let mut runtime = grid_runtime(wide_result());
    for _ in 0..3 {
        runtime.wheel_xy(700.0, 200.0, 400.0, 0.0);
        runtime.frame(0.0);
    }
    let (x, y) = runtime
        .find("grid-1-header-0")
        .expect("the first column header is mounted");
    runtime.secondary_down(x, y);
    runtime.secondary_up(x, y);
    runtime.frame(0.0);
    runtime.frame(0.0);
    click_text(&mut runtime, "Pin columns through here");
    let (gutter_x, _) = first_row_gutter(&runtime);
    let gutter_header = runtime
        .find("data-grid-gutter-header")
        .expect("the gutter corner is mounted");
    for _ in 0..3 {
        runtime.wheel_xy(700.0, 200.0, -400.0, 0.0);
        runtime.frame(0.0);
    }
    let (after_x, _) = runtime
        .find("row-num-0")
        .expect("the frozen gutter stays mounted");
    assert!(
        (after_x - gutter_x).abs() < 1.0,
        "a frozen gutter stays put, was {gutter_x} now {after_x}"
    );
    let gutter_header_after = runtime
        .find("data-grid-gutter-header")
        .expect("the gutter corner is mounted");
    assert!(
        (gutter_header_after.0 - gutter_header.0).abs() < 1.0,
        "the header's gutter corner is frozen too"
    );
    let mounted = runtime
        .elements()
        .into_iter()
        .filter(|element| {
            element
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("grid-1-cell-") && key.ends_with("-0"))
        })
        .count();
    assert!(
        mounted < 40,
        "a wide grid mounts only the visible column band, mounted {mounted}"
    );
}

/// The drawn rect of the element authored with `key`, when it is mounted.
fn rect_of(runtime: &Runtime<CellarApp>, key: &str) -> Option<[f32; 4]> {
    runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .map(|element| element.rect)
}

#[test]
fn the_header_stays_pinned_and_rows_scroll_vertically() {
    let mut runtime = grid_runtime(tall_result());
    let header = rect_of(&runtime, "data-grid-header").expect("the header is mounted");
    let rows = rect_of(&runtime, "grid-1-rows").expect("the rows are mounted");
    assert!(
        rows[3] > 400.0 * 20.0,
        "a tall grid reserves every row's height, got {}",
        rows[3]
    );
    runtime.wheel_xy(700.0, 400.0, 0.0, -900.0);
    runtime.frame(0.0);
    let header_after = rect_of(&runtime, "data-grid-header").expect("the header is mounted");
    assert!(
        (header_after[1] - header[1]).abs() < 1.0,
        "the header stays stuck to the top of the grid: {:?} -> {:?}",
        header,
        header_after
    );
    let rows_after = rect_of(&runtime, "grid-1-rows").expect("the rows are mounted");
    assert!(
        rows_after[1] < rows[1] - 400.0,
        "the rows scrolled under the stuck header: {:?} -> {:?}",
        rows,
        rows_after
    );
}

#[test]
fn the_footer_export_button_opens_the_format_menu() {
    let mut runtime = grid_runtime(sample_result());
    let (x, y) = runtime
        .find("grid-export")
        .expect("the footer has an export button");
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(0.0);
    for format in ["CSV", "TSV", "JSON", "SQL"] {
        assert!(
            runtime
                .elements()
                .into_iter()
                .any(|element| element.text.as_deref() == Some(format)),
            "the export menu offers {format}"
        );
    }
}

/// A `Compositions`-shaped MSSQL page: 36-character identifiers, a bit, and a
/// JSON-in-`nvarchar` column, exactly as the screenshots compared them.
fn compositions_result() -> QueryResult {
    let uuid = |value: &str| CellValue::Text(value.to_owned());
    QueryResult {
        columns: vec![
            column("Id", "uniqueidentifier"),
            column("ExperienceId", "uniqueidentifier"),
            column("Enabled", "bit"),
            column("JsonData", "nvarchar(max)"),
            column("CreatedAt", "datetime2(7)"),
        ],
        rows: vec![
            vec![
                uuid("41b6fb5f-905e-478f-b25f-01c73d890a07"),
                uuid("7c1f0f38-2d84-4bb2-9a1f-9d2d5b8d1e64"),
                CellValue::Bool(true),
                CellValue::Text(r#"{"merges":{"audio":{"file":"01-intro.mp3"}}}"#.into()),
                uuid("2026-11-02 09:14:22.421"),
            ],
            vec![
                uuid("5f7d6b21-3c9e-4f18-8a4d-7c0b2e9d1f33"),
                uuid("0b1c2d3e-4f50-4161-8273-94a5b6c7d8e9"),
                CellValue::Bool(false),
                CellValue::Text(r#"{"merges":{"audio":{"file":"02-theme.mp3"}}}"#.into()),
                uuid("2026-11-02 10:02:11.733"),
            ],
        ],
        ..sample_result()
    }
}

#[test]
fn columns_are_fitted_to_their_content_before_the_user_touches_them() {
    let runtime = grid_runtime(compositions_result());
    let (id_rect, _) = runtime
        .presented("grid-1-header-0")
        .expect("the id header is mounted");
    let (experience_rect, _) = runtime
        .presented("grid-1-header-1")
        .expect("the experience header is mounted");
    let (enabled_rect, _) = runtime
        .presented("grid-1-header-2")
        .expect("the enabled header is mounted");
    let (id_width, experience_width, enabled_width) =
        (id_rect[2], experience_rect[2], enabled_rect[2]);
    // A 36-character uuid needs ~313 pt at the grid's 13 pt mono face; the old
    // one-size-fits-all 170 pt chopped it after 17 characters.
    assert!(
        id_width > 270. && experience_width > 270.,
        "uuid columns fit their values, got id={id_width} experience={experience_width}"
    );
    assert!(
        enabled_width < id_width,
        "a bit column stays narrow, got {enabled_width}"
    );
    // Short engine types keep the header's type label inside its column.
    let labels = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.text)
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "guid"), "guid label");
    assert!(
        !labels.iter().any(|label| label == "uniqueidentifier"),
        "the header shows the compact type"
    );
}

#[test]
fn only_real_json_values_carry_an_expander_and_it_stays_hidden() {
    // GPUI rendered `nvarchar` JSON as plain text: no syntax colours and no
    // trailing expander on the Compositions page.
    let runtime = grid_runtime(compositions_result());
    assert!(
        runtime.find("grid-1-expand-0-3").is_none(),
        "a text column that holds JSON is plain text, with no expander"
    );

    // A real JSON value keeps its expander mounted but invisible at rest, and
    // reveals it on hover, as GPUI's `group_hover` did.
    let runtime = grid_runtime(json_result());
    let (_, opacity) = runtime
        .presented("grid-1-expand-0-0")
        .expect("the JSON cell keeps its expander mounted");
    assert!(
        opacity < 0.01,
        "the expander is invisible at rest, got {opacity}"
    );
}

#[test]
fn the_filter_bar_and_footer_keep_the_gpui_chrome() {
    let runtime = grid_runtime(compositions_result());
    // The chips row carries the `+ add` chip that opens the inline composer.
    assert!(
        runtime.find("filter-add").is_some(),
        "the add chip is mounted"
    );
    // The footer's export control is icon-only, and there is nothing to review
    // until an edit is staged.
    assert!(runtime.find("grid-export").is_some());
    assert!(
        runtime.find("grid-review").is_none(),
        "no review control while nothing is pending"
    );
    let texts = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.text)
        .collect::<Vec<_>>();
    assert!(
        !texts.iter().any(|text| text == "Export"),
        "the export control is icon-only"
    );
}
