//! Application state: the single owner of the domain model, the retained Rune
//! widget state, and the async event bridge.
//!
//! The shell never talks to a driver directly. It mutates [`CellarApp`], which
//! hands work to [`crate::runtime_bridge`]; completions arrive back through the
//! `std::sync::mpsc` channel drained by [`crate::runtime_bridge::poll`].

pub mod ai_context_ui;
pub mod commands;
pub mod metadata;
pub mod modals;
pub mod palette;
pub mod panels;
pub mod quick_filter;
pub mod session;
pub mod workspace_ui;

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use cellar_app_core::domain::schema_visibility::SchemaVisibilityPrefs;
use cellar_app_core::domain::sidebar_layout::SidebarLayout;
use cellar_app_core::domain::table_helpers::FilterPreset;
use cellar_app_core::grid::layout::GridLayout;
use cellar_app_core::model::{AppModel, TabKind, TableTarget};
use cellar_app_core::preferences::{Preferences, Theme};
use cellar_app_core::session::BottomPanelTab;
use cellar_core::driver::{ConnectionConfig, EnvTag};
use cellar_runtime::ConnectionRegistry;
use cellar_runtime::history::HistoryStore;
use rune::Waker;

pub use crate::runtime_bridge::AppEvent;
use crate::theme::CellarTheme;

use self::modals::{Dialog, ModalState};
use self::workspace_ui::{
    AiDrawerUiState, BottomPanelUiState, ErDiagramUiState, PanelLayout, QueryEditorState,
    SchemaCompareUiState, SidebarUiState, TableGridState, tab_key,
};

/// The bottom panel tab, re-exported so palette actions do not depend on
/// `cellar-app-core` paths.
pub type BottomPanelTabChoice = BottomPanelTab;

/// How many closed tabs the reopen stack keeps, oldest evicted first.
pub const MAX_CLOSED_TABS: usize = 20;

/// Everything the desktop app owns.
pub struct CellarApp {
    // ---- domain ----
    pub model: AppModel,
    pub preferences: Preferences,
    pub theme: CellarTheme,
    pub sidebar_layout: SidebarLayout,
    pub schema_visibility: HashMap<String, SchemaVisibilityPrefs>,
    pub filter_presets: HashMap<String, Vec<FilterPreset>>,
    pub table_layouts: HashMap<String, GridLayout>,

    // ---- runtime ----
    pub runtime: Arc<tokio::runtime::Runtime>,
    pub registry: Arc<ConnectionRegistry>,
    pub history: Option<Arc<HistoryStore>>,
    pub driver_infos: HashMap<String, cellar_core::driver::DriverInfo>,

    // ---- async bridge ----
    pub event_tx: Sender<AppEvent>,
    pub event_rx: Receiver<AppEvent>,
    pub waker: Option<Waker>,

    // ---- shell ----
    pub panels: PanelLayout,
    pub bottom_panel_tab: BottomPanelTab,
    pub sidebar: SidebarUiState,
    pub bottom: BottomPanelUiState,
    pub ai: AiDrawerUiState,
    pub modals: ModalState,
    /// Tabs closed this session, most recently closed last, capped at
    /// [`MAX_CLOSED_TABS`]. `⌘⇧T` pops the back of the stack.
    pub closed_tabs: Vec<cellar_app_core::model::WorkspaceTab>,

    // ---- per-tab Rune state, keyed by `tab_key(id)` ----
    pub table_grids: HashMap<String, TableGridState>,
    pub query_editors: HashMap<String, QueryEditorState>,
    pub er_views: HashMap<String, ErDiagramUiState>,
    pub compare_views: HashMap<String, SchemaCompareUiState>,
    /// Saved query templates, loaded once at boot.
    pub query_templates: Vec<cellar_runtime::query_templates::QueryTemplate>,

    /// Window size in points, recorded by the view for session saves.
    pub window_size: Cell<(f32, f32)>,
    /// OS appearance as the last view saw it; `poll` folds it into `theme`.
    system_dark: Cell<Option<bool>>,
    /// Resolved appearance the current `theme` was built for.
    theme_dark: bool,
}

impl CellarApp {
    /// Builds the app from already-loaded parts. Async work starts when the
    /// caller asks for it; nothing here touches the disk or the network.
    pub fn new(
        connections: Vec<ConnectionConfig>,
        registry: Arc<ConnectionRegistry>,
        runtime: Arc<tokio::runtime::Runtime>,
        preferences: Preferences,
        sidebar_layout: SidebarLayout,
    ) -> Self {
        let (event_tx, event_rx) = mpsc::channel();
        let panels = panels_for(&sidebar_layout);
        // GPUI opens the bottom panel on Results, whether or not a shell layout
        // was restored; `restore_session` may still move it from there.
        let bottom_panel_tab = BottomPanelUiState::DEFAULT_TAB;
        let theme = theme_for(&preferences, preferences.theme == Theme::Dark);
        let mut app = Self {
            model: AppModel::new(connections),
            theme_dark: theme.dark,
            theme,
            preferences: preferences.sanitized(),
            sidebar_layout,
            schema_visibility: HashMap::new(),
            filter_presets: HashMap::new(),
            table_layouts: HashMap::new(),
            runtime,
            registry,
            history: None,
            driver_infos: HashMap::new(),
            event_tx,
            event_rx,
            waker: None,
            panels,
            bottom_panel_tab,
            sidebar: SidebarUiState::new(),
            bottom: BottomPanelUiState::new(),
            ai: AiDrawerUiState::new(),
            modals: ModalState::default(),
            closed_tabs: Vec::new(),
            table_grids: HashMap::new(),
            query_editors: HashMap::new(),
            er_views: HashMap::new(),
            compare_views: HashMap::new(),
            query_templates: Vec::new(),
            window_size: Cell::new(crate::DEFAULT_SIZE),
            system_dark: Cell::new(None),
        };
        app.theme_dark = app.theme.dark;
        app
    }

    /// `AppSpec::init`: loads the registry, preferences, sidebar layout, and
    /// session from disk on a dedicated runtime.
    pub fn boot() -> Self {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_name("cellar-worker")
                .build()
                .expect("Cellar worker runtime"),
        );
        let (registry, connections, preferences, sidebar_layout, history) =
            runtime.block_on(async {
                let registry = ConnectionRegistry::load().await;
                let connections = registry.list().await;
                let preferences = Preferences::load_legacy().await.sanitized();
                let sidebar_layout = SidebarLayout::load(&connections).await;
                let history = HistoryStore::load().await.ok().map(Arc::new);
                (registry, connections, preferences, sidebar_layout, history)
            });
        // A `~/.cellar/preferences.json` written by a native build is more
        // explicit than the WebKit local-storage migration, but the session
        // still wins: it is the newest write and `restore_session` applies it.
        let preferences = load_preferences_file().unwrap_or(preferences);
        let mut app = Self::new(
            connections,
            Arc::new(registry),
            Arc::clone(&runtime),
            preferences,
            sidebar_layout,
        );
        app.history = history;
        app.ai.config = cellar_app_core::domain::ai_config::PersistedAi::load();
        app.restore_session();
        app.ai.allow_writes = app.ai.config.allow_writes;
        // Ask the keychain, seed a default model, and start discovery: without
        // this the drawer renders `no model` until the user sends a prompt.
        app.initialize_ai();
        // Schema context and the structure summary follow the restored tabs.
        app.reload_ai_context();
        app.sync_structure_info();
        app
    }

    /// A deterministic app for headless tests: no disk reads, no async work.
    pub fn headless(connections: Vec<ConnectionConfig>) -> Self {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("headless runtime"),
        );
        let registry = Arc::new(runtime.block_on(async { ConnectionRegistry::load().await }));
        Self::new(
            connections,
            registry,
            runtime,
            Preferences::default(),
            SidebarLayout::default(),
        )
    }

    /// A deterministic app for offscreen snapshots: nothing is read from disk and
    /// nothing is spawned, so a `--snap` run cannot block on the keychain, a
    /// locked history database, or a saved connection.
    pub fn in_memory(connections: Vec<ConnectionConfig>) -> Self {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("snapshot runtime"),
        );
        Self::new(
            connections,
            Arc::new(ConnectionRegistry::in_memory()),
            runtime,
            Preferences::default(),
            SidebarLayout::default(),
        )
    }

    // -----------------------------------------------------------------------------------------
    // Async bridge plumbing
    // -----------------------------------------------------------------------------------------

    /// Rune hands the waker to `AppSpec::setup`.
    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// Wake the UI loop; safe to call from any thread that owns a clone.
    pub fn wake(&self) {
        if let Some(waker) = &self.waker {
            waker();
        }
    }

    /// Enqueue one completion and wake the loop. Enqueueing *before* waking is
    /// what makes a single wake cover every queued event.
    pub fn publish(&self, event: AppEvent) {
        if self.event_tx.send(event).is_ok() {
            self.wake();
        }
    }

    /// Snapshot of the sender/waker pair for a Tokio task.
    pub fn bridge(&self) -> crate::runtime_bridge::Bridge {
        crate::runtime_bridge::Bridge {
            tx: self.event_tx.clone(),
            waker: self.waker.clone(),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Appearance
    // -----------------------------------------------------------------------------------------

    /// Records the OS appearance the view observed this frame.
    pub fn note_system_dark(&self, dark: bool) {
        self.system_dark.set(Some(dark));
    }

    /// Rebuilds `theme` when the effective appearance changed. Called from
    /// `poll`, which has `&mut self`; the view has already recorded the value.
    pub fn sync_appearance(&mut self) -> bool {
        let dark = match self.preferences.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::System => self.system_dark.get().unwrap_or(self.theme_dark),
        };
        if dark == self.theme_dark {
            return false;
        }
        self.theme = theme_for(&self.preferences, dark);
        self.theme_dark = dark;
        true
    }

    /// Rebuild the theme from preferences (accent, density, font size, mono).
    pub fn refresh_theme(&mut self) -> bool {
        let dark = match self.preferences.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::System => self.system_dark.get().unwrap_or(self.theme_dark),
        };
        let theme = theme_for(&self.preferences, dark);
        let changed = theme.dark != self.theme.dark
            || theme.palette.accent != self.theme.palette.accent
            || (theme.palette.ui_scale - self.theme.palette.ui_scale).abs() > f32::EPSILON;
        self.theme = theme;
        self.theme_dark = dark;
        changed
    }

    // -----------------------------------------------------------------------------------------
    // Panel layout
    // -----------------------------------------------------------------------------------------

    pub fn window_width(&self) -> f32 {
        self.window_size.get().0
    }

    pub fn note_window_size(&self, size: (f32, f32)) {
        if size.0 > 0.0 && size.1 > 0.0 {
            self.window_size.set(size);
        }
    }

    pub fn toggle_sidebar(&mut self) -> bool {
        self.panels.sidebar_open = !self.panels.sidebar_open;
        self.panels.sidebar_open
    }

    pub fn toggle_bottom_panel(&mut self) -> bool {
        self.panels.bottom_panel_open = !self.panels.bottom_panel_open;
        self.panels.bottom_panel_open
    }

    pub fn reveal_bottom_panel(&mut self, open: bool, tab: BottomPanelTab) {
        self.panels.bottom_panel_open = open;
        self.bottom_panel_tab = tab;
    }

    pub fn toggle_ai_panel(&mut self) -> bool {
        self.panels.ai_panel_open = !self.panels.ai_panel_open;
        if self.panels.ai_panel_open {
            // Opening the drawer is the moment the schema context must be
            // right; discovery may also have never run (no boot-time key).
            self.reload_ai_context();
            self.ensure_ai_models();
        }
        self.panels.ai_panel_open
    }

    // -----------------------------------------------------------------------------------------
    // Tabs
    // -----------------------------------------------------------------------------------------

    pub fn active_tab_id(&self) -> Option<u64> {
        self.model.active_tab().map(|tab| tab.id)
    }

    pub fn active_table_target(&self) -> Option<TableTarget> {
        self.model.active_tab().and_then(|tab| match &tab.kind {
            TabKind::Table { target, .. } => Some(target.clone()),
            _ => None,
        })
    }

    /// The table grid for `tab_id`, created on first use.
    pub fn table_grid_mut(&mut self, tab_id: u64) -> &mut TableGridState {
        self.table_grids
            .entry(tab_key(tab_id))
            .or_insert_with(|| TableGridState::new(format!("grid-{tab_id}")))
    }

    pub fn table_grid(&self, tab_id: u64) -> Option<&TableGridState> {
        self.table_grids.get(&tab_key(tab_id))
    }

    pub fn query_editor_mut(&mut self, tab_id: u64) -> &mut QueryEditorState {
        self.query_editors
            .entry(tab_key(tab_id))
            .or_insert_with(|| QueryEditorState::new(""))
    }

    pub fn query_editor(&self, tab_id: u64) -> Option<&QueryEditorState> {
        self.query_editors.get(&tab_key(tab_id))
    }

    pub fn er_view_mut(&mut self, tab_id: u64) -> &mut ErDiagramUiState {
        self.er_views.entry(tab_key(tab_id)).or_default()
    }

    pub fn compare_view_mut(&mut self, tab_id: u64) -> &mut SchemaCompareUiState {
        self.compare_views.entry(tab_key(tab_id)).or_default()
    }

    /// Drops every per-tab map entry for a tab the model just removed.
    pub fn forget_tab(&mut self, tab_id: u64) {
        let key = tab_key(tab_id);
        self.table_grids.remove(&key);
        self.query_editors.remove(&key);
        self.er_views.remove(&key);
        self.compare_views.remove(&key);
    }

    /// Close one tab, remembering it so `⌘⇧T` can bring it back.
    ///
    /// The tab's retained widget state (caret, filters, sort, grid layout) is
    /// kept, not dropped: a reopened tab must look like it did when it closed.
    /// State is only released when the stack evicts its oldest entry.
    pub fn close_tab(&mut self, tab_id: u64) -> bool {
        let Some(tab) = self
            .model
            .tabs()
            .iter()
            .find(|tab| tab.id == tab_id)
            .cloned()
        else {
            return false;
        };
        self.model.close_tab(tab_id);
        self.modals.menus.tab = None;
        self.closed_tabs.push(tab);
        while self.closed_tabs.len() > MAX_CLOSED_TABS {
            let evicted = self.closed_tabs.remove(0);
            self.forget_tab(evicted.id);
        }
        true
    }

    /// Re-open the most recently closed tab. Returns the tab id it restored.
    pub fn reopen_closed_tab(&mut self) -> Option<u64> {
        let tab = self.closed_tabs.pop()?;
        let id = tab.id;
        if self.model.restore_tab(tab) {
            Some(id)
        } else {
            None
        }
    }

    /// Whether the Reopen Closed Tab affordance has anything to offer.
    pub fn has_closed_tabs(&self) -> bool {
        !self.closed_tabs.is_empty()
    }

    /// Close the active tab, dropping its retained widget state.
    pub fn close_active_tab(&mut self) -> bool {
        let Some(id) = self.active_tab_id() else {
            return false;
        };
        self.close_tab(id)
    }

    /// The connection config behind a tab, if it still exists.
    pub fn connection(&self, id: &str) -> Option<&ConnectionConfig> {
        self.model
            .connections()
            .iter()
            .find(|config| config.id == id)
    }

    pub fn is_production(&self, connection_id: &str) -> bool {
        self.connection(connection_id)
            .is_some_and(|config| config.env_tag == Some(EnvTag::Prod))
    }

    // -----------------------------------------------------------------------------------------
    // Dialogs
    // -----------------------------------------------------------------------------------------

    /// Escape order from the GPUI client, highest priority first. Returns true
    /// when something was dismissed.
    pub fn dismiss_top_dialog(&mut self) -> Option<Dialog> {
        if self.modals.save_template.take().is_some() {
            return Some(Dialog::SaveTemplate);
        }
        if let Some(id) = self.active_tab_id() {
            let key = tab_key(id);
            if let Some(grid) = self.table_grids.get_mut(&key)
                && grid.preset_draft_name.take().is_some()
            {
                return Some(Dialog::PresetDraft);
            }
        }
        if self.sidebar.folder_rename.take().is_some() {
            self.sidebar.folder_rename_id = None;
            return Some(Dialog::FolderRename);
        }
        if self.modals.menus.dismiss() {
            self.dismiss_table_dropdowns();
            return Some(Dialog::ContextMenu);
        }
        if self.modals.schema_visibility.take().is_some() {
            return Some(Dialog::SchemaVisibility);
        }
        if self.modals.schema_compare.take().is_some() {
            return Some(Dialog::SchemaCompareDialog);
        }
        if self.modals.setup_transfer.take().is_some() {
            return Some(Dialog::SetupTransfer);
        }
        if self.modals.confirm.take().is_some() {
            return Some(Dialog::Confirm);
        }
        if self.modals.settings.take().is_some() {
            return Some(Dialog::Settings);
        }
        if self.modals.command_palette.take().is_some() {
            return Some(Dialog::CommandPalette);
        }
        if self.modals.connection_editor.take().is_some() {
            return Some(Dialog::ConnectionEditor);
        }
        if self.modals.connection_import.take().is_some() {
            return Some(Dialog::ConnectionImport);
        }
        if self.modals.csv_import.take().is_some() {
            return Some(Dialog::CsvImport);
        }
        if self.modals.commit_review.take().is_some() {
            return Some(Dialog::CommitReview);
        }
        None
    }

    /// Closes toolbar dropdowns owned by table grids.
    pub fn dismiss_table_dropdowns(&mut self) {
        for grid in self.table_grids.values_mut() {
            grid.sort_menu_open = false;
            grid.filter_menu_open = false;
            grid.filter_column_menu_open = false;
            grid.sort_column_menu_open = false;
            grid.preset_menu_open = false;
            grid.quick_column_menu_open = false;
            grid.rich_popover = None;
            grid.date_popover = None;
            grid.date_draft = None;
            grid.foreign_key_popover = None;
        }
        self.ai.provider_dropdown_open = false;
        self.ai.model_dropdown_open = false;
        self.ai.show_context_popover = false;
    }

    /// Apply the confirm dialog's action, or drop it when the user cancels.
    pub fn resolve_confirmation(&mut self, confirmed: bool) {
        let Some(dialog) = self.modals.confirm.take() else {
            return;
        };
        if !confirmed {
            if matches!(dialog.action, modals::ConfirmAction::TrustSsh(_)) {
                // A declined trust prompt must not linger in the queue.
                self.modals.ssh_trust.pop_front();
            }
            self.show_next_connection_error();
            return;
        }
        match dialog.action {
            modals::ConfirmAction::Dismiss => {}
            modals::ConfirmAction::RemoveConnection(id) => self.spawn_delete_connection(id),
            modals::ConfirmAction::Reconnect(id) => self.spawn_reconnect(id),
            modals::ConfirmAction::TrustSsh(prompt) => {
                self.modals.ssh_trust.pop_front();
                let key = prompt.key.clone();
                let retry = prompt.retry.clone();
                if cellar_runtime::trust_ssh_host_key(&key).is_ok() {
                    match retry {
                        modals::SshRetry::Saved {
                            connection_id,
                            reconnect,
                            refresh,
                            ..
                        } => {
                            if reconnect {
                                self.spawn_reconnect(connection_id);
                            } else if refresh {
                                self.spawn_refresh_connection(connection_id);
                            } else {
                                self.spawn_connect(connection_id);
                            }
                        }
                        modals::SshRetry::Test { config, .. } => {
                            let generation = self
                                .modals
                                .connection_editor
                                .as_ref()
                                .map_or(0, |editor| editor.generation);
                            self.spawn_test_connection(config, Default::default(), generation);
                        }
                    }
                } else {
                    self.bottom
                        .push_message("Could not save the SSH host key to known_hosts");
                }
            }
            modals::ConfirmAction::Analyze(tab_id) => {
                self.spawn_explain_query(tab_id, cellar_core::query::PlanMode::Analyze);
            }
            modals::ConfirmAction::RunQuery(tab_id) => self.spawn_run_query(tab_id),
            modals::ConfirmAction::ExecuteCommit => self.execute_commit(),
            modals::ConfirmAction::ApplyMigration(tab_id) => {
                self.spawn_schema_compare(
                    tab_id,
                    match self.model.tabs().iter().find(|tab| tab.id == tab_id) {
                        Some(cellar_app_core::model::WorkspaceTab {
                            kind: cellar_app_core::model::TabKind::SchemaCompare { config, .. },
                            ..
                        }) => config.clone(),
                        _ => return,
                    },
                );
            }
            modals::ConfirmAction::DiscardPendingEdits(tab_id) => {
                self.discard_pending_edits(tab_id);
            }
        }
        self.show_next_connection_error();
    }

    /// Show the next deferred connection error, if any dialog slot is free.
    pub fn show_next_connection_error(&mut self) -> bool {
        if self.modals.confirm.is_some() {
            return false;
        }
        let Some((connection_id, message)) = self.modals.pending_connection_errors.pop_front()
        else {
            return false;
        };
        let name = self
            .connection(&connection_id)
            .map(|config| config.name.clone())
            .unwrap_or_else(|| connection_id.clone());
        let mut dialog = modals::ConfirmDialogState::new(
            format!("Could not connect to {name}"),
            message,
            "Retry",
            modals::ConfirmAction::Reconnect(connection_id),
        );
        dialog.cancel_label = "Close".into();
        self.modals.confirm = Some(dialog);
        true
    }
}

fn theme_for(preferences: &Preferences, dark: bool) -> CellarTheme {
    CellarTheme::new(
        dark,
        &preferences.accent,
        preferences.font_size_px,
        preferences.density == cellar_app_core::preferences::Density::Compact,
        &preferences.mono_font,
    )
}

/// `~/.cellar/preferences.json`, when a native build (or the user) wrote one.
///
/// The GPUI client kept preferences inside `gpui-session.json`; this file is
/// the native, inspectable equivalent. A missing or malformed file is not an
/// error: the migration path above stays authoritative.
fn load_preferences_file() -> Option<Preferences> {
    let path = cellar_runtime::cellar_dir()?.join("preferences.json");
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice::<Preferences>(&bytes)
        .ok()
        .map(Preferences::sanitized)
}

fn panels_for(layout: &SidebarLayout) -> PanelLayout {
    match layout.shell {
        Some(shell) => PanelLayout {
            sidebar_open: shell.panels.left,
            sidebar_width: shell.left_width.clamp(crate::MIN_SIDEBAR_WIDTH, 600.0),
            bottom_panel_open: shell.panels.bottom,
            bottom_panel_height: shell.bottom_height.clamp(140.0, 1200.0),
            ai_panel_open: shell.panels.right,
            ai_panel_width: shell.right_width.clamp(280.0, 720.0),
            split_ratio: 0.5,
        },
        None => PanelLayout::default(),
    }
}
