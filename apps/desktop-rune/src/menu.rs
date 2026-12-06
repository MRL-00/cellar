//! The native menu bar and the global shortcut handler.
//!
//! Both funnel into the same [`CellarApp`] commands, so a menu pick and a key
//! press can never drift apart. Menu items use `keys_first()` so a focused text
//! field sees the chord first, exactly as it would without a menu.

use rune::{App, Key, KeyEvent, MenuItem, Shortcut, Tx};

use crate::state::workspace_ui::tab_key;
use crate::state::{CellarApp, modals};

/// Parse a shortcut, ignoring anything the platform refuses so a missing
/// accelerator never blocks the menu item itself.
fn shortcut(text: &str) -> Option<Shortcut> {
    text.parse::<Shortcut>().ok()
}

/// Install Cellar's menu bar: Cellar, File, Edit, View, Window, Help.
pub fn apply_menus(mut app: App<CellarApp>) -> App<CellarApp> {
    // Cellar (app menu)
    app = app.menu_item(MenuItem::about("About Cellar", about).keys_first());
    app = app.menu_item(with_key(MenuItem::new("Settings…", settings), "cmd+,"));
    app = app.menu_item(MenuItem::separator());
    app =
        app.menu_item(with_key(MenuItem::new("Hide Cellar", unsupported), "cmd+h").enabled(false));
    app = app
        .menu_item(with_key(MenuItem::new("Hide Others", unsupported), "cmd+alt+h").enabled(false));
    app = app.menu_item(MenuItem::new("Show All", unsupported).enabled(false));
    app = app.menu_item(MenuItem::separator());
    app = app.menu_item(with_key(MenuItem::new("Quit Cellar", quit), "cmd+q"));

    // File
    app = app
        .menu_item(with_key(MenuItem::new("New Connection", new_connection), "cmd+n").menu("File"));
    app = app.menu_item(with_key(MenuItem::new("New Query", new_query), "cmd+t").menu("File"));
    app = app.menu_item(MenuItem::separator().menu("File"));
    app = app.menu_item(with_key(MenuItem::new("Close Tab", close_tab), "cmd+w").menu("File"));
    app = app.menu_item(
        with_key(
            MenuItem::new("Reopen Closed Tab", reopen_closed_tab),
            "cmd+shift+t",
        )
        .menu("File"),
    );
    app = app.menu_item(MenuItem::separator().menu("File"));
    app = app.menu_item(
        MenuItem::new("Run Statement", run_query)
            .keys_first()
            .menu("File"),
    );
    app = app.menu_item(
        MenuItem::new("Run All", run_query_all)
            .keys_first()
            .menu("File"),
    );
    app = app.menu_item(
        MenuItem::new("Cancel Query", cancel_query)
            .keys_first()
            .menu("File"),
    );

    // Edit (Rune adds Undo/Redo/Cut/Copy/Paste/Select All to this menu).
    app = app.menu_item(
        with_key(MenuItem::new("Find", find), "cmd+f")
            .keys_first()
            .menu("Edit"),
    );

    // View
    app = app.menu_item(
        with_key(MenuItem::new("Command Palette", command_palette), "cmd+k")
            .keys_first()
            .menu("View"),
    );
    app = app.menu_item(MenuItem::separator().menu("View"));
    app = app.menu_item(
        with_key(MenuItem::new("Toggle Sidebar", toggle_sidebar), "cmd+b")
            .keys_first()
            .menu("View"),
    );
    app = app.menu_item(
        with_key(MenuItem::new("Toggle AI Panel", toggle_ai_panel), "cmd+j")
            .keys_first()
            .menu("View"),
    );
    app = app.menu_item(
        with_key(
            MenuItem::new("Toggle Output Panel", toggle_bottom_panel),
            "cmd+down",
        )
        .keys_first()
        .menu("View"),
    );
    app = app.menu_item(
        with_key(MenuItem::new("Review Changes", review_changes), "cmd+s")
            .keys_first()
            .menu("View"),
    );

    // Window
    app = app.menu_item(with_key(MenuItem::new("Minimize", minimize), "cmd+m").menu("Window"));
    app = app.menu_item(MenuItem::new("Zoom", zoom).menu("Window"));
    app = app.menu_item(MenuItem::separator().menu("Window"));
    app = app.menu_item(
        MenuItem::new("Bring All to Front", raise)
            .enabled(false)
            .menu("Window"),
    );

    // Help
    app = app.menu_item(MenuItem::new("GitHub", open_github).menu("Help"));
    app = app.menu_item(MenuItem::new("Changelog", open_changelog).menu("Help"));

    app
}

fn with_key<S>(item: MenuItem<S>, keys: &str) -> MenuItem<S> {
    match shortcut(keys) {
        Some(shortcut) => item.key_equivalent(shortcut).keys_first(),
        None => item,
    }
}

// ---------------------------------------------------------------------------------------------
// Menu commands
// ---------------------------------------------------------------------------------------------

fn about(app: &mut CellarApp, _: &mut Tx) {
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::About);
}

fn settings(app: &mut CellarApp, _: &mut Tx) {
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Appearance);
}

/// AppKit-only menu commands Rune does not expose are installed disabled.
fn unsupported(_: &mut CellarApp, _: &mut Tx) {}

fn quit(app: &mut CellarApp, tx: &mut Tx) {
    app.write_session_now();
    tx.quit();
}

fn new_connection(app: &mut CellarApp, _: &mut Tx) {
    app.open_connection_editor(None);
}

fn new_query(app: &mut CellarApp, _: &mut Tx) {
    app.new_query();
}

fn close_tab(app: &mut CellarApp, _: &mut Tx) {
    app.close_active_tab();
}

fn reopen_closed_tab(app: &mut CellarApp, _: &mut Tx) {
    app.reopen_closed_tab();
}

fn run_query(app: &mut CellarApp, _: &mut Tx) {
    if let Some(id) = app.active_tab_id() {
        app.spawn_run_query(id);
    }
}

fn run_query_all(app: &mut CellarApp, _: &mut Tx) {
    if let Some(id) = app.active_tab_id() {
        app.spawn_run_query_all(id);
    }
}

fn cancel_query(app: &mut CellarApp, _: &mut Tx) {
    if let Some(id) = app.active_tab_id() {
        app.spawn_cancel_query(id);
    }
}

fn find(app: &mut CellarApp, tx: &mut Tx) {
    app.focus_find(tx);
}

fn command_palette(app: &mut CellarApp, _: &mut Tx) {
    app.toggle_command_palette();
}

fn toggle_sidebar(app: &mut CellarApp, _: &mut Tx) {
    app.toggle_sidebar();
}

fn toggle_ai_panel(app: &mut CellarApp, _: &mut Tx) {
    app.toggle_ai_panel();
}

fn toggle_bottom_panel(app: &mut CellarApp, _: &mut Tx) {
    app.toggle_bottom_panel();
}

fn review_changes(app: &mut CellarApp, _: &mut Tx) {
    app.review_pending_changes();
}

fn minimize(_: &mut CellarApp, tx: &mut Tx) {
    tx.minimize();
}

fn zoom(_: &mut CellarApp, tx: &mut Tx) {
    tx.toggle_maximized();
}

fn raise(_: &mut CellarApp, _: &mut Tx) {}

fn open_github(_: &mut CellarApp, tx: &mut Tx) {
    let _ = tx.open_url("https://github.com/MRL-00/cellar");
}

fn open_changelog(_: &mut CellarApp, tx: &mut Tx) {
    let _ = tx.open_url("https://github.com/MRL-00/cellar/releases");
}

// ---------------------------------------------------------------------------------------------
// Keyboard
// ---------------------------------------------------------------------------------------------

/// Global shortcuts plus Escape dismissal, run for keys no focused control took.
pub fn on_key(app: &mut CellarApp, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if palette_key(app, ev, tx) {
        return true;
    }
    if confirm_key(app, ev) {
        return true;
    }
    if commit_key(app, ev) {
        return true;
    }
    if ev.mods.cmd {
        return command_key(app, ev, tx);
    }
    if matches!(ev.key, Key::Escape) {
        return escape(app);
    }
    false
}

fn command_key(app: &mut CellarApp, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let shift = ev.mods.shift;
    match &ev.key {
        Key::Command(',') => settings(app, tx),
        Key::Command('n') if !shift => new_connection(app, tx),
        Key::Command('t') if !shift => new_query(app, tx),
        Key::Command('w') if !shift => close_tab(app, tx),
        Key::Command('t') if shift => reopen_closed_tab(app, tx),
        Key::Command('k') if !shift => command_palette(app, tx),
        Key::Command('b') if !shift => toggle_sidebar(app, tx),
        Key::Command('j') if !shift => toggle_ai_panel(app, tx),
        Key::Command('.') => cancel_query(app, tx),
        Key::Command('s') if !shift => review_changes(app, tx),
        Key::Command('f') if !shift => find(app, tx),
        Key::Down if !shift => toggle_bottom_panel(app, tx),
        Key::Enter if shift => run_query_all(app, tx),
        Key::Enter => run_query(app, tx),
        _ => return false,
    }
    true
}

/// Escape closes one layer, highest priority first.
fn escape(app: &mut CellarApp) -> bool {
    if app.dismiss_top_dialog().is_some() {
        return true;
    }
    if app.ai.show_context_popover || app.ai.provider_dropdown_open || app.ai.model_dropdown_open {
        app.dismiss_table_dropdowns();
        return true;
    }
    if let Some(id) = app.active_tab_id()
        && let Some(editor) = app.query_editors.get_mut(&tab_key(id))
    {
        if editor.completion_open {
            editor.completion_open = false;
            return true;
        }
        if editor.error_message.is_some() {
            editor.clear_diagnostics();
            return true;
        }
    }
    false
}

fn palette_key(app: &mut CellarApp, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if app.modals.command_palette.is_none() {
        return false;
    }
    match ev.key {
        Key::Escape => {
            app.modals.command_palette = None;
            true
        }
        Key::Up => {
            if let Some(palette) = app.modals.command_palette.as_mut() {
                palette.step(-1);
            }
            true
        }
        Key::Down => {
            if let Some(palette) = app.modals.command_palette.as_mut() {
                palette.step(1);
            }
            true
        }
        Key::Enter => {
            let action = app.modals.command_palette.as_ref().and_then(|palette| {
                let visible = palette.visible();
                visible
                    .get(palette.active.min(visible.len().saturating_sub(1)))
                    .map(|entry| entry.action.clone())
            });
            if let Some(action) = action {
                app.run_palette_action(action, tx);
            } else {
                app.modals.command_palette = None;
            }
            true
        }
        _ => false,
    }
}

/// A bare Return cancels: the dialog autofocuses Cancel, as AppKit dialogs do.
fn confirm_key(app: &mut CellarApp, ev: &KeyEvent) -> bool {
    if app.modals.confirm.is_none() || ev.mods.cmd || ev.mods.shift || ev.mods.alt {
        return false;
    }
    if matches!(ev.key, Key::Enter) {
        app.modals.confirm = None;
        return true;
    }
    false
}

/// Return in the review dialog commits, because every change is already listed.
///
/// This is the same entry point the footer's Execute button uses, so a Return on
/// a PROD-tagged connection raises the confirmation dialog instead of executing.
fn commit_key(app: &mut CellarApp, ev: &KeyEvent) -> bool {
    if app.modals.confirm.is_some() {
        return false;
    }
    let Some(review) = app.modals.commit_review.as_ref() else {
        return false;
    };
    if review.preview.is_none() || review.committing {
        return false;
    }
    if matches!(ev.key, Key::Enter) && !ev.mods.cmd && !ev.mods.shift && !ev.mods.alt {
        crate::modals::execute_commit_action(app);
        return true;
    }
    false
}

/// The dialogs a save-template overlay can be in, for the shell's status text.
pub fn is_modal_open(app: &CellarApp) -> bool {
    app.modals.any_open()
}

/// The palette's current selection, for the overlay renderer.
pub fn palette_selection(app: &CellarApp) -> Option<modals::PaletteAction> {
    let palette = app.modals.command_palette.as_ref()?;
    let visible = palette.visible();
    visible
        .get(palette.active.min(visible.len().saturating_sub(1)))
        .map(|entry| entry.action.clone())
}
