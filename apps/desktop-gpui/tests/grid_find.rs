//! Find in loaded rows and pointer hits on the painted grid, driven through
//! real window events. What is selected is read back through Copy.
use std::{cell::RefCell, rc::Rc};

use cellar_core::{
    query::{NoticeCapture, QueryResult},
    value::{CellValue, ColumnMeta},
};
use cellar_desktop_gpui::{grid::DataGrid, theme};
use gpui::{
    point, px, size, AppContext as _, Entity, Modifiers, ScrollDelta, ScrollWheelEvent,
    TestAppContext, VisualTestContext,
};

const COLUMNS: usize = 12;

/// Each cell reads `r<row>c<column>`; "Needle" is in rows 3 and 40.
fn result() -> QueryResult {
    QueryResult {
        columns: (0..COLUMNS)
            .map(|column| ColumnMeta {
                name: format!("column_{column}"),
                data_type: "text".into(),
                nullable: true,
            })
            .collect(),
        rows: (0..60)
            .map(|row| {
                (0..COLUMNS)
                    .map(|column| {
                        CellValue::Text(match (row, column) {
                            (3, 2) => "first Needle".into(),
                            (40, 5) => "second needle".into(),
                            _ => format!("r{row}c{column}"),
                        })
                    })
                    .collect()
            })
            .collect(),
        notices: Vec::new(),
        notice_capture: NoticeCapture::unsupported("test"),
        rows_affected: None,
        duration_ms: 0,
        truncated: false,
        total_rows: Some(60),
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<DataGrid>, &mut VisualTestContext) {
    cx.update(gpui_component::init);
    let slot = Rc::new(RefCell::new(None));
    let inner = Rc::clone(&slot);
    let window = cx.add_window(
        move |window, cx: &mut gpui::Context<gpui_component::Root>| {
            let grid = cx.new(|cx| DataGrid::new(result(), cx));
            *inner.borrow_mut() = Some(grid.clone());
            gpui_component::Root::new(grid, window, cx)
        },
    );
    let grid = slot.borrow_mut().take().expect("grid built");
    let cx = VisualTestContext::from_window(*window, cx).into_mut();
    cx.simulate_resize(size(px(600.), px(400.)));
    cx.run_until_parked();
    (grid, cx)
}

fn find(grid: &Entity<DataGrid>, cx: &mut VisualTestContext, query: &str) {
    cx.update(|window, cx| grid.update(cx, |grid, cx| grid.open_find(window, cx)));
    cx.run_until_parked();
    cx.simulate_input(query);
    cx.run_until_parked();
}

/// The selected cell's text; Copy puts the column name on a line above it.
fn copied(cx: &mut VisualTestContext) -> String {
    cx.simulate_keystrokes("secondary-c");
    let text = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .expect("a cell was copied");
    text.lines().last().expect("a cell value").into()
}

#[gpui::test]
fn closing_find_leaves_grid_keys_working_from_the_current_match(cx: &mut TestAppContext) {
    let (grid, cx) = open(cx);
    find(&grid, cx, "NEEDLE");
    cx.simulate_keystrokes("enter escape");
    assert_eq!(copied(cx), "second needle");

    cx.simulate_keystrokes("right");
    assert_eq!(copied(cx), "r40c6");
}

#[gpui::test]
fn stepping_wraps_in_both_directions(cx: &mut TestAppContext) {
    let (grid, cx) = open(cx);
    find(&grid, cx, "needle");
    cx.simulate_keystrokes("enter enter escape");
    assert_eq!(copied(cx), "first Needle");

    find(&grid, cx, "needle");
    cx.simulate_keystrokes("shift-enter escape");
    assert_eq!(copied(cx), "second needle");
}

#[gpui::test]
fn closing_find_without_a_match_keeps_the_selection(cx: &mut TestAppContext) {
    let (grid, cx) = open(cx);
    cx.update(|window, cx| grid.read(cx).focus(window));
    cx.simulate_keystrokes("down right");
    find(&grid, cx, "absent");
    cx.simulate_keystrokes("escape");
    assert_eq!(copied(cx), "r1c1");
}

/// Cells are painted, not elements, so a click has to account for both scroll
/// offsets itself.
#[gpui::test]
fn a_click_after_scrolling_both_ways_selects_the_cell_under_the_pointer(cx: &mut TestAppContext) {
    let (grid, cx) = open(cx);
    let scale = theme::ui_scale();
    let row_height = theme::row_height();
    let widths = cx.update(|_, cx| grid.read(cx).layout().portable().widths);
    let before: f32 = (0..3)
        .map(|column| widths[&format!("column_{column}")])
        .sum();
    let middle = point(px(300.), px(200.));
    for delta in [
        point(px(-before), px(0.)),
        point(px(0.), px(-10. * row_height)),
    ] {
        cx.simulate_event(ScrollWheelEvent {
            position: middle,
            delta: ScrollDelta::Pixels(delta),
            ..Default::default()
        });
        cx.run_until_parked();
    }
    // The first cell right of the frozen gutter, two and a half rows down.
    let target = point(px(36. * scale + 20.), px(26. * scale + 2.5 * row_height));
    cx.simulate_click(target, Modifiers::default());
    assert_eq!(copied(cx), "r12c3");
}
