//! Data-grid state and logic shared by any grid front end.

pub mod context_helpers;
pub mod date_picker_model;
pub mod editing;
pub mod foreign_key_editing;
pub mod json;
pub mod keyboard_action;
pub mod layout;
pub mod rich_format;
pub mod row_format;
pub mod selection_helpers;
pub mod wheel;
pub mod widths;

use crate::theme_tokens::{self, Rgba};

/// Palette-independent colour role a grid paints with.
///
/// Front ends resolve a token against the active theme; this crate never
/// hard-codes a literal colour at the call site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorToken {
    Panel,
    PanelMuted,
    PanelRaised,
    Fg,
    FgSecondary,
    FgMuted,
    Accent,
    AccentSoft,
    AccentFg,
    Insert,
    InsertSoft,
    UpdateSoft,
    DeleteSoft,
    Prod,
    Warn,
    WarnSoft,
    GridLine,
    BorderDivider,
}

impl ColorToken {
    /// Resolves the token against the current palette.
    pub fn rgba(self) -> Rgba {
        match self {
            Self::Panel => theme_tokens::PANEL.rgba(),
            Self::PanelMuted => theme_tokens::PANEL_MUTED.rgba(),
            Self::PanelRaised => theme_tokens::PANEL_RAISED.rgba(),
            Self::Fg => theme_tokens::FG.rgba(),
            Self::FgSecondary => theme_tokens::FG_SECONDARY.rgba(),
            Self::FgMuted => theme_tokens::FG_MUTED.rgba(),
            Self::Accent => theme_tokens::ACCENT.rgba(),
            Self::AccentSoft => theme_tokens::accent_soft(),
            Self::AccentFg => theme_tokens::ACCENT_FG.rgba(),
            Self::Insert => theme_tokens::INSERT.rgba(),
            Self::InsertSoft => theme_tokens::INSERT_SOFT.rgba(),
            Self::UpdateSoft => theme_tokens::UPDATE_SOFT.rgba(),
            Self::DeleteSoft => theme_tokens::DELETE_SOFT.rgba(),
            Self::Prod => theme_tokens::PROD.rgba(),
            Self::Warn => theme_tokens::WARN.rgba(),
            Self::WarnSoft => theme_tokens::WARN_SOFT.rgba(),
            Self::GridLine => theme_tokens::GRID_LINE.rgba(),
            Self::BorderDivider => theme_tokens::BORDER_DIVIDER.rgba(),
        }
    }

    /// Packs the resolved colour as `0xRRGGBBAA`.
    pub fn to_u32(self) -> u32 {
        self.rgba().to_u32()
    }
}

/// Index of an item after moving the item at `source` to `target`.
pub fn moved_index(index: usize, source: usize, target: usize) -> usize {
    if index == source {
        target
    } else if source < target && (source + 1..=target).contains(&index) {
        index - 1
    } else if target < source && (target..source).contains(&index) {
        index + 1
    } else {
        index
    }
}
