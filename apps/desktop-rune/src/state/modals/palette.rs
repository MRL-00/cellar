//! Command palette entries and the settings overlay's state.

use super::*;

// ---------------------------------------------------------------------------------------------
// Command palette
// ---------------------------------------------------------------------------------------------

/// What a palette (or sidebar drag) entry does when chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    NewConnection,
    NewQuery,
    ReviewPending,
    RevertPending,
    ExportSetup,
    ImportSetup,
    Settings(SettingsCategory),
    ToggleSidebar,
    ToggleBottom,
    ToggleAiPanel,
    ActivateTab(u64),
    CloseTab(u64),
    ToggleConnection(String),
    RefreshConnection(String),
    OpenTemplate(String),
    OpenTable(cellar_app_core::model::TableTarget),
    ShowBottom(crate::state::BottomPanelTabChoice),
    CompareSchemas,
    RunQuery,
    CancelQuery,
}

pub struct PaletteEntry {
    pub group: String,
    pub label: String,
    pub hint: String,
    pub search: String,
    pub kbd: Vec<&'static str>,
    pub action: PaletteAction,
}

impl PaletteEntry {
    pub fn new(
        group: impl Into<String>,
        label: impl Into<String>,
        hint: impl Into<String>,
        action: PaletteAction,
    ) -> Self {
        let label = label.into();
        let hint = hint.into();
        Self {
            search: format!("{label} {hint}").to_ascii_lowercase(),
            group: group.into(),
            label,
            hint,
            kbd: Vec::new(),
            action,
        }
    }

    pub fn with_kbd(mut self, kbd: &[&'static str]) -> Self {
        self.kbd = kbd.to_vec();
        self
    }

    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_ascii_lowercase();
        query.is_empty() || self.search.contains(&query)
    }
}

pub struct CommandPaletteState {
    pub query: TextEdit,
    pub entries: Vec<PaletteEntry>,
    pub active: usize,
    pub generation: u64,
}

impl CommandPaletteState {
    pub fn new() -> Self {
        Self {
            query: TextEdit::new(""),
            entries: Vec::new(),
            active: 0,
            generation: 0,
        }
    }

    pub fn visible(&self) -> Vec<&PaletteEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.matches(&self.query.text))
            .collect()
    }

    pub fn step(&mut self, delta: isize) {
        let len = self.visible().len();
        if len == 0 {
            self.active = 0;
            return;
        }
        let current = self.active.min(len - 1) as isize;
        self.active = (current + delta).rem_euclid(len as isize) as usize;
    }
}

impl Default for CommandPaletteState {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------------

pub struct SettingsState {
    pub category: SettingsCategory,
    pub search: TextEdit,
    pub font_size: TextEdit,
    /// Draft for the custom accent swatch, always `#RRGGBB`.
    pub custom_accent_hex: TextEdit,
    pub results: Vec<usize>,
    pub updating: bool,
    pub update_status: UpdateStatus,
    pub update_last_checked: Option<String>,
    pub ai_key: TextEdit,
    pub ai_key_visible: bool,
    pub ai_message: Option<Result<String, String>>,
}

impl SettingsState {
    pub fn new() -> Self {
        Self {
            category: SettingsCategory::Appearance,
            search: TextEdit::new(""),
            font_size: TextEdit::new(""),
            custom_accent_hex: TextEdit::new(""),
            results: Vec::new(),
            updating: false,
            update_status: UpdateStatus::Idle,
            update_last_checked: None,
            ai_key: TextEdit::new(""),
            ai_key_visible: false,
            ai_message: None,
        }
    }

    /// Mirrors the live accent into the hex field, so opening Settings or
    /// picking a swatch never leaves a stale draft behind.
    pub fn sync_accent(&mut self, accent: &str) {
        if !self.custom_accent_hex.text.eq_ignore_ascii_case(accent) {
            self.custom_accent_hex.replace_text(accent.to_owned());
        }
    }
}

impl Default for SettingsState {
    fn default() -> Self {
        Self::new()
    }
}
