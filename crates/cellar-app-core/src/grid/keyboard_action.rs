//! Grid keyboard map: which shortcut a key event means, independent of the
//! toolkit that delivered it.

/// What a grid keyboard shortcut asks the grid to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridKeyAction {
    Copy,
    Paste,
    Review,
    RevertAll,
    SetNull,
    NavigateForeignKey,
    Edit,
    CancelOrRevert,
    /// Backspace/Delete: marks gutter-selected rows for delete, otherwise
    /// clears the selected cell into an empty inline editor.
    ClearOrDelete,
    Move(isize, isize),
}

/// Keys the inline cell editor lets bubble to the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorKeyAction {
    Commit,
    Cancel,
}

/// Maps a key press to a grid action.
///
/// `secondary` is the platform modifier (Cmd on macOS, Ctrl elsewhere); `shift`
/// only matters for the combinations that are listed here.
pub fn grid_key_action(key: &str, secondary: bool, shift: bool) -> Option<GridKeyAction> {
    if secondary {
        return match (key, shift) {
            ("c", false) => Some(GridKeyAction::Copy),
            ("v", false) => Some(GridKeyAction::Paste),
            ("s", false) => Some(GridKeyAction::Review),
            ("z", true) => Some(GridKeyAction::RevertAll),
            ("g", false) => Some(GridKeyAction::NavigateForeignKey),
            ("backspace", false) | ("delete", false) => Some(GridKeyAction::SetNull),
            _ => None,
        };
    }
    match key {
        "enter" => Some(GridKeyAction::Edit),
        "escape" => Some(GridKeyAction::CancelOrRevert),
        "backspace" | "delete" => Some(GridKeyAction::ClearOrDelete),
        "left" => Some(GridKeyAction::Move(0, -1)),
        "right" => Some(GridKeyAction::Move(0, 1)),
        "up" => Some(GridKeyAction::Move(-1, 0)),
        "down" => Some(GridKeyAction::Move(1, 0)),
        _ => None,
    }
}

/// Maps a key press that reached the grid from inside the open cell editor.
/// Everything else must be swallowed so editing cannot move rows.
pub fn editor_key_action(key: &str) -> Option<EditorKeyAction> {
    match key {
        "enter" => Some(EditorKeyAction::Commit),
        "escape" => Some(EditorKeyAction::Cancel),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{editor_key_action, grid_key_action, EditorKeyAction, GridKeyAction};

    #[test]
    fn keymap_routes_canonical_grid_shortcuts_without_shadowing_plain_delete() {
        assert_eq!(
            grid_key_action("enter", false, false),
            Some(GridKeyAction::Edit)
        );
        assert_eq!(
            grid_key_action("s", true, false),
            Some(GridKeyAction::Review)
        );
        assert_eq!(
            grid_key_action("z", true, true),
            Some(GridKeyAction::RevertAll)
        );
        assert_eq!(
            grid_key_action("backspace", true, false),
            Some(GridKeyAction::SetNull)
        );
        assert_eq!(
            grid_key_action("delete", false, false),
            Some(GridKeyAction::ClearOrDelete)
        );
        assert_eq!(
            grid_key_action("backspace", false, false),
            Some(GridKeyAction::ClearOrDelete)
        );
        assert_eq!(grid_key_action("k", true, false), None);
        assert_eq!(grid_key_action("n", true, false), None);
        assert_eq!(grid_key_action("t", true, false), None);
        assert_eq!(grid_key_action("f", true, false), None);
        assert_eq!(grid_key_action("enter", true, false), None);
    }

    #[test]
    fn arrow_keys_move_one_cell_and_editor_keys_only_commit_or_cancel() {
        assert_eq!(
            grid_key_action("left", false, false),
            Some(GridKeyAction::Move(0, -1))
        );
        assert_eq!(
            grid_key_action("down", false, false),
            Some(GridKeyAction::Move(1, 0))
        );
        assert_eq!(
            grid_key_action("escape", false, false),
            Some(GridKeyAction::CancelOrRevert)
        );
        assert_eq!(editor_key_action("enter"), Some(EditorKeyAction::Commit));
        assert_eq!(editor_key_action("escape"), Some(EditorKeyAction::Cancel));
        assert_eq!(editor_key_action("a"), None);
    }
}
