//! Pointer-anchored menus the shell owns.
//!
//! Every menu is a `rune_kit::Menu` pushed into the window layer, so it escapes
//! the sidebar's clip, traps focus, and closes on an outside press or Escape.
//! The open state lives in [`crate::state::modals::ContextMenus`], which is the
//! same state the GPUI client used, so a menu survives a frame rebuild.

use rune::{El, Icon};
use rune_kit::{Kit, Menu, MenuItem};

/// A menu entry with a leading glyph.
pub fn item(label: impl Into<String>, glyph: &'static Icon) -> MenuItem {
    MenuItem::new(label).icon(glyph)
}

/// Pushes `menu`'s surface into `layer`, plus a zero-size anchor that keeps
/// focus return working after the menu closes.
pub fn push_layer(menu: Menu, k: &Kit, layer: &mut Vec<El>) {
    let anchor = menu.build(k, layer);
    layer.push(anchor.absolute(0.0, 0.0).size(0.0, 0.0));
}
