//! Tests for Settings' accent controls and the AI section's key controls.
//!
//! Kept beside `modals/tests.rs` rather than inside it: the overlay suite is at
//! its line budget, and these drive commands, not layout.

use rune::Runtime;

use crate::state::CellarApp;
use crate::{DEFAULT_SIZE, view};

fn render(app: CellarApp) -> Runtime<CellarApp> {
    let mut runtime = Runtime::new(app, view, DEFAULT_SIZE, rune::Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime
}

fn app_with(connections: Vec<cellar_core::driver::ConnectionConfig>) -> CellarApp {
    CellarApp::headless(connections)
}

#[test]
fn the_custom_accent_hex_field_applies_a_valid_colour() {
    let mut app = app_with(Vec::new());
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Appearance);
    let mut runtime = render(app);

    // Opening Settings mirrors the live accent into the hex draft.
    assert_eq!(
        runtime
            .state
            .modals
            .settings
            .as_ref()
            .expect("settings")
            .custom_accent_hex
            .text,
        runtime.state.preferences.accent,
    );

    // A swatch keeps the draft in step with the value it just applied.
    runtime.click("settings-accent-Teal");
    assert_eq!(runtime.state.preferences.accent, "#4dd4d4");
    assert_eq!(
        runtime
            .state
            .modals
            .settings
            .as_ref()
            .expect("settings")
            .custom_accent_hex
            .text,
        "#4dd4d4"
    );

    // A hand-typed value applies through the same command.
    runtime
        .state
        .modals
        .settings
        .as_mut()
        .expect("settings")
        .custom_accent_hex
        .replace_text("#112233".to_owned());
    runtime.frame(0.0);
    runtime.click("settings-accent-apply");
    assert_eq!(runtime.state.preferences.accent, "#112233");
    assert!(
        (runtime.state.theme.palette.accent.r - 0x11 as f32 / 255.0).abs() < 0.01,
        "the palette rebuilt from the new accent"
    );
}

#[test]
fn an_incomplete_accent_hex_is_ignored() {
    let mut app = app_with(Vec::new());
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Appearance);
    let before = app.preferences.accent.clone();
    let mut runtime = render(app);

    for draft in ["#1122", "112233", "#gggggg", "", "#1122334"] {
        runtime
            .state
            .modals
            .settings
            .as_mut()
            .expect("settings")
            .custom_accent_hex
            .replace_text(draft.to_owned());
        runtime.frame(0.0);
        runtime.click("settings-accent-apply");
        assert_eq!(
            runtime.state.preferences.accent, before,
            "{draft:?} is not a complete #RRGGBB, so nothing is written"
        );
    }

    assert_eq!(CellarApp::parse_accent("#112233"), Some("#112233".into()));
    assert_eq!(CellarApp::parse_accent("112233"), None, "the # is required");
    assert_eq!(CellarApp::parse_accent("#AABBCC"), Some("#aabbcc".into()));
    assert_eq!(CellarApp::parse_accent("#12345"), None);
}

#[test]
fn the_ai_key_commands_require_a_draft_and_write_through_the_keychain() {
    let mut app = app_with(Vec::new());
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Ai);

    // Nothing typed: the command explains itself instead of spawning a write.
    app.save_ai_key();
    let settings = app.modals.settings.as_ref().expect("settings");
    assert!(matches!(settings.ai_message, Some(Err(_))));
    assert!(!app.ai.models_loading);

    // A draft starts the keychain write and the model refresh.
    app.modals
        .settings
        .as_mut()
        .expect("settings")
        .ai_key
        .replace_text("sk-test".to_owned());
    app.save_ai_key();
    assert!(app.ai.models_loading);

    // Clearing drops the cached models and model choice with the key.
    app.ai.configured = true;
    app.ai
        .models
        .push(cellar_app_core::domain::ai_config::AiModel {
            id: "gemini-2.5-pro".into(),
            label: "Gemini 2.5 Pro".into(),
        });
    app.clear_ai_key();
    assert!(!app.ai.configured);
    assert!(app.ai.models.is_empty());
    assert!(app.ai.config.model_id.is_none());
}

#[test]
fn the_ai_settings_expose_real_save_and_clear_key_controls() {
    let mut app = app_with(Vec::new());
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Ai);
    app.ai.configured = true;
    app.modals
        .settings
        .as_mut()
        .expect("settings")
        .ai_key
        .replace_text("sk-draft".to_owned());
    let runtime = render(app);

    // A typed draft makes Save live; a stored key makes Clear live.
    assert!(runtime.find("settings-ai-save-key").is_some());
    assert!(runtime.find("settings-ai-clear-key").is_some());
    let labels: Vec<String> = runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.text)
        .collect();
    assert!(
        labels
            .iter()
            .any(|label| label.contains("a key is stored for this provider")),
        "the section reports the keychain state: {labels:?}"
    );
}

/// Every text the last frame painted, for label assertions.
fn texts(runtime: &Runtime<CellarApp>) -> Vec<String> {
    runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.text)
        .collect()
}

#[test]
fn the_ai_section_offers_every_provider_and_the_key_controls() {
    let mut app = app_with(Vec::new());
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Ai);
    let runtime = render(app);

    // Six provider cards, as the GPUI client shows them; the three with no
    // transport are drawn disabled rather than hidden.
    for key in [
        "settings-provider-Google",
        "settings-provider-Anthropic",
        "settings-provider-OpenAI",
        "settings-provider-DeepSeek",
        "settings-provider-Local",
        "settings-provider-Custom",
    ] {
        assert!(runtime.find(key).is_some(), "{key} is in the AI section");
    }
    for key in [
        "settings-ai-key",
        "settings-ai-refresh",
        "settings-ai-clear-thread",
        "settings-ai-clear-key",
    ] {
        assert!(runtime.find(key).is_some(), "{key} is in the AI section");
    }
    let labels = texts(&runtime);
    assert!(
        labels.iter().any(|label| label == "soon"),
        "unavailable providers advertise themselves: {labels:?}"
    );
    assert!(
        labels
            .iter()
            .any(|label| label == "Add an API key above to discover available models."),
        "the empty model list explains itself: {labels:?}"
    );
}

#[test]
fn the_keymap_section_lists_every_group_and_shortcut() {
    let mut app = app_with(Vec::new());
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Keymap);
    let runtime = render(app);

    for key in [
        "settings-keymap-preset-Cellar",
        "settings-keymap-preset-DataGrip",
        "settings-keymap-preset-VS Code",
        "settings-keymap-preset-Linear",
    ] {
        assert!(runtime.find(key).is_some(), "{key} is in the preset track");
    }
    let labels = texts(&runtime);
    for expected in [
        "Workspace",
        "Editor",
        "Grid",
        "Command palette",
        "Close tab",
        "Show schema for symbol",
        "Revert all pending",
        "Set NULL",
    ] {
        assert!(
            labels.iter().any(|label| label == expected),
            "{expected} is listed: {labels:?}"
        );
    }
}
