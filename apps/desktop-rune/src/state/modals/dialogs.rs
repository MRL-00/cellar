//! Commit review, imports, setup transfer, confirmations, save template,
//! context menus, and the updater toast.

use super::*;

// ---------------------------------------------------------------------------------------------
// Commit review and CSV import
// ---------------------------------------------------------------------------------------------

pub struct CommitReviewState {
    pub tab_id: u64,
    pub connection_id: String,
    pub request: TableChangeRequest,
    pub preview: Option<TableCommitPreview>,
    pub import: bool,
    pub committing: bool,
    pub error: Option<String>,
}

impl CommitReviewState {
    pub fn new(
        tab_id: u64,
        connection_id: impl Into<String>,
        request: TableChangeRequest,
        import: bool,
    ) -> Self {
        Self {
            tab_id,
            connection_id: connection_id.into(),
            request,
            preview: None,
            import,
            committing: false,
            error: None,
        }
    }

    pub fn statement_count(&self) -> u32 {
        self.preview
            .as_ref()
            .map_or(0, |preview| preview.statement_count)
    }
}

pub struct CsvImportState {
    pub tab_id: u64,
    pub target: cellar_app_core::model::TableTarget,
    pub path: Option<std::path::PathBuf>,
    pub csv: Option<ParsedCsv>,
    pub config: Option<ImportConfig>,
    pub loading: bool,
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// Schema compare and visibility dialogs
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareSide {
    Source,
    Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareSourceKind {
    Live,
    Snapshot,
}

pub struct CompareSourceDraft {
    pub kind: CompareSourceKind,
    pub connection_id: Option<String>,
    pub database: String,
    pub schema: String,
    pub snapshot_id: TextEdit,
}

impl CompareSourceDraft {
    pub fn live() -> Self {
        Self {
            kind: CompareSourceKind::Live,
            connection_id: None,
            database: String::new(),
            schema: String::new(),
            snapshot_id: TextEdit::new(""),
        }
    }

    pub fn snapshot() -> Self {
        Self {
            kind: CompareSourceKind::Snapshot,
            connection_id: None,
            database: String::new(),
            schema: String::new(),
            snapshot_id: TextEdit::new(""),
        }
    }
}

pub struct SchemaCompareDialogState {
    pub source: CompareSourceDraft,
    pub target: CompareSourceDraft,
    pub side: CompareSide,
    pub wrap: bool,
    pub busy: bool,
    pub error: Option<String>,
    /// Last successful action, so a capture can confirm itself.
    pub message: Option<String>,
}

impl SchemaCompareDialogState {
    pub fn new() -> Self {
        Self {
            source: CompareSourceDraft::live(),
            target: CompareSourceDraft::snapshot(),
            side: CompareSide::Source,
            wrap: true,
            busy: false,
            error: None,
            message: None,
        }
    }

    pub fn draft_mut(&mut self, side: CompareSide) -> &mut CompareSourceDraft {
        match side {
            CompareSide::Source => &mut self.source,
            CompareSide::Target => &mut self.target,
        }
    }
}

impl Default for SchemaCompareDialogState {
    fn default() -> Self {
        Self::new()
    }
}

pub struct SchemaVisibilityDialogState {
    pub connection_id: String,
    pub database: String,
    pub hidden: HashSet<String>,
    pub show_hidden: bool,
    pub search: TextEdit,
}

impl SchemaVisibilityDialogState {
    pub fn new(
        connection_id: impl Into<String>,
        database: impl Into<String>,
        hidden: HashSet<String>,
        show_hidden: bool,
    ) -> Self {
        Self {
            connection_id: connection_id.into(),
            database: database.into(),
            hidden,
            show_hidden,
            search: TextEdit::new(""),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Setup transfer (export / import of settings, connections, layouts)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupTransferMode {
    Export,
    Import,
}

pub struct SetupTransferState {
    pub mode: SetupTransferMode,
    pub export: ExportSetup,
    pub plan: Option<ImportPlan>,
    pub message: Option<Result<String, String>>,
    pub busy: bool,
}

impl SetupTransferState {
    pub fn export() -> Self {
        Self {
            mode: SetupTransferMode::Export,
            export: ExportSetup::default(),
            plan: None,
            message: None,
            busy: false,
        }
    }

    pub fn import() -> Self {
        Self {
            mode: SetupTransferMode::Import,
            export: ExportSetup::default(),
            plan: None,
            message: None,
            busy: false,
        }
    }

    pub fn connection_decision(&self, id: &str) -> Option<ImportDecision> {
        self.plan.as_ref().and_then(|plan| {
            plan.connections
                .iter()
                .find(|item| item.incoming.id == id)
                .map(|item| item.decision)
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Confirmation dialog
// ---------------------------------------------------------------------------------------------

/// What confirming a dialog does once the user accepts.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum ConfirmAction {
    Dismiss,
    RemoveConnection(String),
    Reconnect(String),
    TrustSsh(SshTrustPrompt),
    Analyze(u64),
    RunQuery(u64),
    ExecuteCommit,
    ApplyMigration(u64),
    DiscardPendingEdits(u64),
}

pub struct ConfirmDialogState {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub cancel_label: String,
    pub danger: bool,
    pub action: ConfirmAction,
    /// Focus starts on Cancel so a bare Return can never confirm.
    pub cancel_focused: bool,
}

impl ConfirmDialogState {
    pub fn new(
        title: impl Into<String>,
        message: impl Into<String>,
        confirm_label: impl Into<String>,
        action: ConfirmAction,
    ) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            confirm_label: confirm_label.into(),
            cancel_label: "Cancel".into(),
            danger: false,
            action,
            cancel_focused: true,
        }
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }
}

// ---------------------------------------------------------------------------------------------
// Save template
// ---------------------------------------------------------------------------------------------

pub struct SaveTemplateState {
    pub sql: String,
    pub name: TextEdit,
    pub description: TextEdit,
    pub saving: bool,
    pub error: Option<String>,
}

impl SaveTemplateState {
    pub fn new(sql: impl Into<String>) -> Self {
        Self {
            sql: sql.into(),
            name: TextEdit::new(""),
            description: TextEdit::new(""),
            saving: false,
            error: None,
        }
    }

    pub fn to_template(&self) -> Option<QueryTemplate> {
        let name = self.name.text.trim();
        (!name.is_empty()).then(|| QueryTemplate {
            name: name.to_owned(),
            description: self.description.text.trim().to_owned(),
            sql: self.sql.clone(),
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Context menus and dropdowns
// ---------------------------------------------------------------------------------------------

pub struct ConnectionMenuState {
    pub connection_id: String,
    pub x: f32,
    pub y: f32,
    pub show_folders: bool,
}

pub struct TableMenuState {
    pub target: cellar_app_core::model::TableTarget,
    pub x: f32,
    pub y: f32,
}

pub struct SchemaMenuState {
    pub connection_id: String,
    pub database: String,
    pub schema: Option<String>,
    pub x: f32,
    pub y: f32,
}

pub struct TabMenuState {
    pub tab_id: u64,
    pub x: f32,
    pub y: f32,
}

pub struct FolderMenuState {
    pub folder_id: String,
    pub x: f32,
    pub y: f32,
}

pub struct QueryDatabaseMenuState {
    pub tab_id: u64,
    pub x: f32,
    pub y: f32,
}

pub struct ColumnMenuState {
    pub tab_id: u64,
    pub column: usize,
    pub x: f32,
    pub y: f32,
}

pub struct PresetMenuState {
    pub tab_id: u64,
    pub x: f32,
    pub y: f32,
}

pub struct SidebarActionsMenuState {
    pub x: f32,
    pub y: f32,
}

/// Every pointer-anchored menu the shell can have open at once.
#[derive(Default)]
pub struct ContextMenus {
    pub connection: Option<ConnectionMenuState>,
    pub table: Option<TableMenuState>,
    pub schema: Option<SchemaMenuState>,
    pub tab: Option<TabMenuState>,
    pub folder: Option<FolderMenuState>,
    pub query_database: Option<QueryDatabaseMenuState>,
    pub filter_column: Option<ColumnMenuState>,
    pub sort_column: Option<ColumnMenuState>,
    pub quick_column: Option<ColumnMenuState>,
    pub preset: Option<PresetMenuState>,
    pub sidebar_actions: Option<SidebarActionsMenuState>,
}

impl ContextMenus {
    pub fn any_open(&self) -> bool {
        self.connection.is_some()
            || self.table.is_some()
            || self.schema.is_some()
            || self.tab.is_some()
            || self.folder.is_some()
            || self.query_database.is_some()
            || self.filter_column.is_some()
            || self.sort_column.is_some()
            || self.quick_column.is_some()
            || self.preset.is_some()
            || self.sidebar_actions.is_some()
    }

    /// Closes everything; true when something was actually open.
    pub fn dismiss(&mut self) -> bool {
        let open = self.any_open();
        self.connection = None;
        self.table = None;
        self.schema = None;
        self.tab = None;
        self.folder = None;
        self.query_database = None;
        self.filter_column = None;
        self.sort_column = None;
        self.quick_column = None;
        self.preset = None;
        self.sidebar_actions = None;
        open
    }
}

// ---------------------------------------------------------------------------------------------
// Updater toast
// ---------------------------------------------------------------------------------------------

pub struct UpdaterToastState {
    pub status: UpdateStatus,
    pub last_checked: Option<String>,
    pub dismissed_version: Option<String>,
    pub installing: bool,
}

impl UpdaterToastState {
    pub fn new() -> Self {
        Self {
            status: UpdateStatus::Idle,
            last_checked: None,
            dismissed_version: None,
            installing: false,
        }
    }

    pub fn available(&self) -> Option<&UpdateInfo> {
        match &self.status {
            UpdateStatus::Available(update) => Some(update),
            _ => None,
        }
    }

    pub fn visible(&self) -> bool {
        self.status.shows_toast(self.dismissed_version.as_deref())
            || matches!(
                self.status,
                UpdateStatus::Downloading(_) | UpdateStatus::Installing
            )
    }
}

impl Default for UpdaterToastState {
    fn default() -> Self {
        Self::new()
    }
}
