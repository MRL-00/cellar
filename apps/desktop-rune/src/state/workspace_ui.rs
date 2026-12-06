//! Per-tab and per-panel Rune UI state.
//!
//! Everything here is *view* state: the authoritative domain state (tabs,
//! schemas, connection status, pending edits) lives in
//! [`cellar_app_core::model::AppModel`] and the grid model in
//! [`cellar_app_core::grid::editing::EditableGrid`]. These structs hold the
//! Rune widgets' retained state — `TextEdit`s, `TableState`s, popover targets —
//! keyed by stable tab or panel identity so a view rebuild never loses a caret.

use std::collections::{BTreeSet, HashMap, HashSet};

use cellar_app_core::domain::er_layout::ErViewState;
use cellar_app_core::domain::query_params::ParamKind;
use cellar_app_core::domain::sql_completion::CompletionItem;
use cellar_app_core::domain::table_helpers::FilterPreset;
use cellar_app_core::grid::editing::EditableGrid;
use cellar_app_core::grid::layout::GridLayout;
use cellar_app_core::grid::selection_helpers::{CellPosition, CellRange};
use cellar_core::er::ErGraph;
use cellar_core::query::{
    QueryResult, QueryResultSummary, TableFilterClause, TableFilterOperator, TableSortClause,
};
use cellar_core::value::{ColumnMeta, Row};
use cellar_schema_diff::SchemaComparison;
use rune::TextEdit;
use rune_kit::TableState;
use rune_kit::diff::DiffState;

/// Tab ids are `u64` in the domain model; Rune keys are strings.
pub fn tab_key(id: u64) -> String {
    id.to_string()
}

/// One armed quick-filter deadline: when it applies and for which text.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickFilterDeadline {
    /// Frame-clock seconds at which the filter applies.
    pub due: f64,
    /// The text the deadline was armed for. A newer keystroke re-arms it.
    pub text: String,
}

/// The grid, filter bar, and popovers of one table tab.
pub struct TableGridState {
    /// Retained Rune table: sort indicator, widths, hidden columns, selection.
    pub table: TableState,
    /// Only tables with primary-key metadata get an editable model.
    pub grid: Option<EditableGrid>,
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Row>,
    pub layout: Option<GridLayout>,
    pub summary: Option<QueryResultSummary>,

    /// The one mounted inline cell editor and where it lives.
    pub inline_edit: Option<TextEdit>,
    pub editing_cell: Option<CellPosition>,
    pub focused_cell: Option<CellPosition>,
    pub selection: Option<CellRange>,
    pub selected_rows: BTreeSet<usize>,

    /// `⌘F` quick filter: free text narrowed by `quick_filter_column`.
    pub quick_filter: TextEdit,
    pub quick_filter_column: usize,
    pub quick_filter_pending: bool,
    /// The quick-filter text the loaded page was browsed with, so the debounce
    /// in [`crate::state::quick_filter`] never reissues an unchanged filter.
    pub quick_filter_applied: String,
    /// The pending debounced quick-filter apply, if one is armed.
    pub quick_filter_due: Option<QuickFilterDeadline>,

    /// Structured filter composer draft.
    pub filter_value: TextEdit,
    pub filter_column: usize,
    pub filter_operator: TableFilterOperator,
    pub filter_composing: bool,
    pub filters: Vec<TableFilterClause>,
    pub sort: Option<TableSortClause>,

    /// Saved filter presets for this table, shared with the sidebar key space.
    pub presets: Vec<FilterPreset>,
    pub preset_draft_name: Option<TextEdit>,

    /// Active cell popovers, keyed by the cell they point at.
    pub rich_popover: Option<CellPosition>,
    pub date_popover: Option<CellPosition>,
    pub date_draft: Option<String>,
    pub foreign_key_popover: Option<CellPosition>,
    pub foreign_key_options: Vec<(String, String)>,
    pub foreign_key_selected: usize,

    /// Dropdown triggers currently open in the toolbar.
    pub sort_menu_open: bool,
    pub filter_menu_open: bool,
    pub filter_column_menu_open: bool,
    pub sort_column_menu_open: bool,
    pub preset_menu_open: bool,
    pub quick_column_menu_open: bool,

    pub loading: bool,
    pub error: Option<String>,

    /// The widths this state fitted from the loaded content, by column index,
    /// holding the width it wrote. A stored width that no longer matches was
    /// chosen by the user (a header drag or `fit_column`) and is never
    /// overwritten.
    content_widths: HashMap<usize, f32>,
}

impl TableGridState {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            table: TableState::new().key(key),
            grid: None,
            columns: Vec::new(),
            rows: Vec::new(),
            layout: None,
            summary: None,
            inline_edit: None,
            editing_cell: None,
            focused_cell: None,
            selection: None,
            selected_rows: BTreeSet::new(),
            quick_filter: TextEdit::new(""),
            quick_filter_column: 0,
            quick_filter_pending: false,
            quick_filter_applied: String::new(),
            quick_filter_due: None,
            filter_value: TextEdit::new(""),
            filter_column: 0,
            filter_operator: TableFilterOperator::Equals,
            filter_composing: false,
            filters: Vec::new(),
            sort: None,
            presets: Vec::new(),
            preset_draft_name: None,
            rich_popover: None,
            date_popover: None,
            date_draft: None,
            foreign_key_popover: None,
            foreign_key_options: Vec::new(),
            foreign_key_selected: 0,
            sort_menu_open: false,
            filter_menu_open: false,
            filter_column_menu_open: false,
            sort_column_menu_open: false,
            preset_menu_open: false,
            quick_column_menu_open: false,
            loading: false,
            error: None,
            content_widths: HashMap::new(),
        }
    }

    /// Install a freshly loaded page and rebuild the editable model.
    pub fn load(&mut self, result: &QueryResult) {
        self.columns = result.columns.clone();
        self.rows = result.rows.clone();
        self.quick_filter_due = None;
        if let Some(grid) = self.grid.as_mut() {
            // Pending edits survive a paging reload only through an explicit commit.
            grid.clear();
        }
        // A freshly loaded page sizes its columns to the content it actually
        // holds, exactly like a fresh GPUI grid.
        self.fit_content_widths();
    }

    /// Append a streamed page, keeping the first page's column metadata.
    pub fn append(&mut self, columns: &[ColumnMeta], rows: &[Row]) {
        if self.columns.is_empty() {
            self.columns = columns.to_vec();
        }
        self.rows.extend_from_slice(rows);
        // Untouched columns keep tracking their content as pages arrive, the
        // way GPUI refits automatic columns; user widths stay put.
        self.fit_content_widths();
    }

    /// Fit every column to its header, its type, and the longest sampled value,
    /// with GPUI's `MIN_COLUMN_WIDTH..=MAX_COLUMN_WIDTH` bounds.
    ///
    /// Columns the user resized (a header drag or `fit_column`) keep the width
    /// they chose: the state remembers the width it wrote itself, so a stored
    /// width that no longer matches is the user's. Returns whether any width
    /// changed, which is what the grid's layout cache keys off.
    pub fn fit_content_widths(&mut self) -> bool {
        if self.columns.is_empty() {
            return false;
        }
        let widths = cellar_app_core::grid::widths::fitted_column_widths(&self.columns, &self.rows);
        let mut changed = false;
        for (index, width) in widths.into_iter().enumerate() {
            let id = grid_column_id(index);
            let stored = self.table.column_width(&id);
            let fitted = self.content_widths.get(&index).copied();
            // A width we did not write, or wrote and have since been
            // overridden on, is the user's: leave it alone.
            if let Some(stored) = stored
                && !fitted.is_some_and(|fitted| (fitted - stored).abs() < 0.5)
            {
                self.content_widths.remove(&index);
                continue;
            }
            if stored.is_none_or(|stored| (stored - width).abs() >= 0.5) {
                self.table.set_column_width(id, width);
                changed = true;
            }
            self.content_widths.insert(index, width);
        }
        self.content_widths
            .retain(|index, _| *index < self.columns.len());
        changed
    }

    /// The grid's current rows, as the diff builder, exports, and cell
    /// formatters take them.
    ///
    /// Exports render from this, so the summary's truncation flag, affected-row
    /// count, and total row count must survive a page load: a bounded export of
    /// a truncated page has to say so.
    pub fn to_result(&self) -> QueryResult {
        QueryResult {
            columns: self.columns.clone(),
            rows: self.rows.clone(),
            notices: Vec::new(),
            notice_capture: cellar_core::query::NoticeCapture::unsupported(
                "not captured for retained grid state",
            ),
            rows_affected: self
                .summary
                .as_ref()
                .and_then(|summary| summary.rows_affected),
            duration_ms: self
                .summary
                .as_ref()
                .map_or(0, |summary| summary.duration_ms),
            truncated: self
                .summary
                .as_ref()
                .is_some_and(|summary| summary.truncated),
            total_rows: self.summary.as_ref().and_then(|summary| summary.total_rows),
        }
    }

    pub fn clear(&mut self) {
        self.columns.clear();
        self.rows.clear();
        self.summary = None;
        self.quick_filter_due = None;
        self.inline_edit = None;
        self.editing_cell = None;
        self.focused_cell = None;
        self.selection = None;
        self.selected_rows.clear();
        self.content_widths.clear();
        if let Some(grid) = self.grid.as_mut() {
            grid.clear();
        }
    }
}

/// Stable column ids for [`rune_kit::TableState`], matching
/// `grid::util::column_id`: the index, not the name, because a query result's
/// column names may repeat.
fn grid_column_id(column: usize) -> String {
    format!("c{column}")
}

/// One parameter input in the query parameter strip.
pub struct QueryParameterInput {
    pub name: String,
    pub placeholder: String,
    pub ordinal: u32,
    pub column_hint: Option<String>,
    pub kind: ParamKind,
    pub value: TextEdit,
}

/// The SQL editor, result grid, and completion popup of one query tab.
pub struct QueryEditorState {
    pub sql: TextEdit,
    pub result: TableGridState,
    pub wrap: bool,
    pub line_numbers: bool,

    pub completions: Vec<CompletionItem>,
    pub completion_index: usize,
    pub completion_open: bool,
    pub completion_start: usize,

    pub parameters: Vec<QueryParameterInput>,
    pub parameter_error: Option<String>,

    /// Destructive / PROD confirmation arming: the SQL text and how many of
    /// the required acknowledgements it has collected.
    pub confirm_sql: Option<String>,
    pub confirm_count: u8,
    pub confirm_required: u8,
    pub confirm_reason: Option<String>,

    /// First line of the last error, for the editor gutter diagnostic.
    pub error_line: Option<usize>,
    pub error_message: Option<String>,

    /// Handle for the in-flight statement, so `⌘.` can cancel it.
    pub cancel_token: Option<String>,
    pub running: bool,
    /// Bumped for every run so late pages from a cancelled query are dropped.
    pub generation: u64,
}

impl QueryEditorState {
    pub fn new(sql: impl Into<String>) -> Self {
        Self {
            sql: TextEdit::new(sql),
            result: TableGridState::new("query-results"),
            wrap: false,
            line_numbers: true,
            completions: Vec::new(),
            completion_index: 0,
            completion_open: false,
            completion_start: 0,
            parameters: Vec::new(),
            parameter_error: None,
            confirm_sql: None,
            confirm_count: 0,
            confirm_required: 0,
            confirm_reason: None,
            error_line: None,
            error_message: None,
            cancel_token: None,
            running: false,
            generation: 0,
        }
    }

    /// The SQL as the user typed it.
    pub fn sql_text(&self) -> &str {
        &self.sql.text
    }

    pub fn clear_diagnostics(&mut self) {
        self.error_line = None;
        self.error_message = None;
    }
}

/// One node of the ER canvas after layout.
pub struct ErNodeBox {
    pub id: String,
    pub schema: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub columns: Vec<String>,
    pub primary_key: Vec<String>,
}

/// One connector between two ER nodes.
pub struct ErEdgeLine {
    pub id: String,
    pub from: (f32, f32),
    pub to: (f32, f32),
}

/// The canvas, pan/zoom, and node selection of one ER diagram tab.
pub struct ErDiagramUiState {
    pub view: ErViewState,
    pub graph: Option<ErGraph>,
    pub nodes: Vec<ErNodeBox>,
    pub edges: Vec<ErEdgeLine>,
    pub dragging: Option<String>,
    pub schema_filter: TextEdit,
    pub error: Option<String>,
}

impl ErDiagramUiState {
    pub fn new() -> Self {
        Self {
            view: ErViewState::default(),
            graph: None,
            nodes: Vec::new(),
            edges: Vec::new(),
            dragging: None,
            schema_filter: TextEdit::new(""),
            error: None,
        }
    }

    pub fn clear(&mut self) {
        self.graph = None;
        self.nodes.clear();
        self.edges.clear();
        self.dragging = None;
        self.error = None;
    }
}

impl Default for ErDiagramUiState {
    fn default() -> Self {
        Self::new()
    }
}

/// Which side of the comparison a row belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompareCategory {
    #[default]
    All,
    Tables,
    Views,
    Columns,
    Indexes,
    Constraints,
}

impl CompareCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Tables => "Tables",
            Self::Views => "Views",
            Self::Columns => "Columns",
            Self::Indexes => "Indexes",
            Self::Constraints => "Constraints",
        }
    }

    pub const ALL: [CompareCategory; 6] = [
        CompareCategory::All,
        CompareCategory::Tables,
        CompareCategory::Views,
        CompareCategory::Columns,
        CompareCategory::Indexes,
        CompareCategory::Constraints,
    ];
}

/// The diff list, migration editor, and apply gate of one compare tab.
pub struct SchemaCompareUiState {
    pub comparison: Option<SchemaComparison>,
    pub diff: Option<DiffState>,
    pub migration_sql: TextEdit,
    pub category: CompareCategory,
    pub selected_item: Option<String>,
    pub selected_statements: HashSet<String>,
    pub expanded: HashSet<String>,
    pub show_unchanged: bool,
    pub wrap: bool,
    pub applying: bool,
    pub confirming: bool,
    pub message: Option<Result<String, String>>,
}

impl SchemaCompareUiState {
    pub fn new() -> Self {
        Self {
            comparison: None,
            diff: None,
            migration_sql: TextEdit::new(""),
            category: CompareCategory::All,
            selected_item: None,
            selected_statements: HashSet::new(),
            expanded: HashSet::new(),
            show_unchanged: false,
            wrap: true,
            applying: false,
            confirming: false,
            message: None,
        }
    }

    pub fn clear(&mut self) {
        self.comparison = None;
        self.diff = None;
        self.migration_sql = TextEdit::new("");
        self.selected_item = None;
        self.selected_statements.clear();
        self.expanded.clear();
        self.applying = false;
        self.confirming = false;
        self.message = None;
    }
}

impl Default for SchemaCompareUiState {
    fn default() -> Self {
        Self::new()
    }
}

// Panel and sidebar state lives in `panels.rs`; re-exported so callers keep one path.
pub use crate::state::panels::{
    AiDrawerUiState, BottomPanelUiState, FindUsagesState, HistoryRow, PanelLayout, PanelNotice,
    SidebarUiState,
};
