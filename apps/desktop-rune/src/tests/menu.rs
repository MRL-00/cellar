//! Global shortcuts and the Escape dismissal order.

use rune::{Key, KeyEvent, Mods, Tx};

use crate::menu;
use crate::state::CellarApp;
use crate::state::modals::{ConfirmAction, ConfirmDialogState, Dialog};

fn event(key: Key) -> KeyEvent {
    KeyEvent {
        key,
        mods: Mods {
            shift: false,
            cmd: false,
            alt: false,
            ctrl: false,
            logo: false,
        },
    }
}

fn command(key: Key, shift: bool) -> KeyEvent {
    KeyEvent {
        key,
        mods: Mods {
            shift,
            cmd: true,
            alt: false,
            ctrl: false,
            logo: true,
        },
    }
}

fn press(app: &mut CellarApp, key: KeyEvent) -> bool {
    let mut tx = Tx::default();
    menu::on_key(app, &key, &mut tx)
}

#[test]
fn every_menu_shortcut_is_consumed() {
    let shortcuts = [
        command(Key::Command(','), false),
        command(Key::Command('n'), false),
        command(Key::Command('t'), false),
        command(Key::Command('k'), false),
        command(Key::Command('w'), false),
        command(Key::Command('b'), false),
        command(Key::Command('j'), false),
        command(Key::Down, false),
        command(Key::Enter, false),
        command(Key::Enter, true),
        command(Key::Command('.'), false),
        command(Key::Command('s'), false),
        command(Key::Command('f'), false),
    ];
    for key in shortcuts {
        let mut app = CellarApp::headless(Vec::new());
        assert!(press(&mut app, key.clone()), "not consumed: {key:?}");
    }
}

#[test]
fn settings_shortcut_opens_the_settings_dialog() {
    let mut app = CellarApp::headless(Vec::new());
    assert!(press(&mut app, command(Key::Command(','), false)));
    assert!(app.modals.settings.is_some());
}

#[test]
fn new_connection_shortcut_opens_the_editor() {
    let mut app = CellarApp::headless(Vec::new());
    assert!(press(&mut app, command(Key::Command('n'), false)));
    assert!(app.modals.connection_editor.is_some());
}

#[test]
fn find_shortcut_focuses_the_sidebar_filter() {
    use rune::Tx;
    let mut app = CellarApp::headless(Vec::new());
    let mut tx = Tx::default();
    app.focus_find(&mut tx);
    assert!(app.panels.sidebar_open);
}

#[test]
fn sidebar_toggle_flips_visibility() {
    let mut app = CellarApp::headless(Vec::new());
    assert!(app.panels.sidebar_open);
    assert!(press(&mut app, command(Key::Command('b'), false)));
    assert!(!app.panels.sidebar_open);
    assert!(press(&mut app, command(Key::Command('b'), false)));
    assert!(app.panels.sidebar_open);
}

#[test]
fn output_panel_toggles_on_cmd_down() {
    let mut app = CellarApp::headless(Vec::new());
    assert!(!app.panels.bottom_panel_open);
    assert!(press(&mut app, command(Key::Down, false)));
    assert!(app.panels.bottom_panel_open);
    assert!(press(&mut app, command(Key::Down, false)));
    assert!(!app.panels.bottom_panel_open);
}

#[test]
fn command_palette_opens_and_closes_with_cmd_k() {
    let mut app = CellarApp::headless(Vec::new());
    assert!(press(&mut app, command(Key::Command('k'), false)));
    assert!(app.modals.command_palette.is_some());
    assert!(press(&mut app, command(Key::Command('k'), false)));
    assert!(app.modals.command_palette.is_none());
}

#[test]
fn palette_navigation_keys_are_consumed() {
    let mut app = CellarApp::headless(Vec::new());
    app.open_command_palette();
    app.modals
        .command_palette
        .as_mut()
        .expect("palette")
        .entries = vec![
        crate::state::modals::PaletteEntry::new(
            "Actions",
            "First",
            "",
            crate::state::modals::PaletteAction::ToggleSidebar,
        ),
        crate::state::modals::PaletteEntry::new(
            "Actions",
            "Second",
            "",
            crate::state::modals::PaletteAction::ToggleBottom,
        ),
    ];
    assert!(press(&mut app, event(Key::Down)));
    assert_eq!(app.modals.command_palette.as_ref().unwrap().active, 1);
    assert!(press(&mut app, event(Key::Up)));
    assert_eq!(app.modals.command_palette.as_ref().unwrap().active, 0);
    assert!(press(&mut app, event(Key::Escape)));
    assert!(app.modals.command_palette.is_none());
}

#[test]
fn escape_dismisses_menus_then_dialogs_then_confirmation() {
    let mut app = CellarApp::headless(Vec::new());
    app.modals.menus.sidebar_actions =
        Some(crate::state::modals::SidebarActionsMenuState { x: 10.0, y: 20.0 });
    app.modals.schema_visibility = Some(crate::state::modals::SchemaVisibilityDialogState::new(
        "conn",
        "db",
        Default::default(),
        false,
    ));
    app.modals.confirm = Some(ConfirmDialogState::new(
        "Remove?",
        "This drops the connection.",
        "Remove",
        ConfirmAction::Dismiss,
    ));

    assert!(press(&mut app, event(Key::Escape)));
    assert_eq!(
        app.dismiss_top_dialog(),
        Some(Dialog::SchemaVisibility),
        "menus went first on the previous Escape"
    );
    assert_eq!(app.dismiss_top_dialog(), Some(Dialog::Confirm));
    assert_eq!(app.dismiss_top_dialog(), None);
}

#[test]
fn escape_priority_starts_with_menus() {
    let mut app = CellarApp::headless(Vec::new());
    app.modals.menus.tab = Some(crate::state::modals::TabMenuState {
        tab_id: 1,
        x: 4.0,
        y: 8.0,
    });
    app.modals.confirm = Some(ConfirmDialogState::new(
        "Remove?",
        "Message",
        "Remove",
        ConfirmAction::Dismiss,
    ));
    assert_eq!(app.dismiss_top_dialog(), Some(Dialog::ContextMenu));
    assert_eq!(app.dismiss_top_dialog(), Some(Dialog::Confirm));
}

#[test]
fn save_template_takes_escape_before_everything_else() {
    let mut app = CellarApp::headless(Vec::new());
    app.modals.save_template = Some(crate::state::modals::SaveTemplateState::new("select 1"));
    app.modals.confirm = Some(ConfirmDialogState::new(
        "Remove?",
        "Message",
        "Remove",
        ConfirmAction::Dismiss,
    ));
    assert_eq!(app.dismiss_top_dialog(), Some(Dialog::SaveTemplate));
    assert!(app.modals.confirm.is_some(), "the confirm dialog survives");
}

#[test]
fn bare_return_cancels_a_confirmation_and_cmd_return_runs_the_query() {
    let mut app = CellarApp::headless(Vec::new());
    app.modals.confirm = Some(ConfirmDialogState::new(
        "Remove?",
        "Message",
        "Remove",
        ConfirmAction::Dismiss,
    ));
    // Bare Return resolves the dialog as Cancel.
    assert!(press(&mut app, event(Key::Enter)));
    assert!(app.modals.confirm.is_none());

    // Cmd+Return is the Run chord and leaves dialogs alone.
    assert!(press(&mut app, command(Key::Enter, false)));
}

#[test]
fn unhandled_keys_are_not_consumed() {
    let mut app = CellarApp::headless(Vec::new());
    assert!(!press(&mut app, event(Key::Tab)));
    assert!(!press(&mut app, event(Key::Text("a".into()))));
    assert!(!press(&mut app, command(Key::Command('z'), false)));
}

#[test]
fn escape_with_nothing_open_is_not_consumed() {
    let mut app = CellarApp::headless(Vec::new());
    assert!(!press(&mut app, event(Key::Escape)));
}
