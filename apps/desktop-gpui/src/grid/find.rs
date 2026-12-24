//! Find in loaded rows. Every keystroke searches every loaded cell, through
//! the Blood kernel in `cellar-find`, over an index built in the background.
use std::{
    collections::BTreeMap,
    rc::Rc,
    time::{Duration, Instant},
};

use cellar_core::query::QueryResult;
use cellar_find::{CellIndex, IndexFull};
use gpui::{
    div, prelude::*, AnyElement, Context, Entity, Focusable as _, KeyDownEvent, SharedString,
    Window,
};
use gpui_component::{
    input::{InputEvent, InputState},
    Icon,
};

use super::{row::write_cell, CellPosition, DataGrid};
use crate::theme::{
    self, ui_px, ACCENT, FG, FG_MUTED, FG_SECONDARY, GRID_LINE, PANEL_RAISED, PROD, WARN,
};

type PendingValues = BTreeMap<(usize, usize), Option<String>>;

pub(super) struct FindBar {
    input: Entity<InputState>,
    index: Option<Indexed>,
    building: bool,
    failed: Option<IndexFull>,
    query: Rc<str>,
    matches: Rc<Vec<u32>>,
    current: usize,
    scan: Duration,
}

/// An index and the grid state it was built from.
struct Indexed {
    cells: CellIndex,
    columns: usize,
    revision: u64,
    pending: PendingValues,
}

/// What the painter needs to mark matches.
pub(super) struct Highlights {
    matches: Rc<Vec<u32>>,
    columns: usize,
    pub query: Rc<str>,
    pub current: Option<CellPosition>,
}

impl Highlights {
    pub fn contains(&self, position: CellPosition) -> bool {
        let cell = (position.row * self.columns + position.column) as u32;
        self.matches.binary_search(&cell).is_ok()
    }
}

impl DataGrid {
    /// Opens the find bar, or selects its text when it is already open.
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in loaded rows"));
            cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.search(true, cx);
                }
            })
            .detach();
            self.find = Some(FindBar {
                input,
                index: None,
                building: false,
                failed: None,
                query: "".into(),
                matches: Rc::default(),
                current: 0,
                scan: Duration::ZERO,
            });
        }
        if let Some(find) = &self.find {
            find.input.update(cx, |input, cx| input.focus(window, cx));
            window.dispatch_action(Box::new(gpui_component::input::SelectAll), cx);
        }
        cx.notify();
    }

    /// Leaves the selection on the current match, so keys continue from there.
    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let found = self
            .find
            .take()
            .and_then(|find| find.position(find.current));
        if found.is_some() {
            self.selection = found;
            self.selection_anchor = found;
            self.clear_row_selection();
        }
        window.focus(&self.focus_handle);
        cx.notify();
    }

    pub(super) fn find_has_focus(&self, window: &Window, cx: &gpui::App) -> bool {
        self.find
            .as_ref()
            .is_some_and(|find| find.input.focus_handle(cx).is_focused(window))
    }

    pub(super) fn find_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event.keystroke.key.as_str() {
            "enter" => self.step_match(!event.keystroke.modifiers.shift, cx),
            "escape" => self.close_find(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn highlights(&self) -> Option<Highlights> {
        let find = self.find.as_ref()?;
        let index = find.index.as_ref()?;
        (!find.matches.is_empty()).then(|| Highlights {
            matches: Rc::clone(&find.matches),
            columns: index.columns,
            query: Rc::clone(&find.query),
            current: find.position(find.current),
        })
    }

    /// Rebuilds the index when rows, columns, or pending edits have changed
    /// since it was built. Called on each render while the bar is open.
    pub(super) fn refresh_find(&mut self, pending: &PendingValues, cx: &mut Context<Self>) {
        let revision = self.revision;
        let Some(find) = &mut self.find else {
            return;
        };
        let fresh = find
            .index
            .as_ref()
            .is_some_and(|index| index.revision == revision && index.pending == *pending);
        if fresh || find.building || find.failed.is_some() {
            return;
        }
        find.building = true;
        let result = std::sync::Arc::clone(&self.result);
        let null_display = std::sync::Arc::clone(&self.null_display);
        let pending = pending.clone();
        let build = cx.background_executor().spawn(async move {
            let cells = index_cells(&result, &pending, &null_display)?;
            Ok(Indexed {
                cells,
                columns: result.columns.len(),
                revision,
                pending,
            })
        });
        cx.spawn(async move |this, cx| {
            let built = build.await;
            this.update(cx, |this, cx| {
                let Some(find) = &mut this.find else {
                    return;
                };
                find.building = false;
                match built {
                    Ok(index) => {
                        let first = find.index.replace(index).is_none();
                        this.search(first, cx);
                    }
                    Err(error) => {
                        find.failed = Some(error);
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// Runs the query. `reveal` jumps to the first match at or after the
    /// selected cell; a rebuild after an edit must not move the view.
    fn search(&mut self, reveal: bool, cx: &mut Context<Self>) {
        let from = self.selection.unwrap_or(CellPosition { row: 0, column: 0 });
        let Some(find) = &mut self.find else {
            return;
        };
        let query = find.input.read(cx).value();
        find.query = query.as_ref().into();
        if let Some(index) = &find.index {
            let started = Instant::now();
            let matches = index.cells.find(&query);
            find.scan = started.elapsed();
            let from = (from.row * index.columns + from.column) as u32;
            let next = matches.partition_point(|cell| *cell < from);
            find.current = if next < matches.len() { next } else { 0 };
            find.matches = Rc::new(matches);
            if reveal {
                if let Some(position) = find.position(find.current) {
                    self.scroll_to_cell(position.row, position.column, cx);
                }
            }
        }
        cx.notify();
    }

    fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        let count = find.matches.len();
        if count == 0 {
            return;
        }
        find.current = (find.current + if forward { 1 } else { count - 1 }) % count;
        if let Some(position) = find.position(find.current) {
            self.scroll_to_cell(position.row, position.column, cx);
        }
    }

    pub(super) fn find_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let find = self.find.as_ref()?;
        let (status, color) = find.status();
        Some(
            div()
                .id("grid-find")
                .h(ui_px(30.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(ui_px(6.))
                .pl(ui_px(12.))
                .pr(ui_px(8.))
                .border_t_1()
                .border_color(GRID_LINE)
                .bg(PANEL_RAISED)
                .text_size(ui_px(12.))
                .child(
                    Icon::empty()
                        .path("icons/search.svg")
                        .size(ui_px(12.))
                        .text_color(ACCENT),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(crate::widgets::compact_input(&find.input)),
                )
                .child(div().flex_shrink_0().text_color(color).child(status))
                .child(
                    find_button("find-previous", "icons/chevron-left.svg")
                        .on_click(cx.listener(|this, _, _, cx| this.step_match(false, cx))),
                )
                .child(
                    find_button("find-next", "icons/chevron-right.svg")
                        .on_click(cx.listener(|this, _, _, cx| this.step_match(true, cx))),
                )
                .child(
                    find_button("find-close", "icons/close.svg")
                        .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
                )
                .into_any_element(),
        )
    }
}

impl FindBar {
    fn position(&self, index: usize) -> Option<CellPosition> {
        let columns = self.index.as_ref()?.columns;
        let cell = *self.matches.get(index)? as usize;
        Some(CellPosition {
            row: cell / columns,
            column: cell % columns,
        })
    }

    fn status(&self) -> (SharedString, theme::DynamicColor) {
        if let Some(error) = &self.failed {
            return (format!("Can't search: {error}").into(), PROD);
        }
        if self.query.is_empty() {
            return ("".into(), FG_MUTED);
        }
        if self.index.is_none() {
            return ("Indexing…".into(), FG_MUTED);
        }
        if self.matches.is_empty() {
            return ("No matches".into(), WARN);
        }
        let micros = self.scan.as_micros();
        let scan = if micros < 1_000 {
            format!("{micros} µs")
        } else {
            format!("{:.1} ms", micros as f64 / 1_000.)
        };
        let label = format!("{} of {} · {scan}", self.current + 1, self.matches.len());
        (label.into(), FG_SECONDARY)
    }
}

/// Joins what each cell shows, pending edits included, row by row.
fn index_cells(
    result: &QueryResult,
    pending: &PendingValues,
    null_display: &str,
) -> Result<CellIndex, IndexFull> {
    let mut index = CellIndex::default();
    let mut text = String::new();
    for (row, values) in result.rows.iter().enumerate() {
        for (column, value) in values.iter().enumerate() {
            match pending.get(&(row, column)) {
                Some(edit) => index.push(edit.as_deref().unwrap_or(null_display))?,
                None => {
                    text.clear();
                    write_cell(&mut text, value, null_display);
                    index.push(&text)?;
                }
            }
        }
    }
    Ok(index)
}

fn find_button(id: &'static str, icon: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(ui_px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(ui_px(4.))
        .cursor_pointer()
        .text_color(FG_MUTED)
        .hover(|style| style.bg(theme::row_hover()).text_color(FG))
        .child(Icon::empty().path(icon).size(ui_px(11.)))
}
