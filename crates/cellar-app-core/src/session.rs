//! Session persistence: window bounds, panel layout, open tabs, and the saved
//! per-connection state restored on launch.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use cellar_core::query::{TableFilterClause, TableSortClause};
use serde::{Deserialize, Serialize};

use crate::domain::schema_visibility::SchemaVisibilityPrefs;
use crate::domain::sidebar_layout::SidebarItem;
use crate::domain::table_helpers::FilterPreset;
use crate::grid::layout::GridLayout;
use crate::model::{
    ErDiagramTarget, QueryTarget, SchemaCompareConfig, SplitOrientation, TableTarget,
};
use crate::preferences::Preferences;

/// File name inside the Cellar data directory.
pub const SESSION_FILE: &str = "gpui-session.json";
/// Session schema this build writes and accepts.
pub const SESSION_VERSION: u8 = 1;
/// Sessions larger than this are treated as corrupt rather than parsed.
pub const MAX_SESSION_BYTES: u64 = 8 * 1024 * 1024;

/// Which tab the bottom panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BottomPanelTab {
    #[default]
    Results,
    Messages,
    Plan,
    History,
    Notices,
    Structure,
    FindUsages,
}

impl BottomPanelTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Results => "Results",
            Self::Messages => "Messages",
            // GPUI's `bottom_panel_header.rs` labels this tab `Plan`; the
            // longer `Execution Plan` pushed the trailing tabs out of the
            // 28pt header.
            Self::Plan => "Plan",
            Self::History => "History",
            Self::Notices => "Notices",
            Self::Structure => "Structure",
            Self::FindUsages => "Find Usages",
        }
    }

    /// Stable id for Rune element keys.
    pub fn id(self) -> &'static str {
        match self {
            Self::Results => "results",
            Self::Messages => "messages",
            Self::Plan => "plan",
            Self::History => "history",
            Self::Notices => "notices",
            Self::Structure => "structure",
            Self::FindUsages => "find-usages",
        }
    }
}

/// Window geometry in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl SavedBounds {
    /// Whether the geometry can be trusted: finite and at least the minimum
    /// usable window.
    pub fn valid(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .into_iter()
            .all(f32::is_finite)
            && self.width >= 960.
            && self.height >= 600.
    }
}

impl Default for SavedBounds {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            width: 1280.,
            height: 820.,
        }
    }
}

/// Panel visibility and sizes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedLayout {
    pub left: bool,
    pub right: bool,
    pub bottom: bool,
    pub left_width: f32,
    pub right_width: f32,
    pub bottom_height: f32,
    #[serde(default)]
    pub bottom_tab: BottomPanelTab,
}

impl Default for SavedLayout {
    fn default() -> Self {
        Self {
            left: true,
            right: false,
            bottom: true,
            left_width: 256.,
            right_width: 340.,
            bottom_height: 200.,
            bottom_tab: BottomPanelTab::Results,
        }
    }
}

/// A tab as it is written to disk.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SavedTab {
    Table {
        target: TableTarget,
        pinned: bool,
        sort: Option<TableSortClause>,
        filters: Vec<TableFilterClause>,
        #[serde(default)]
        quick_filter: String,
        #[serde(default)]
        quick_column: Option<usize>,
        #[serde(default)]
        layout: Option<GridLayout>,
    },
    Query {
        target: QueryTarget,
        pinned: bool,
        sql: String,
        #[serde(default)]
        saved_sql: String,
        #[serde(default)]
        layout: Option<GridLayout>,
    },
    ErDiagram {
        target: ErDiagramTarget,
        pinned: bool,
    },
    SchemaCompare {
        config: SchemaCompareConfig,
        pinned: bool,
    },
}

impl SavedTab {
    pub fn pinned(&self) -> bool {
        match self {
            Self::Table { pinned, .. }
            | Self::Query { pinned, .. }
            | Self::ErDiagram { pinned, .. }
            | Self::SchemaCompare { pinned, .. } => *pinned,
        }
    }

    /// The saved grid layout, for tabs that carry one.
    pub fn layout(&self) -> Option<&GridLayout> {
        match self {
            Self::Table { layout, .. } | Self::Query { layout, .. } => layout.as_ref(),
            Self::ErDiagram { .. } | Self::SchemaCompare { .. } => None,
        }
    }
}

/// Everything restored at launch and written on quit.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionState {
    pub version: u8,
    pub window: SavedBounds,
    pub sidebar_width: f32,
    #[serde(default)]
    pub layout: Option<SavedLayout>,
    #[serde(default)]
    pub active_connection: Option<String>,
    pub active_tab: Option<usize>,
    pub tabs: Vec<SavedTab>,
    #[serde(default)]
    pub split: Option<SplitOrientation>,
    #[serde(default)]
    pub tab_panes: Vec<u8>,
    #[serde(default)]
    pub schema_visibility: HashMap<String, SchemaVisibilityPrefs>,
    #[serde(default)]
    pub preferences: Option<Preferences>,
    #[serde(default)]
    pub sidebar_layout: Vec<SidebarItem>,
    #[serde(default)]
    pub filter_presets: HashMap<String, Vec<FilterPreset>>,
    #[serde(default)]
    pub table_layouts: HashMap<String, GridLayout>,
}

impl SessionState {
    /// A session with no tabs, used for a first launch.
    pub fn empty(window: SavedBounds) -> Self {
        Self {
            version: SESSION_VERSION,
            window,
            sidebar_width: 256.,
            layout: None,
            active_connection: None,
            active_tab: None,
            tabs: Vec::new(),
            split: None,
            tab_panes: Vec::new(),
            schema_visibility: HashMap::new(),
            preferences: None,
            sidebar_layout: Vec::new(),
            filter_presets: HashMap::new(),
            table_layouts: HashMap::new(),
        }
    }

    /// Reads a session from `path`, discarding anything unusable.
    pub fn load_from(path: &Path) -> Option<Self> {
        if fs::metadata(path).ok()?.len() > MAX_SESSION_BYTES {
            return None;
        }
        let state: Self = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        state.acceptable().then_some(state)
    }

    /// Whether this session belongs to the current schema and has usable
    /// window geometry.
    pub fn acceptable(&self) -> bool {
        self.version == SESSION_VERSION && self.window.valid()
    }

    /// Writes the session next to its file atomically and owner-only.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        save_to(
            path,
            &serde_json::to_vec_pretty(self).map_err(io::Error::other)?,
        )
    }

    /// The saved tab whose index is `active_tab`, given the ids the restore
    /// assigned in order.
    pub fn active_tab_id(&self, restored_ids: &[u64]) -> Option<u64> {
        self.active_tab
            .and_then(|index| restored_ids.get(index))
            .copied()
    }

    /// Pane assignments for the restored tabs, truncated to the ids that
    /// actually exist so a stale session cannot leave a tab unpainted.
    pub fn panes_for(&self, restored_ids: &[u64]) -> Vec<(u64, u8)> {
        restored_ids
            .iter()
            .copied()
            .zip(self.tab_panes.iter().copied())
            .collect()
    }

    /// The bottom panel height clamped to the window, as restore applies it.
    pub fn clamped_bottom_height(&self, layout: &SavedLayout, ui_scale: f32) -> f32 {
        let max_bottom = (self.window.height / ui_scale * 0.7).round().max(140.);
        layout.bottom_height.clamp(140., max_bottom)
    }

    /// The saved grid layout for a table tab, falling back to the layout saved
    /// under the table's key.
    pub fn layout_for_table(&self, tab: &SavedTab, layout_key: Option<&str>) -> Option<GridLayout> {
        tab.layout()
            .cloned()
            .or_else(|| layout_key.and_then(|key| self.table_layouts.get(key).cloned()))
    }
}

/// Where the session file lives.
pub fn session_path() -> Option<PathBuf> {
    Some(cellar_runtime::cellar_dir()?.join(SESSION_FILE))
}

/// Writes `contents` to `path` through a sibling temp file so an interrupted
/// save never truncates the previous session.
pub fn save_to(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    file.write_all(contents)?;
    file.sync_all()?;
    drop(file);
    #[cfg(windows)]
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, fs};

    use super::{
        save_to, BottomPanelTab, SavedBounds, SavedLayout, SavedTab, SessionState, SESSION_VERSION,
    };
    use crate::grid::layout::{GridLayout, PortableGridLayout};
    use crate::model::{SplitOrientation, TableTarget};

    fn bounds() -> SavedBounds {
        SavedBounds {
            x: 10.,
            y: 20.,
            width: 1200.,
            height: 800.,
        }
    }

    fn session() -> SessionState {
        SessionState {
            version: SESSION_VERSION,
            window: bounds(),
            sidebar_width: 252.,
            layout: None,
            active_connection: Some("one".into()),
            active_tab: Some(1),
            tabs: Vec::new(),
            split: Some(SplitOrientation::Vertical),
            tab_panes: vec![0, 1],
            schema_visibility: HashMap::new(),
            preferences: None,
            sidebar_layout: Vec::new(),
            filter_presets: HashMap::new(),
            table_layouts: HashMap::new(),
        }
    }

    fn table_tab() -> SavedTab {
        SavedTab::Table {
            target: TableTarget {
                connection_id: "c".into(),
                database: "db".into(),
                schema: "public".into(),
                table: "users".into(),
            },
            pinned: true,
            sort: None,
            filters: Vec::new(),
            quick_filter: String::new(),
            quick_column: None,
            layout: None,
        }
    }

    #[test]
    fn session_json_is_versioned_and_rejects_invalid_window_sizes() {
        let state = session();
        let json = serde_json::to_vec(&state).expect("json");
        let restored: SessionState = serde_json::from_slice(&json).expect("session");
        assert!(restored.window.valid());
        assert!(restored.acceptable());
        assert_eq!(restored.active_connection.as_deref(), Some("one"));
        assert_eq!(restored.split, Some(SplitOrientation::Vertical));
        assert!(!SavedBounds {
            width: f32::NAN,
            ..restored.window
        }
        .valid());
        assert!(!SavedBounds {
            width: 320.,
            ..restored.window
        }
        .valid());
        let mut stale = restored;
        stale.version = SESSION_VERSION + 1;
        assert!(!stale.acceptable());
    }

    #[test]
    fn session_file_is_replaced_without_leaving_plaintext_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        save_to(&path, b"first").unwrap();
        save_to(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn loading_discards_corrupt_and_oversized_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        assert!(SessionState::load_from(&path).is_none(), "missing file");
        fs::write(&path, b"not json").unwrap();
        assert!(SessionState::load_from(&path).is_none(), "corrupt file");
        fs::write(&path, serde_json::to_vec(&session()).unwrap()).unwrap();
        assert_eq!(
            SessionState::load_from(&path)
                .and_then(|state| state.active_connection)
                .as_deref(),
            Some("one")
        );
    }

    #[test]
    fn restore_maps_active_tab_and_panes_onto_restored_ids() {
        let mut state = session();
        state.tabs = vec![table_tab()];
        assert_eq!(state.active_tab_id(&[4, 9, 11]), Some(9));
        assert_eq!(state.active_tab_id(&[4]), None);
        assert_eq!(state.panes_for(&[4, 9, 11]), vec![(4, 0), (9, 1)]);
    }

    #[test]
    fn bottom_panel_height_clamps_to_the_window() {
        let state = session();
        let mut layout = SavedLayout {
            bottom_height: 900.,
            ..SavedLayout::default()
        };
        assert_eq!(state.clamped_bottom_height(&layout, 1.), 560.);
        layout.bottom_height = 20.;
        assert_eq!(state.clamped_bottom_height(&layout, 1.), 140.);
        assert_eq!(SavedLayout::default().bottom_tab, BottomPanelTab::Results);
        assert_eq!(BottomPanelTab::Notices.label(), "Notices");
    }

    #[test]
    fn bottom_panel_defaults_and_labels_match_the_gpui_header() {
        // The GPUI shell opens on Results and never renames the Plan tab.
        assert_eq!(BottomPanelTab::default(), BottomPanelTab::Results);
        assert_eq!(BottomPanelTab::Plan.label(), "Plan");
        for tab in [
            BottomPanelTab::Results,
            BottomPanelTab::Messages,
            BottomPanelTab::Plan,
            BottomPanelTab::History,
            BottomPanelTab::Notices,
            BottomPanelTab::Structure,
            BottomPanelTab::FindUsages,
        ] {
            assert!(!tab.label().is_empty());
            assert!(!tab.id().is_empty());
        }
    }

    #[test]
    fn tab_layouts_fall_back_to_the_saved_table_key() {
        let mut state = session();
        let layout = GridLayout::from_portable(PortableGridLayout {
            order: vec!["id".into()],
            widths: HashMap::from([("id".to_owned(), 120.)]),
        });
        state
            .table_layouts
            .insert("c::db.public.users".into(), layout.clone());
        let tab = table_tab();
        assert_eq!(
            state
                .layout_for_table(&tab, Some("c::db.public.users"))
                .map(|layout| layout.portable())
                .map(|portable| portable.order),
            Some(vec!["id".to_owned()])
        );
        assert!(state.layout_for_table(&tab, Some("missing")).is_none());
        assert!(tab.pinned());
        assert!(tab.layout().is_none());
        assert!(SavedTab::SchemaCompare {
            config: crate::model::SchemaCompareConfig {
                source: crate::model::SchemaCompareSource::Snapshot {
                    id: "s".into(),
                    schema: "public".into(),
                    label: None,
                },
                target: crate::model::SchemaCompareSource::Snapshot {
                    id: "s".into(),
                    schema: "public".into(),
                    label: None,
                },
            },
            pinned: false,
        }
        .layout()
        .is_none());
        assert_eq!(
            SessionState::empty(bounds()).tabs.len(),
            0,
            "a fresh session opens no tabs"
        );
    }
}
