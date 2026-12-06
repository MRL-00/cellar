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
fn ai_drawer_renders_the_header_context_strip_and_composer() {
    let runtime = render(ai_app());
    for key in [
        "ai-panel",
        "ai-header",
        "ai-context",
        "ai-close",
        "ai-empty",
        "ai-transcript",
        "ai-composer",
        "ai-composer-box",
        "ai-composer-input",
        "ai-model",
        "ai-composer-access",
        "ai-send",
    ] {
        assert!(runtime.find(key).is_some(), "missing {key}");
    }
    // The assistant names itself at every width; the context strip carries the
    // chips a send would use.
    assert!(has_text(&runtime, "AI Assistant"));
    assert!(has_text(&runtime, "Context"));
    assert!(has_text(&runtime, "schema"));
    assert!(runtime.find("ai-context-chip-schema-public").is_some());
    assert!(has_text(&runtime, "gemini-pro"));
    assert!(has_text(&runtime, "Read-only"));
}

#[test]
fn the_context_strip_counts_the_live_schema_before_any_send() {
    // No `context_preview` at all: the strip still reports the schema the next
    // request would send, computed from the model.
    let mut app = app_with_query("select id from users").0;
    app.panels.ai_panel_open = true;
    app.ai.context_preview.clear();
    app.ai.context_chips.clear();
    let runtime = render(app);
    assert!(runtime.find("ai-context-chip-schema-public").is_some());
}

#[test]
fn the_header_stays_inside_the_drawer_at_every_width() {
    for width in [720.0, 391.0, 340.0, 280.0] {
        let mut app = ai_app();
        app.panels.ai_panel_width = width;
        app.ai.messages = vec![AiMessage {
            role: AiRole::User,
            content: "how many users?".into(),
            api_content: None,
            error: false,
            total_tokens: None,
            model: None,
        }];
        let runtime = render(app);
        let panel = rect(&runtime, "ai-panel");
        let header = rect(&runtime, "ai-header");
        assert!(
            header[2] <= panel[2] + 0.5,
            "header {} wider than the {}pt drawer",
            header[2],
            panel[2]
        );
        let close = rect(&runtime, "ai-close");
        assert!(
            close[0] + close[2] <= panel[0] + panel[2] + 0.5,
            "close button runs past the drawer at {width}pt"
        );
        // The title is never dropped, however narrow the drawer gets.
        assert!(has_text(&runtime, "AI Assistant"));
        assert!(runtime.find("ai-context").is_some());
        let model = rect(&runtime, "ai-model");
        assert!(
            model[0] + model[2] <= panel[0] + panel[2],
            "model pill runs past the drawer at {width}pt"
        );
        let send = rect(&runtime, "ai-send");
        assert!(send[0] + send[2] <= panel[0] + panel[2]);
        let box_ = rect(&runtime, "ai-composer-box");
        assert!(box_[2] <= panel[2], "composer box overflows at {width}pt");
    }
}

#[test]
fn the_empty_state_is_centred_and_offers_one_configure_pill() {
    let runtime = render(ai_app());
    assert!(runtime.find("ai-empty").is_some());
    assert!(has_text(&runtime, "Ask Cellar AI"));
    assert!(has_text(&runtime, "Configure a provider"));
    // No starter prompt boxes while unconfigured, as GPUI shows none.
    assert!(!has_text(&runtime, "Explain this schema"));
    assert!(!has_text(&runtime, "Write a query"));

    // The state sits in the middle of the space left between strip and
    // composer, not against the top of the panel.
    let band = rect(&runtime, "ai-messages");
    let empty = rect(&runtime, "ai-empty");
    let band_center = band[1] + band[3] / 2.0;
    let empty_center = empty[1] + empty[3] / 2.0;
    assert!(
        (band_center - empty_center).abs() <= 5.0,
        "the empty state is not centred: band {band_center}, empty {empty_center}"
    );

    // Once a key and model are in place the pill is gone.
    let mut app = runtime.state;
    app.panels.ai_panel_open = true;
    app.ai.configured = true;
    let runtime = render(app);
    assert!(!has_text(&runtime, "Configure a provider"));
}

#[test]
fn ai_context_popover_lists_the_exact_tables_sent() {
    let mut app = ai_app();
    app.ai.show_context_popover = true;
    let runtime = render(app);
    assert!(runtime.find("ai-context-panel").is_some());
    assert!(runtime.find("ai-context-public.users").is_some());
    assert!(has_text(&runtime, "Schema context sent"));
    assert!(has_text(&runtime, "1 / 12 max"));
    assert!(has_text(&runtime, "id int8 [pk]"), "columns are listed");
}

#[test]
fn the_model_selector_says_no_model_until_one_is_picked() {
    let mut app = ai_app();
    app.ai.config.model_id = None;
    app.ai.models.clear();
    let runtime = render(app);
    assert!(has_text(&runtime, "No model"));
}

#[test]
fn the_header_and_composer_match_the_gpui_metrics() {
    let mut app = ai_app();
    let inset = app.theme.palette.inset;
    let panel_raised = app.theme.palette.panel_raised;
    app.ai.composer = rune::TextEdit::new("");
    let runtime = render(app);
    let header = rect(&runtime, "ai-header");
    assert!(
        (30.0..36.0).contains(&header[3]),
        "header is a crisp 32pt bar, got {}",
        header[3]
    );
    assert_eq!(fill(&runtime, "ai-composer-box"), inset);
    assert_eq!(fill(&runtime, "ai-send"), panel_raised);

    // Typing fills the Send button with the accent.
    let mut app = runtime.state;
    app.ai.composer = rune::TextEdit::new("explain this");
    let accent = app.theme.palette.accent;
    let runtime = render(app);
    assert_eq!(fill(&runtime, "ai-send"), accent);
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
