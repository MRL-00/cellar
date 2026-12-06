//! Retained UI state the shared model in `state::workspace_ui` does not carry:
//! context-menu anchors, pinned columns, per-grid transient messages, and the
//! overlay elements a cell callback collected while the table was built.
//!
//! Everything here is view state keyed by the grid's retained table key, so a
//! rebuild of the view never loses an open menu or a pinned column. It is
//! thread-local because Rune runs the UI on one thread.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use rune::{El, PointerPress};

use cellar_app_core::grid::date_picker_model::DateEditor;

/// One grid's transient chrome state.
#[derive(Default)]
pub struct GridExtras {
    pub header_menu: Option<(String, PointerPress)>,
    pub cell_menu: Option<(usize, usize, PointerPress)>,
    pub row_menu: Option<(usize, PointerPress)>,
    /// How many leading data columns are frozen (0 = only the row gutter).
    pub frozen: usize,
    /// Multi-target foreign-key options, in menu order.
    pub fk_options: Vec<Result<(cellar_core::query::ForeignKeyLookupRequest, String), String>>,
    /// Columns whose width the user chose, so paging cannot undo a resize.
    pub widths_user_set: HashSet<String>,
    /// A staged edit or action error shown in the footer.
    pub edit_error: Option<String>,
    /// The last export outcome shown in the footer.
    pub export_message: Option<Result<String, String>>,
    /// The open calendar editor's month cursor and pick.
    pub date_editor: Option<DateEditor>,
    /// Overlays collected while the table's cells were built.
    pub layers: Vec<El>,

    /// The grid viewport's laid-out left edge, width, and the committed
    /// horizontal scroll anchor, so the mounted column band survives a rebuild.
    pub viewport_x: f32,
    pub viewport_w: f32,
    pub anchor_x: f32,
    /// The column band mounted by the last build, for the scroll hysteresis.
    pub mounted: Option<super::bands::MountedBand>,
    /// The header edge being dragged: `(column id, width at press)`.
    pub resizing: Option<(String, f32)>,
    /// Whether the footer's export menu is open.
    pub export_menu_open: bool,
    /// The widths the loaded page fits at, cached against the page it measured.
    pub auto_widths: Option<AutoWidths>,
}

/// Content-fitted column widths and the page they were measured from.
#[derive(Clone, Debug)]
pub struct AutoWidths {
    pub signature: u64,
    pub widths: Vec<f32>,
}

impl GridExtras {
    pub fn clear_menus(&mut self) {
        self.header_menu = None;
        self.cell_menu = None;
        self.row_menu = None;
    }
}

thread_local! {
    static EXTRAS: RefCell<HashMap<String, GridExtras>> = RefCell::new(HashMap::new());
}

/// Runs `f` against the grid's extras, creating them on first use.
pub fn with<R>(key: &str, f: impl FnOnce(&mut GridExtras) -> R) -> R {
    EXTRAS.with(|map| {
        let mut map = map.borrow_mut();
        f(map.entry(key.to_owned()).or_default())
    })
}

/// Reads the extras without creating them.
pub fn get<R>(key: &str, f: impl FnOnce(&GridExtras) -> R, fallback: R) -> R {
    EXTRAS.with(|map| match map.borrow().get(key) {
        Some(extras) => f(extras),
        None => fallback,
    })
}

/// Queues an overlay (a popover or menu) built during this frame onto the
/// grid's root layer.
pub fn push_layer(key: &str, el: El) {
    with(key, |extras| extras.layers.push(el));
}

/// Takes every queued overlay for this frame.
pub fn take_layers(key: &str) -> Vec<El> {
    with(key, |extras| std::mem::take(&mut extras.layers))
}

/// The footer's transient message: a staged edit error wins over an export
/// result, exactly as the GPUI footer ordered them.
pub fn footer_message(key: &str) -> Option<(String, bool)> {
    get(
        key,
        |extras| {
            extras
                .edit_error
                .clone()
                .map(|error| (error, true))
                .or_else(|| {
                    extras.export_message.clone().map(|message| match message {
                        Ok(message) => (message, false),
                        Err(message) => (message, true),
                    })
                })
        },
        None,
    )
}
