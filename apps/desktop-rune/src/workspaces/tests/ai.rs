//! The AI chat drawer.

use super::*;

use cellar_app_core::domain::ai_config::AiProvider;
use cellar_app_core::domain::ai_message::{AiMessage, AiRole};

fn ai_app() -> CellarApp {
    let mut app = app_with_query("select id from users").0;
    app.panels.ai_panel_open = true;
    app.ai.config.provider = AiProvider::Google;
    app.ai.config.model_id = Some("gemini-pro".into());
    app.ai.context_preview =
        "Engine: postgres\nConnection: Local\nDatabase: app\n\npublic.users (\n  id int8 [pk]\n)"
            .into();
    app.ai.context_chips = vec!["table: public.users".into()];
    app
}

#[test]
fn ai_drawer_renders_the_header_composer_and_context_chip() {
    let runtime = render(ai_app());
    for key in [
        "ai-panel",
        "ai-header",
        "ai-provider",
        "ai-model",
        "ai-context",
        "ai-close",
        "ai-transcript",
        "ai-composer",
        "ai-composer-input",
        "ai-send",
    ] {
        assert!(runtime.find(key).is_some(), "missing {key}");
    }
    assert!(has_text(&runtime, "Google"));
    assert!(has_text(&runtime, "gemini-pro"));
    assert!(has_text(&runtime, "1 tables"));
    assert!(has_text(&runtime, "Read-only"));
}

#[test]
fn ai_context_popover_lists_the_exact_tables_sent() {
    let mut app = ai_app();
    app.ai.show_context_popover = true;
    let runtime = render(app);
    assert!(runtime.find("ai-context-popover").is_some());
    assert!(runtime.find("ai-context-public.users").is_some());
    assert!(has_text(&runtime, "Schema context sent"));
    assert!(has_text(&runtime, "1 / 12 max"));
}

#[test]
fn ai_replies_render_markdown_and_sql_cards_with_actions() {
    let mut app = ai_app();
    app.ai.messages = vec![
        AiMessage {
            role: AiRole::User,
            content: "how many users?".into(),
            api_content: None,
            error: false,
            total_tokens: None,
            model: None,
        },
        AiMessage {
            role: AiRole::Model,
            content: "Count them:\n```sql\nselect count(*) from users\n```\nThat works.".into(),
            api_content: None,
            error: false,
            total_tokens: Some(12),
            model: Some("gemini-pro".into()),
        },
    ];
    let runtime = render(app);
    assert!(runtime.find("ai-message-0").is_some());
    assert!(runtime.find("ai-message-1").is_some());
    assert!(runtime.find("ai-code-1-1").is_some());
    assert!(runtime.find("ai-copy-1-1").is_some());
    assert!(runtime.find("ai-insert-1-1").is_some());
    assert!(runtime.find("ai-run-1-1").is_some());
    assert!(has_text(&runtime, "SQL"));
    assert!(has_text(&runtime, "select count(*) from users"));
    assert!(has_text(&runtime, "12 tokens"));
}

#[test]
fn streaming_shows_a_stop_button_and_errors_are_tinted() {
    let mut app = ai_app();
    app.ai.streaming = true;
    app.ai.error = Some("No API key for Google".into());
    app.ai.messages = vec![AiMessage {
        role: AiRole::Model,
        content: "partial".into(),
        api_content: None,
        error: true,
        total_tokens: None,
        model: None,
    }];
    let runtime = render(app);
    assert!(runtime.find("ai-stop").is_some());
    assert!(runtime.find("ai-streaming").is_some());
    assert!(has_text(&runtime, "No API key for Google"));
}
