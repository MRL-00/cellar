//! Sidebar and panel UI state: filters, expansion, geometry, notices, history,
//! and the AI drawer's transcript and composer.

use std::collections::{HashMap, HashSet};

use cellar_app_core::domain::schema_visibility::SchemaVisibilityPrefs;
use cellar_app_core::domain::sidebar_drag::SidebarDragKind;
use cellar_core::query::QueryPlan;
use rune::TextEdit;

/// Schema filter, expansion, node focus, and folder rename state of the sidebar.
pub struct SidebarUiState {
    pub filter: TextEdit,
    pub expanded: HashSet<String>,
    pub focused_node: Option<String>,
    /// Inline folder rename draft; `None` when no rename is in progress.
    pub folder_rename: Option<TextEdit>,
    pub folder_rename_id: Option<String>,
    /// `(node id, pointer y)` while a sidebar row is being dragged.
    pub drag: Option<(String, f32)>,
    pub drop_target: Option<String>,
    pub drag_kind: Option<SidebarDragKind>,
    pub schema_visibility: HashMap<String, SchemaVisibilityPrefs>,
    pub show_hidden_schemas: bool,
}

impl SidebarUiState {
    pub fn new() -> Self {
        Self {
            filter: TextEdit::new(""),
            expanded: HashSet::new(),
            focused_node: None,
            folder_rename: None,
            folder_rename_id: None,
            drag: None,
            drop_target: None,
            drag_kind: None,
            schema_visibility: HashMap::new(),
            show_hidden_schemas: false,
        }
    }
}

impl Default for SidebarUiState {
    fn default() -> Self {
        Self::new()
    }
}

/// One captured database notice, already filtered and formatted for display.
#[derive(Clone, Debug)]
pub struct PanelNotice {
    pub severity: cellar_core::query::NoticeSeverity,
    pub message: String,
    pub timestamp: String,
    pub retained: bool,
}

/// One row of the history tab.
#[derive(Clone, Debug)]
pub struct HistoryRow {
    pub id: i64,
    pub connection: String,
    pub database: Option<String>,
    pub sql: String,
    pub duration_ms: i64,
    pub success: bool,
    pub row_count: Option<i64>,
    pub error: Option<String>,
    pub created_at: i64,
}

/// The bottom panel's message, notice, history, plan, and usage tabs.
pub struct BottomPanelUiState {
    pub messages: Vec<String>,
    pub notices: Vec<PanelNotice>,
    pub severity_filter: cellar_app_core::domain::bottom_panel_helpers::MessageFilter,
    pub history: Vec<HistoryRow>,
    pub history_filter: TextEdit,
    pub history_loading: bool,
    pub history_error: Option<String>,
    pub history_generation: u64,
    pub active_plan: Option<QueryPlan>,
    pub plan_mode: cellar_core::query::PlanMode,
    pub plan_loading: bool,
    pub plan_error: Option<String>,
    pub find_usages: Option<FindUsagesState>,
    pub structure_info: Option<String>,
    /// A file drag is hovering the window; the shell shows a drop hint.
    pub pending_file_drop: bool,
}

impl BottomPanelUiState {
    pub fn new() -> Self {
        Self {
            messages: Vec::new(),
            notices: Vec::new(),
            severity_filter: cellar_app_core::domain::bottom_panel_helpers::MessageFilter::All,
            history: Vec::new(),
            history_filter: TextEdit::new(""),
            history_loading: false,
            history_error: None,
            history_generation: 0,
            active_plan: None,
            plan_mode: cellar_core::query::PlanMode::Estimate,
            plan_loading: false,
            plan_error: None,
            find_usages: None,
            structure_info: None,
            pending_file_drop: false,
        }
    }

    pub fn push_message(&mut self, message: impl Into<String>) {
        self.messages.push(message.into());
        if self.messages.len() > 500 {
            self.messages.drain(..100);
        }
    }
}

impl Default for BottomPanelUiState {
    fn default() -> Self {
        Self::new()
    }
}

impl BottomPanelUiState {
    /// The tab the panel opens on. GPUI's `CellarApp::new` sets
    /// `bottom_panel_tab: BottomPanelTab::Results`, so a fresh install never
    /// lands on an empty Plan or History tab.
    pub const DEFAULT_TAB: cellar_app_core::session::BottomPanelTab =
        cellar_app_core::session::BottomPanelTab::Results;
}

/// Result of the last "Find usages" search.
#[derive(Clone, Debug, Default)]
pub struct FindUsagesState {
    pub object_name: String,
    pub column_name: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
    pub results: Vec<cellar_core::schema::UsageReference>,
    pub selected: usize,
}

/// The AI drawer: transcript, composer, model pickers, and context chips.
pub struct AiDrawerUiState {
    pub config: cellar_app_core::domain::ai_config::PersistedAi,
    /// Whether the keychain holds a key for the selected provider.
    pub configured: bool,
    pub messages: Vec<cellar_app_core::domain::ai_message::AiMessage>,
    pub composer: TextEdit,
    pub streaming: bool,
    pub show_context_popover: bool,
    pub provider_dropdown_open: bool,
    pub model_dropdown_open: bool,
    pub models: Vec<cellar_app_core::domain::ai_config::AiModel>,
    pub models_loading: bool,
    pub error: Option<String>,
    pub context_chips: Vec<String>,
    pub context_preview: String,
    /// Digest of the model inputs `context_preview` was built from, so `poll`
    /// only rebuilds the context when the active tab or schema actually moved.
    pub context_signature: Option<u64>,
    pub allow_writes: bool,
    pub generation: u64,
    /// Injection point index while a streamed reply is being appended.
    pub streaming_message: Option<usize>,
}

impl AiDrawerUiState {
    pub fn new() -> Self {
        Self {
            config: cellar_app_core::domain::ai_config::PersistedAi::default(),
            configured: false,
            messages: Vec::new(),
            composer: TextEdit::new(""),
            streaming: false,
            show_context_popover: false,
            provider_dropdown_open: false,
            model_dropdown_open: false,
            models: Vec::new(),
            models_loading: false,
            error: None,
            context_chips: Vec::new(),
            context_preview: String::new(),
            context_signature: None,
            allow_writes: false,
            generation: 0,
            streaming_message: None,
        }
    }

    pub fn clear_transcript(&mut self) {
        self.messages.clear();
        self.streaming = false;
        self.streaming_message = None;
        self.error = None;
        // The context stays: it describes the tab, not the transcript.
    }
}

impl Default for AiDrawerUiState {
    fn default() -> Self {
        Self::new()
    }
}

/// Panel geometry that the shell (not the model) owns.
#[derive(Clone, Copy, Debug)]
pub struct PanelLayout {
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub bottom_panel_open: bool,
    pub bottom_panel_height: f32,
    pub ai_panel_open: bool,
    pub ai_panel_width: f32,
    pub split_ratio: f32,
}

impl PanelLayout {
    pub fn sidebar_ratio(&self, window_width: f32) -> f32 {
        (self.sidebar_width / (window_width - 1.0).max(1.0)).clamp(0.0, 1.0)
    }
}

impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            sidebar_open: true,
            sidebar_width: crate::DEFAULT_SIDEBAR_WIDTH,
            bottom_panel_open: false,
            // GPUI's `CellarApp::new`: 280pt when no saved shell exists, and
            // the panel opens on `BottomPanelTab::Results`.
            bottom_panel_height: 280.0,
            ai_panel_open: false,
            ai_panel_width: 340.0,
            split_ratio: 0.5,
        }
    }
}
