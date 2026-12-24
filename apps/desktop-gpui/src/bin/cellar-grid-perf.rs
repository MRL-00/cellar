//! Times the production grid's CPU frame: element build, layout, and paint into
//! GPUI's scene. `Window::draw` is timed directly, so display refresh rate and
//! GPU speed do not affect the result. Allocation counts are machine-independent.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    borrow::Cow,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

use cellar_core::{
    query::{NoticeCapture, QueryResult, QueryResultPage},
    value::{CellValue, ColumnMeta, Row},
};
use cellar_desktop_gpui::grid::DataGrid;
use gpui::{
    px, size, App, AppContext, Application, Bounds, Context, Entity, IntoElement, Keystroke,
    Render, Window, WindowBounds, WindowOptions,
};

const ROWS: usize = 10_000;
const PAGE_ROWS: usize = 250;
const WARMUP_FRAMES: usize = 60;
const MEASURED_FRAMES: usize = 600;
/// One frame at 120 Hz. The grid must leave most of it to the rest of the app.
const P99_BUDGET_MS: f64 = 1_000. / 120.;

struct CountingAllocator;
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

// SAFETY: every call is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[derive(Clone, Copy)]
struct Scenario {
    name: &'static str,
    columns: usize,
    rich: bool,
    rows_per_frame: usize,
    columns_per_frame: usize,
}

const SCENARIOS: [Scenario; 4] = [
    Scenario {
        name: "scroll_rows",
        columns: 24,
        rich: false,
        rows_per_frame: 3,
        columns_per_frame: 0,
    },
    Scenario {
        name: "jump_wide_500_columns",
        columns: 500,
        rich: false,
        rows_per_frame: 37,
        columns_per_frame: 13,
    },
    Scenario {
        name: "scroll_rows_with_json",
        columns: 24,
        rich: true,
        rows_per_frame: 3,
        columns_per_frame: 0,
    },
    Scenario {
        name: "move_selection",
        columns: 24,
        rich: false,
        rows_per_frame: 0,
        columns_per_frame: 1,
    },
];

struct GridPerf {
    grid: Entity<DataGrid>,
}

impl Render for GridPerf {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.grid.clone()
    }
}

fn columns(count: usize, rich: bool) -> Vec<ColumnMeta> {
    (0..count)
        .map(|index| {
            let (name, data_type) = match index % 8 {
                0 => ("id", "int8"),
                1 => ("customer", "text"),
                2 => ("email", "text"),
                3 => ("total", "numeric"),
                4 => ("active", "bool"),
                5 => ("created_at", "timestamptz"),
                6 if rich => ("payload", "jsonb"),
                6 => ("status", "text"),
                _ => ("notes", "text"),
            };
            ColumnMeta {
                name: format!("{name}_{index}"),
                data_type: data_type.into(),
                nullable: true,
            }
        })
        .collect()
}

fn row(row: usize, columns: usize, rich: bool) -> Row {
    let base = chrono::DateTime::from_timestamp(1_760_000_000, 0).expect("valid timestamp");
    (0..columns)
        .map(|column| {
            let seed = row.wrapping_mul(2_654_435_761).wrapping_add(column * 97);
            match column % 8 {
                0 => CellValue::Int((row * columns + column) as i64),
                1 => CellValue::Text(format!("Customer {}", seed % 90_000)),
                2 => CellValue::Text(format!("user{}@example.co.nz", seed % 70_000)),
                3 => CellValue::Numeric(format!("{}.{:02}", seed % 100_000, seed % 100)),
                4 => CellValue::Bool(seed % 3 == 0),
                5 => CellValue::TimestampTz(base + chrono::Duration::seconds((seed % 9_000_000) as i64)),
                6 if rich => CellValue::Json(serde_json::json!({
                    "sku": seed % 5_000, "tags": ["new", "sale"], "ok": true
                })),
                6 => CellValue::Text(["paid", "pending", "refunded"][seed % 3].into()),
                _ if seed % 4 == 0 => CellValue::Null,
                _ => CellValue::Text(format!(
                    "Order {} left at the front desk, signed for by the duty manager after a second attempt",
                    seed % 100_000
                )),
            }
        })
        .collect()
}

fn result(scenario: Scenario) -> QueryResult {
    QueryResult {
        columns: columns(scenario.columns, scenario.rich),
        rows: (0..ROWS)
            .map(|index| row(index, scenario.columns, scenario.rich))
            .collect(),
        notices: Vec::new(),
        notice_capture: NoticeCapture::unsupported("performance workload"),
        rows_affected: None,
        duration_ms: 0,
        truncated: false,
        total_rows: Some(ROWS as u64),
    }
}

fn percentile(sorted: &[f64], percent: usize) -> f64 {
    sorted[(sorted.len() * percent / 100).min(sorted.len() - 1)]
}

fn measure(scenario: Scenario, window: &mut Window, root: &Entity<GridPerf>, cx: &mut App) -> bool {
    let grid = cx.new(|cx| DataGrid::new(result(scenario), cx));
    show(&grid, root, cx);
    let mut frames = Vec::with_capacity(MEASURED_FRAMES);
    let mut allocations = 0;
    for frame in 0..WARMUP_FRAMES + MEASURED_FRAMES {
        let target_row = 20 + frame * scenario.rows_per_frame % (ROWS - 40);
        let target_column = frame * scenario.columns_per_frame % scenario.columns.min(500);
        let before = ALLOCATIONS.load(Ordering::Relaxed);
        let started = Instant::now();
        grid.update(cx, |grid, cx| {
            grid.scroll_to_cell(target_row, target_column, cx)
        });
        window.draw(cx).clear();
        let elapsed = started.elapsed().as_secs_f64() * 1_000.;
        if frame >= WARMUP_FRAMES {
            frames.push(elapsed);
            allocations += ALLOCATIONS.load(Ordering::Relaxed) - before;
        }
    }
    frames.sort_by(f64::total_cmp);
    let mean = frames.iter().sum::<f64>() / frames.len() as f64;
    let p99 = percentile(&frames, 99);
    println!(
        "scenario={} rows={ROWS} columns={} mean_ms={mean:.3} p50_ms={:.3} p99_ms={p99:.3} allocations_per_frame={}",
        scenario.name,
        scenario.columns,
        percentile(&frames, 50),
        allocations / MEASURED_FRAMES as u64,
    );
    p99 <= P99_BUDGET_MS
}

/// Time the UI thread spends taking in a 10,000-row result, page by page, with
/// a frame drawn after each page as it is in the app.
fn measure_stream(window: &mut Window, root: &Entity<GridPerf>, cx: &mut App) {
    let mut samples = Vec::new();
    for _ in 0..7 {
        let mut pages = (0..ROWS / PAGE_ROWS)
            .map(|page| QueryResultPage {
                columns: columns(24, true),
                rows: (0..PAGE_ROWS)
                    .map(|index| row(page * PAGE_ROWS + index, 24, true))
                    .collect(),
                offset: (page * PAGE_ROWS) as u64,
            })
            .collect::<Vec<_>>()
            .into_iter();
        let first = pages.next().expect("at least one page");
        let started = Instant::now();
        let grid = cx.new(|cx| DataGrid::from_page(first, cx));
        show(&grid, root, cx);
        window.draw(cx).clear();
        for page in pages {
            grid.update(cx, |grid, cx| grid.append_page(page, cx))
                .expect("pages arrive in order");
            window.draw(cx).clear();
        }
        samples.push(started.elapsed().as_secs_f64() * 1_000.);
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "scenario=stream_result rows={ROWS} columns=24 p50_ms={:.3}",
        percentile(&samples, 50)
    );
}

/// Copies one selected cell with the keyboard shortcut.
fn measure_copy(window: &mut Window, root: &Entity<GridPerf>, cx: &mut App) {
    let grid = cx.new(|cx| DataGrid::new(result(SCENARIOS[0]), cx));
    show(&grid, root, cx);
    grid.update(cx, |grid, cx| {
        grid.focus(window);
        grid.scroll_to_cell(5, 1, cx);
    });
    window.draw(cx).clear();
    let shortcut = if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    };
    let keystroke = Keystroke::parse(shortcut).expect("valid shortcut");
    let mut samples = Vec::new();
    for _ in 0..21 {
        let started = Instant::now();
        window.dispatch_keystroke(keystroke.clone(), cx);
        samples.push(started.elapsed().as_secs_f64() * 1_000.);
    }
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert!(
        copied.is_some_and(|text| text.contains("Customer")),
        "the shortcut must copy the selected cell"
    );
    samples.sort_by(f64::total_cmp);
    println!(
        "scenario=copy_one_cell rows={ROWS} columns=24 p50_ms={:.3}",
        percentile(&samples, 50)
    );
}

fn show(grid: &Entity<DataGrid>, root: &Entity<GridPerf>, cx: &mut App) {
    root.update(cx, |root, cx| {
        root.grid = grid.clone();
        cx.notify();
    });
}

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.text_system()
            .add_fonts(vec![Cow::Borrowed(include_bytes!(
                "../../assets/fonts/jetbrains-mono/jetbrains-mono-latin-wght-normal.woff2"
            ))])
            .expect("load the grid font");
        gpui_component::init(cx);
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        cx.open_window(
            WindowOptions {
                focus: true,
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                let grid = cx.new(|cx| DataGrid::new(result(SCENARIOS[0]), cx));
                let root = cx.new(|_| GridPerf { grid });
                let measured = root.clone();
                window.on_next_frame(move |window, cx| {
                    let mut passed = true;
                    for scenario in SCENARIOS {
                        passed &= measure(scenario, window, &measured, cx);
                    }
                    measure_stream(window, &measured, cx);
                    measure_copy(window, &measured, cx);
                    println!("PERF_RESULT={}", if passed { "PASS" } else { "FAIL" });
                    cx.quit();
                });
                root
            },
        )
        .expect("open grid performance window");
        cx.activate(true);
    });
}
