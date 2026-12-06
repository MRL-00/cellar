//! Grid performance harness: 10,000 rows × 500 columns driven by Rune's
//! headless runtime, scrolled across rows and columns for 240 measured frames
//! after 30 warmup frames.
//!
//! Prints `grid_rows=… grid_columns=… mean_fps=… p95_frame_ms=… PERF_RESULT=PASS|FAIL`
//! so CI can gate on the same line the GPUI client printed.
//!
//! Gate a release build (`cargo build --release --bin cellar-grid-perf`, as
//! `pnpm perf:native:grid` does): an unoptimised build lays out the visible band
//! roughly an order of magnitude slower and is not a frame-rate measurement.

use std::time::Instant;

use cellar_core::{
    query::{NoticeCapture, QueryResult},
    value::{CellValue, ColumnMeta},
};
use cellar_desktop_rune::grid::render_data_grid;
use cellar_desktop_rune::state::CellarApp;
use cellar_desktop_rune::state::workspace_ui::TableGridState;
use rune::{Cx, El, Env, Runtime, col};

const ROWS: usize = 10_000;
const COLUMNS: usize = 500;
const WARMUP_FRAMES: usize = 30;
const MEASURED_FRAMES: usize = 240;
const VIEWPORT: (f32, f32) = (1440.0, 900.0);

fn result() -> QueryResult {
    let columns = (0..COLUMNS)
        .map(|column| ColumnMeta {
            name: format!("column_{}", column + 1),
            data_type: "text".into(),
            nullable: true,
        })
        .collect();
    let row = vec![CellValue::Null; COLUMNS];
    QueryResult {
        columns,
        rows: vec![row; ROWS],
        notices: Vec::new(),
        notice_capture: NoticeCapture::unsupported("performance workload"),
        rows_affected: None,
        duration_ms: 0,
        truncated: false,
        total_rows: Some(ROWS as u64),
    }
}

fn app() -> (CellarApp, u64) {
    let mut app = CellarApp::headless(Vec::new());
    let target = cellar_app_core::model::TableTarget {
        connection_id: "perf".into(),
        database: "perf".into(),
        schema: "public".into(),
        table: "wide".into(),
    };
    let (tab_id, _) = app.model.open_table(target);
    let mut grid = TableGridState::new(format!("grid-{tab_id}"));
    let result = result();
    grid.columns = result.columns.clone();
    grid.rows = result.rows.clone();
    app.table_grids.insert(format!("grid-{tab_id}"), grid);
    (app, tab_id)
}

fn view(app: &CellarApp, _cx: &mut Cx<CellarApp>) -> El {
    let Some(grid) = app.table_grids.values().next() else {
        return col().size(VIEWPORT.0, VIEWPORT.1);
    };
    col()
        .size(VIEWPORT.0, VIEWPORT.1)
        .child(render_data_grid(app, grid))
}

fn main() {
    let (app, _) = app();
    let mut runtime = Runtime::new(app, view, VIEWPORT, Env::new(true, 1.0));
    let mut intervals = Vec::with_capacity(MEASURED_FRAMES);
    let mut frame = 0usize;
    // Warm the tree, fonts, and layout before measuring.
    for _ in 0..WARMUP_FRAMES {
        runtime.frame(1.0 / 60.0);
    }
    while intervals.len() < MEASURED_FRAMES {
        let row = frame.wrapping_mul(37) % ROWS;
        let column = frame.wrapping_mul(13) % COLUMNS;
        let y = (row as f32 * 25.0) % VIEWPORT.1;
        let x = (column as f32 * 170.0) % VIEWPORT.0;
        runtime.wheel_xy(VIEWPORT.0 / 2.0, VIEWPORT.1 / 2.0, -60.0, -40.0);
        runtime.pointer_move(x.max(1.0), y.max(1.0));
        let started = Instant::now();
        runtime.frame(1.0 / 60.0);
        intervals.push(started.elapsed().as_secs_f64() * 1_000.0);
        frame += 1;
    }
    let mean_ms = intervals.iter().sum::<f64>() / intervals.len() as f64;
    let mut sorted = intervals.clone();
    sorted.sort_by(f64::total_cmp);
    let p95_ms = sorted[MEASURED_FRAMES * 95 / 100];
    let fps = if mean_ms > 0.0 {
        1_000.0 / mean_ms
    } else {
        f64::INFINITY
    };
    let passed = fps >= 60.0 && p95_ms <= 20.0;
    println!(
        "grid_rows={ROWS} grid_columns={COLUMNS} mean_fps={fps:.1} p95_frame_ms={p95_ms:.2} PERF_RESULT={}",
        if passed { "PASS" } else { "FAIL" }
    );
}
