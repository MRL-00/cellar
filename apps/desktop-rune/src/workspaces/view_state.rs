//! Transient, view-only toggles for the workspaces.
//!
//! Everything that changes what the user sees *and* must survive a frame lives
//! in [`CellarApp`]; everything that changes behaviour lives in the domain
//! model. What is left is pure chrome: which disclosure triangles are open in
//! the execution-plan tree, whether the query parameter strip is expanded, and
//! whether a toolbar dropdown is showing. Those are deliberately kept here so
//! the per-tab state structs stay free of presentation flags.
//!
//! The state is thread-local, which matches Rune's single-UI-thread model and
//! keeps headless tests isolated. [`reset`] clears it for tests that assert on
//! default layout.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

thread_local! {
    static FLAGS: RefCell<HashSet<&'static str>> = RefCell::new(HashSet::new());
    static COLLAPSED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static REVISION: Cell<u64> = const { Cell::new(0) };
}

/// Clear every transient toggle.
#[cfg(test)]
pub fn reset() {
    FLAGS.with(|flags| flags.borrow_mut().clear());
    COLLAPSED.with(|collapsed| collapsed.borrow_mut().clear());
    REVISION.with(|revision| revision.set(0));
}

fn bump() {
    REVISION.with(|revision| revision.set(revision.get().wrapping_add(1)));
}

/// A monotonic counter tests can use to prove a toggle changed something.
#[cfg(test)]
fn revision() -> u64 {
    REVISION.with(Cell::get)
}

/// Whether a named toggle is on.
pub fn flag(name: &'static str) -> bool {
    FLAGS.with(|flags| flags.borrow().contains(name))
}

/// Flip a named toggle.
pub fn toggle_flag(name: &'static str) {
    FLAGS.with(|flags| {
        let mut flags = flags.borrow_mut();
        if !flags.remove(name) {
            flags.insert(name);
        }
    });
    bump();
}

/// Force a named toggle, used when a pick closes a menu.
pub fn set_flag(name: &'static str, on: bool) {
    FLAGS.with(|flags| {
        let mut flags = flags.borrow_mut();
        if on {
            flags.insert(name);
        } else {
            flags.remove(name);
        }
    });
    bump();
}

/// Whether tree node `key` is collapsed. Nodes start expanded.
pub fn collapsed(key: &str) -> bool {
    COLLAPSED.with(|collapsed| collapsed.borrow().contains(key))
}

/// Flip a tree node's disclosure triangle.
pub fn toggle_collapsed(key: impl Into<String>) {
    let key = key.into();
    COLLAPSED.with(|collapsed| {
        let mut collapsed = collapsed.borrow_mut();
        if !collapsed.remove(&key) {
            collapsed.insert(key);
        }
    });
    bump();
}

#[cfg(test)]
mod tests {
    use super::{collapsed, flag, reset, revision, set_flag, toggle_collapsed, toggle_flag};

    #[test]
    fn flags_toggle_and_reset() {
        reset();
        assert!(!flag("parameters-open"));
        toggle_flag("parameters-open");
        assert!(flag("parameters-open"));
        set_flag("parameters-open", false);
        assert!(!flag("parameters-open"));
        let before = revision();
        set_flag("parameters-open", true);
        assert!(revision() > before);
        reset();
        assert!(!flag("parameters-open"));
    }

    #[test]
    fn tree_nodes_start_expanded() {
        reset();
        assert!(!collapsed("plan:1:root"));
        toggle_collapsed("plan:1:root");
        assert!(collapsed("plan:1:root"));
        reset();
        assert!(!collapsed("plan:1:root"));
    }
}
