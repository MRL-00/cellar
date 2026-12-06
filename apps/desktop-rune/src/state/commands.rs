//! Commands shared by the menu, the palette, and the shortcut table.
//!
//! One function per user intent, so a menu pick and a key press cannot drift.

use super::*;
use crate::state::modals;

impl CellarApp {
    // -----------------------------------------------------------------------------------------
    // Commands the menu, palette, and shortcuts share
    // -----------------------------------------------------------------------------------------

    /// Open the settings overlay on `category`.
    pub fn open_settings(
        &mut self,
        category: cellar_app_core::domain::settings_search::SettingsCategory,
    ) {
        let mut settings = self.modals.settings.take().unwrap_or_default();
        settings.category = category;
        settings
            .font_size
            .replace_text(format!("{:.1}", self.preferences.font_size_px));
        settings.sync_accent(&self.preferences.accent);
        self.modals.settings = Some(settings);
        self.modals.menus.dismiss();
    }

    /// Apply an accent colour, rebuild the theme, and persist the preference.
    ///
    /// `None` means the draft is not a complete `#RRGGBB` yet; the field keeps the
    /// text the user is still typing and nothing else changes.
    pub fn set_accent(&mut self, hex: Option<String>) -> bool {
        let Some(accent) = hex else {
            return false;
        };
        self.preferences.accent = accent.clone();
        self.refresh_theme();
        self.sync_appearance();
        if let Some(settings) = self.modals.settings.as_mut() {
            settings.sync_accent(&accent);
        }
        // Preferences travel with the session file, so this is the save.
        self.save_session();
        true
    }

    /// The accent from a swatch or a hex draft, normalised to `#rrggbb` lowercase.
    ///
    /// Returns `None` for anything that is not a `#` plus six hex digits, so a
    /// partially typed value never writes a broken accent and the field's own
    /// `#rrggbb` hint is the whole contract.
    pub fn parse_accent(hex: &str) -> Option<String> {
        let hex = hex.trim();
        let digits = hex.strip_prefix('#')?;
        (digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| format!("#{}", digits.to_ascii_lowercase()))
    }

    /// Open (or close) the command palette, rebuilding its entries.
    pub fn open_command_palette(&mut self) {
        let mut palette = modals::CommandPaletteState::new();
        palette.entries = palette::palette_entries(self);
        self.modals.command_palette = Some(palette);
    }

    pub fn toggle_command_palette(&mut self) {
        if self.modals.command_palette.is_some() {
            self.modals.command_palette = None;
        } else {
            self.open_command_palette();
        }
    }

    /// Open the connection editor, optionally for an existing config.
    pub fn open_connection_editor(&mut self, config: Option<ConnectionConfig>) {
        let mut editor = modals::ConnectionEditorState::new(config);
        editor.generation = self
            .modals
            .connection_editor
            .as_ref()
            .map_or(1, |previous| previous.generation.wrapping_add(1));
        self.modals.connection_editor = Some(editor);
    }

    /// Edit a saved connection by id.
    pub fn edit_connection(&mut self, connection_id: &str) {
        if let Some(config) = self.connection(connection_id).cloned() {
            self.open_connection_editor(Some(config));
        }
    }

    /// Open a fresh SQL tab against the active (or first) connection.
    pub fn new_query(&mut self) -> Option<u64> {
        let target = self
            .active_tab_id()
            .and_then(|id| self.query_editor(id))
            .and_then(|_| self.active_query_target())
            .or_else(|| self.default_query_target())?;
        let id = self.model.new_query(target);
        let mut editor = workspace_ui::QueryEditorState::new("");
        editor.wrap = self.preferences.editor.soft_wrap;
        editor.line_numbers = self.preferences.editor.line_numbers;
        self.query_editors.insert(workspace_ui::tab_key(id), editor);
        Some(id)
    }

    fn active_query_target(&self) -> Option<cellar_app_core::model::QueryTarget> {
        use cellar_app_core::model::TabKind;
        self.model.active_tab().and_then(|tab| match &tab.kind {
            TabKind::Query { target, .. } => Some(target.clone()),
            TabKind::Table { target, .. } => Some(cellar_app_core::model::QueryTarget {
                connection_id: target.connection_id.clone(),
                database: target.database.clone(),
            }),
            _ => None,
        })
    }

    fn default_query_target(&self) -> Option<cellar_app_core::model::QueryTarget> {
        self.model
            .connections()
            .iter()
            .find(|config| self.model.connection_state(&config.id).is_ready())
            .or_else(|| self.model.connections().first())
            .map(|config| cellar_app_core::model::QueryTarget {
                connection_id: config.id.clone(),
                database: config.database.clone(),
            })
    }

    /// Focus the sidebar filter for "find in connections and schemas".
    pub fn focus_find(&mut self, tx: &mut rune::Tx) {
        if !self.panels.sidebar_open {
            self.panels.sidebar_open = true;
        }
        self.sidebar
            .filter
            .set_caret(self.sidebar.filter.text.len());
        tx.focus("sidebar-filter", true);
    }

    /// Run a palette entry.
    pub fn run_palette_action(&mut self, action: modals::PaletteAction, tx: &mut rune::Tx) {
        use modals::PaletteAction;
        match action {
            PaletteAction::NewConnection => self.open_connection_editor(None),
            PaletteAction::NewQuery => {
                self.new_query();
            }
            PaletteAction::ReviewPending => self.review_pending_changes(),
            PaletteAction::RevertPending => {
                if let Some(id) = self.active_tab_id() {
                    self.discard_pending_edits(id);
                }
            }
            PaletteAction::ExportSetup => {
                self.modals.setup_transfer = Some(modals::SetupTransferState::export());
            }
            PaletteAction::ImportSetup => {
                self.modals.setup_transfer = Some(modals::SetupTransferState::import());
            }
            PaletteAction::Settings(category) => self.open_settings(category),
            PaletteAction::ToggleSidebar => {
                self.toggle_sidebar();
            }
            PaletteAction::ToggleBottom => {
                self.toggle_bottom_panel();
            }
            PaletteAction::ToggleAiPanel => {
                self.toggle_ai_panel();
            }
            PaletteAction::ActivateTab(id) => {
                self.model.select_tab(id);
            }
            PaletteAction::CloseTab(id) => {
                self.close_tab(id);
            }
            PaletteAction::ToggleConnection(id) => {
                if self.model.connection_expanded(&id) {
                    if self.model.connection_state(&id).is_ready() {
                        self.spawn_disconnect(id);
                    } else {
                        self.model.toggle_connection_expanded(&id);
                    }
                } else {
                    self.model.toggle_connection_expanded(&id);
                    self.spawn_connect(id);
                }
            }
            PaletteAction::RefreshConnection(id) => self.spawn_refresh_connection(id),
            PaletteAction::OpenTemplate(name) => {
                let template = self
                    .query_templates
                    .iter()
                    .find(|template| template.name == name)
                    .cloned();
                if let Some(template) = template
                    && let Some(target) = self.default_query_target()
                {
                    let id = self.model.new_query(target);
                    self.query_editors.insert(
                        workspace_ui::tab_key(id),
                        workspace_ui::QueryEditorState::new(template.sql),
                    );
                }
            }
            PaletteAction::OpenTable(target) => {
                let (id, _) = self.model.open_table(target);
                self.spawn_table_page(id);
            }
            PaletteAction::ShowBottom(tab) => {
                self.reveal_bottom_panel(true, tab);
            }
            PaletteAction::CompareSchemas => {
                self.modals.schema_compare = Some(modals::SchemaCompareDialogState::new());
            }
            PaletteAction::RunQuery => {
                if let Some(id) = self.active_tab_id() {
                    self.spawn_run_query(id);
                }
            }
            PaletteAction::CancelQuery => {
                if let Some(id) = self.active_tab_id() {
                    self.spawn_cancel_query(id);
                }
            }
        }
        self.modals.command_palette = None;
        tx.request_poll();
    }

    /// Synchronous session write, used from quit hooks that cannot wait.
    pub fn write_session_now(&self) {
        let session = self.session();
        if let Some(path) = cellar_app_core::session::session_path() {
            let _ = session.save_to(&path);
        }
    }
}
