//! Every modal, overlay, context menu, and toast the shell can show.
//!
//! These are plain state machines: each struct records what the user has typed
//! and which step the dialog is on. Rendering lives in [`crate::modals`] and the
//! commands that drive them in [`crate::state`] and [`crate::runtime_bridge`].

mod connection;
mod dialogs;
mod palette;

pub use connection::*;
pub use dialogs::*;
pub use palette::*;

use std::collections::{HashMap, HashSet, VecDeque};

use cellar_app_core::domain::ai_config::{AiModel, PersistedAi};
use cellar_app_core::domain::settings_search::SettingsCategory;
use cellar_app_core::domain::setup_transfer::{ExportSetup, ImportDecision, ImportPlan};
use cellar_app_core::domain::sidebar_layout::SidebarItem;
use cellar_app_core::domain::updater_core::{UpdateInfo, UpdateStatus};
use cellar_core::driver::{
    ConnectionConfig, Engine, EnvTag, SshAuthMethod, SshHostConfig, SslMode,
};
use cellar_core::error::SshHostKey;
use cellar_core::query::{PlanMode, TableFilterClause, TableSortClause};
use cellar_diff::{TableChangeRequest, TableCommitPreview};
use cellar_runtime::csv_import::{ImportConfig, ParsedCsv};
use cellar_runtime::query_templates::QueryTemplate;
use rune::TextEdit;

use crate::state::workspace_ui::BottomPanelUiState;

// The dialog stack
// ---------------------------------------------------------------------------------------------

/// Which modal currently owns the window, in dismissal priority order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    SaveTemplate,
    PresetDraft,
    FolderRename,
    ContextMenu,
    SchemaVisibility,
    SchemaCompareDialog,
    SetupTransfer,
    Confirm,
    Settings,
    CommandPalette,
    ConnectionEditor,
    ConnectionImport,
    CsvImport,
    CommitReview,
}

/// Every open dialog and its state.
#[derive(Default)]
pub struct ModalState {
    pub connection_editor: Option<ConnectionEditorState>,
    pub connection_import: Option<ConnectionImportState>,
    pub command_palette: Option<CommandPaletteState>,
    pub settings: Option<SettingsState>,
    pub commit_review: Option<CommitReviewState>,
    pub csv_import: Option<CsvImportState>,
    pub schema_compare: Option<SchemaCompareDialogState>,
    pub schema_visibility: Option<SchemaVisibilityDialogState>,
    pub setup_transfer: Option<SetupTransferState>,
    pub confirm: Option<ConfirmDialogState>,
    pub save_template: Option<SaveTemplateState>,
    pub menus: ContextMenus,
    pub ssh_trust: SshTrustQueue,
    pub updater: UpdaterToastState,
    pub ai_config: PersistedAi,
    pub ai_models: Vec<AiModel>,
    /// Deferred connection errors, shown one at a time behind the confirm dialog.
    pub pending_connection_errors: VecDeque<(String, String)>,
    pub sidebar_items: Vec<SidebarItem>,
    pub bottom: BottomPanelUiState,
}

impl ModalState {
    /// The dialogs that are open, highest dismissal priority first.
    pub fn open_dialogs(&self) -> Vec<Dialog> {
        let mut open = Vec::new();
        if self.save_template.is_some() {
            open.push(Dialog::SaveTemplate);
        }
        if self.menus.any_open() {
            open.push(Dialog::ContextMenu);
        }
        if self.schema_visibility.is_some() {
            open.push(Dialog::SchemaVisibility);
        }
        if self.schema_compare.is_some() {
            open.push(Dialog::SchemaCompareDialog);
        }
        if self.setup_transfer.is_some() {
            open.push(Dialog::SetupTransfer);
        }
        if self.confirm.is_some() {
            open.push(Dialog::Confirm);
        }
        if self.settings.is_some() {
            open.push(Dialog::Settings);
        }
        if self.command_palette.is_some() {
            open.push(Dialog::CommandPalette);
        }
        if self.connection_editor.is_some() {
            open.push(Dialog::ConnectionEditor);
        }
        if self.connection_import.is_some() {
            open.push(Dialog::ConnectionImport);
        }
        if self.csv_import.is_some() {
            open.push(Dialog::CsvImport);
        }
        if self.commit_review.is_some() {
            open.push(Dialog::CommitReview);
        }
        open
    }

    pub fn any_open(&self) -> bool {
        !self.open_dialogs().is_empty()
    }

    /// Queue a connection error to show after the current dialog closes.
    pub fn defer_connection_error(
        &mut self,
        connection_id: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.pending_connection_errors
            .push_back((connection_id.into(), message.into()));
    }
}

/// Escalating acknowledgement count for destructive/PROD statements.
pub fn required_confirmations(production: bool, destructive: bool) -> u8 {
    let mut required = 0;
    if production {
        required += 1;
    }
    if destructive {
        required += 1;
    }
    required
}

/// The statements a commit applies, as filters for the review's diff list.
pub fn commit_filter_summary(
    request: &TableChangeRequest,
) -> (usize, usize, usize, HashSet<String>) {
    let mut updates = 0;
    let mut inserts = 0;
    let mut deletes = 0;
    let mut columns = HashSet::new();
    for change in &request.changes {
        match change {
            cellar_diff::RowChange::Update { edits, .. } => {
                updates += 1;
                columns.extend(edits.iter().map(|assignment| assignment.column.clone()));
            }
            cellar_diff::RowChange::Insert { values, .. }
            | cellar_diff::RowChange::Upsert { values, .. } => {
                inserts += 1;
                columns.extend(values.iter().map(|assignment| assignment.column.clone()));
            }
            cellar_diff::RowChange::Delete { .. } => deletes += 1,
        }
    }
    (updates, inserts, deletes, columns)
}

/// Existing filters/sorts for a table, as the preset bar shows them.
pub fn filter_state(
    filters: Vec<TableFilterClause>,
    sort: Option<TableSortClause>,
    quick_filter: String,
    quick_column: Option<usize>,
) -> cellar_app_core::domain::table_helpers::TableFilterState {
    cellar_app_core::domain::table_helpers::TableFilterState {
        filters,
        sort,
        quick_filter,
        quick_column,
    }
}

/// Key the sidebar uses for a saved schema-visibility choice.
pub fn schema_visibility_key(connection_id: &str, database: &str) -> String {
    cellar_app_core::domain::schema_visibility::schema_visibility_key(connection_id, database)
}

/// Which bottom tab a palette entry should reveal.
pub fn palette_plan_mode(mode: PlanMode) -> &'static str {
    match mode {
        PlanMode::Estimate => "Estimate",
        PlanMode::Analyze => "Analyze",
    }
}

/// Lookup helper so UI code does not need the `HashMap` import.
pub fn editor_for(
    editors: &HashMap<String, crate::state::workspace_ui::QueryEditorState>,
    tab_id: u64,
) -> Option<&crate::state::workspace_ui::QueryEditorState> {
    editors.get(&crate::state::workspace_ui::tab_key(tab_id))
}
