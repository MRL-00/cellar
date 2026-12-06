//! The AI Assistant settings: provider cards, authentication, the key, models,
//! and the danger zone.
//!
//! Mirrors `settings_ai.rs` from the GPUI client. Providers without a transport
//! in this build are drawn disabled with a `soon` tag rather than hidden, and
//! ChatGPT subscription access says it is unavailable instead of offering a
//! sign-in that cannot finish.

use super::settings_sections::{readonly, section_block, section_intro, separator, setting_row};
use super::*;
use cellar_app_core::domain::ai_config::AiProvider;

/// Every provider the GPUI client offers. Anthropic, Local, and Custom have no
/// transport in this build yet, so their cards stay visible but disabled with a
/// `soon` tag rather than pretending to work.
const PROVIDERS: [(&str, &str, Option<AiProvider>); 6] = [
    ("Google", "gemini-* family", Some(AiProvider::Google)),
    ("Anthropic", "claude-* family", None),
    ("OpenAI", "GPT + ChatGPT", Some(AiProvider::Openai)),
    ("DeepSeek", "V4 Flash + Pro", Some(AiProvider::Deepseek)),
    ("Local", "Ollama, LM Studio", None),
    ("Custom", "OpenAI-compatible URL", None),
];

pub(super) fn ai_settings(app: &CellarApp, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    let config = &app.ai.config;
    let endpoint = match config.provider {
        AiProvider::Google => "https://generativelanguage.googleapis.com/v1beta",
        AiProvider::Openai => "https://api.openai.com/v1",
        AiProvider::Deepseek => "https://api.deepseek.com",
    };
    let settings = app.modals.settings.as_ref();
    let chatgpt = config.openai_chatgpt;
    let has_draft = settings.is_some_and(|settings| !settings.ai_key.text.trim().is_empty());
    let can_save = has_draft && !app.ai.models_loading;

    // --- Provider cards -----------------------------------------------------
    let mut providers = row()
        .w_full()
        .flex_wrap()
        .gap(p.px(4.))
        .key("settings-providers");
    for (label, sub, provider) in PROVIDERS {
        let enabled = provider.is_some();
        let active = provider.is_some_and(|provider| config.provider == provider);
        let mut card = col()
            .key(format!("settings-provider-{label}"))
            .w(p.px(150.))
            .h(p.px(48.))
            .justify_center()
            .gap(p.px(1.))
            .px(p.px(8.))
            .radius(p.px(5.))
            .border(1.0, if active { p.accent } else { p.border_strong })
            .fill(if active { p.inset } else { p.panel_raised })
            .opacity(if enabled { 1.0 } else { 0.55 })
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(p.px(4.))
                    .child(
                        text(label)
                            .font(TextStyle::new(p.px(12.), 500.))
                            .color(p.fg)
                            .grow(1.0),
                    )
                    .children(enabled.then(|| {
                        if active {
                            tag("", p.accent, p.accent, p).child(
                                icon(&crate::assets::CHECK, p.px(9.))
                                    .color(p.accent_fg)
                                    .a11y_hidden(),
                            )
                        } else {
                            tag("", p.inset, p.inset, p)
                        }
                    }))
                    .children((!enabled).then(|| tag("soon", p.inset, p.fg_muted, p))),
            )
            .child(
                text(sub)
                    .font(TextStyle::new(p.px(10.5), 400.).mono())
                    .color(if active { p.accent } else { p.fg_muted }),
            );
        if let Some(provider) = provider {
            card = card.on_press(move |app: &mut CellarApp| app.select_ai_provider(provider));
        }
        providers = providers.child(card);
    }

    // --- Authentication (OpenAI only) ---------------------------------------
    let mut authentication = None;
    if config.provider == AiProvider::Openai {
        let mut cards = row().items_center().gap(p.px(4.));
        cards = cards.child(
            auth_card(
                "settings-ai-auth-key",
                "API key",
                "OpenAI Platform billing",
                !chatgpt,
                p,
            )
            .on_press(|app: &mut CellarApp| {
                app.ai.config.openai_chatgpt = false;
                app.persist_ai_config();
            }),
        );
        // ChatGPT subscription access needs the Codex OAuth runtime, which this
        // build does not wire up: the card stays visible and disabled.
        cards = cards.child(auth_card(
            "settings-ai-auth-chatgpt",
            "ChatGPT",
            "Subscription access · sign-in not available yet",
            chatgpt,
            p,
        ));
        if chatgpt {
            cards = cards.child(
                ui::button(
                    "settings-ai-auth-use-key",
                    "Use API key instead",
                    ButtonKind::DangerOutline,
                    true,
                    p,
                )
                .on_press(|app: &mut CellarApp| {
                    app.ai.config.openai_chatgpt = false;
                    app.persist_ai_config();
                }),
            );
        }
        authentication = Some(cards);
    }

    // --- Key -----------------------------------------------------------------
    let mut key_row = row().items_center().gap(p.px(4.));
    if let Some(settings) = settings {
        key_row = key_row.child(ui::field_box(
            ui::input(
                &settings.ai_key,
                if settings.ai_key_visible {
                    "Paste the provider key"
                } else {
                    "••••••••••••"
                },
                true,
                p,
            )
            .revealed(settings.ai_key_visible)
            .on_edit(|app: &mut CellarApp| {
                &mut app.modals.settings.as_mut().expect("settings").ai_key
            })
            .build(k)
            .key("settings-ai-key")
            .grow(1.0),
            p,
        ));
    }
    key_row = key_row
        .child(
            ui::icon_action(
                "settings-ai-key-reveal",
                if settings.is_some_and(|settings| settings.ai_key_visible) {
                    &crate::assets::EYE_OFF
                } else {
                    &crate::assets::EYE
                },
                p.fg_muted,
                p,
            )
            .on_press(|app: &mut CellarApp| {
                let settings = app.modals.settings.as_mut().expect("settings");
                settings.ai_key_visible = !settings.ai_key_visible;
            }),
        )
        .child(ui::press_if(
            can_save,
            ui::button(
                "settings-ai-save-key",
                if app.ai.models_loading {
                    "saving…"
                } else {
                    "save"
                },
                ButtonKind::Secondary,
                can_save,
                p,
            ),
            |app: &mut CellarApp| app.save_ai_key(),
        ));
    let key_status = row().items_center().gap(p.px(4.)).child(ui::status_line(
        if app.ai.configured {
            "✓ key configured · a key is stored for this provider"
        } else {
            "no key configured · paste a key and save"
        },
        if app.ai.configured {
            p.insert
        } else {
            p.fg_muted
        },
        p,
    ));
    let key_control = col()
        .w_full()
        .gap(p.px(2.))
        .child(key_row)
        .child(key_status);
    // The last save's outcome, success or failure, in the section itself.
    let key_control = key_control.children(settings.and_then(|settings| {
        settings.ai_message.as_ref().map(|message| {
            let (body, colour) = match message {
                Ok(body) => (body.clone(), p.insert),
                Err(body) => (body.clone(), p.prod),
            };
            ui::status_line(body, colour, p)
        })
    }));

    // --- Models --------------------------------------------------------------
    let mut model_control = col().w_full().gap(p.px(4.));
    model_control = model_control.child(
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(p.px(8.))
            .child(ui::hint(
                if app.ai.models_loading {
                    "loading models…".to_owned()
                } else {
                    format!("{} models available", app.ai.models.len())
                },
                p,
            ))
            .child(ui::press_if(
                app.ai.configured && !app.ai.models_loading,
                ui::button(
                    "settings-ai-refresh",
                    "refresh",
                    ButtonKind::Secondary,
                    app.ai.configured && !app.ai.models_loading,
                    p,
                ),
                |app: &mut CellarApp| app.refresh_ai_models(),
            )),
    );
    if let Some(error) = app.ai.error.clone() {
        model_control = model_control.child(
            row()
                .w_full()
                .px(p.px(8.))
                .py(p.px(5.))
                .radius(p.px(4.))
                .border(1.0, p.prod)
                .child(ui::status_line(error, p.prod, p)),
        );
    }
    if app.ai.models.is_empty() && app.ai.error.is_none() {
        model_control = model_control.child(
            row()
                .w_full()
                .px(p.px(8.))
                .py(p.px(8.))
                .radius(p.px(4.))
                .border(1.0, p.border_strong)
                .child(ui::hint(
                    "Add an API key above to discover available models.",
                    p,
                )),
        );
    }
    for model in app.ai.models.iter().take(12) {
        let active = config.model_id.as_deref() == Some(model.id.as_str());
        let id = model.id.clone();
        model_control = model_control.child(
            row()
                .key(format!("settings-model-{}", model.id))
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(8.))
                .py(p.px(4.))
                .radius(p.px(4.))
                .border(1.0, if active { p.accent } else { p.border })
                .fill(if active { p.inset } else { p.panel_raised })
                .hover_fill(if active { p.inset } else { p.panel })
                .on_press(move |app: &mut CellarApp| app.select_ai_model(id.clone()))
                .child(radio_dot(active, p))
                .child(
                    text(model.id.clone())
                        .font(TextStyle::new(p.px(12.), 400.).mono())
                        .color(p.fg)
                        .grow(1.0),
                )
                .child(
                    text(model.label.clone())
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                ),
        );
    }

    // --- Rows ----------------------------------------------------------------
    let mut rows = vec![setting_row("Provider", None, providers, p)];
    if let Some(authentication) = authentication {
        rows.push(setting_row(
            "Authentication",
            Some("choose API billing or ChatGPT subscription access"),
            authentication,
            p,
        ));
    }
    if config.provider == AiProvider::Deepseek {
        rows.push(setting_row(
            "Thinking mode",
            Some("use DeepSeek's reasoning mode for more complex requests"),
            row()
                .items_center()
                .gap(p.px(8.))
                .child(
                    ui::toggle("settings-ai-thinking", config.deepseek_thinking, p).on_press(
                        |app: &mut CellarApp| {
                            app.ai.config.deepseek_thinking = !app.ai.config.deepseek_thinking;
                            app.persist_ai_config();
                        },
                    ),
                )
                .child(ui::hint(
                    if config.deepseek_thinking {
                        "enabled"
                    } else {
                        "disabled"
                    },
                    p,
                )),
            p,
        ));
    }
    rows.push(setting_row(
        "API key",
        Some("stored in OS keychain, never written to disk"),
        key_control,
        p,
    ));
    rows.push(setting_row(
        "Model",
        Some("discovered from your API key"),
        model_control,
        p,
    ));
    rows.push(setting_row(
        "Endpoint",
        Some("direct, not proxied through Cellar"),
        readonly(endpoint, p),
        p,
    ));

    let conversation = app.ai.messages.len();
    let danger_zone = col()
        .w_full()
        .gap(p.px(8.))
        .child(setting_row(
            "Clear AI conversation",
            Some(if conversation == 0 {
                "no active conversation"
            } else {
                "clear the current local thread"
            }),
            ui::press_if(
                conversation > 0,
                ui::button(
                    "settings-ai-clear-thread",
                    "Clear",
                    ButtonKind::DangerOutline,
                    conversation > 0,
                    p,
                ),
                |app: &mut CellarApp| app.clear_ai_transcript(),
            ),
            p,
        ))
        .child(setting_row(
            "Revoke API key",
            Some("remove from keychain; does not affect provider"),
            ui::press_if(
                app.ai.configured,
                ui::button(
                    "settings-ai-clear-key",
                    "Revoke",
                    ButtonKind::DangerOutline,
                    app.ai.configured,
                    p,
                ),
                |app: &mut CellarApp| app.clear_ai_key(),
            ),
            p,
        ));

    let writes = setting_row(
        "Allow writes",
        Some("let the assistant propose INSERT / UPDATE / DELETE"),
        ui::toggle("settings-ai-writes", config.allow_writes, p).on_press(|app: &mut CellarApp| {
            app.ai.allow_writes = !app.ai.allow_writes;
            app.persist_ai_config();
        }),
        p,
    );

    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_intro(
            "AI Assistant",
            "Connect directly with a provider key or use your ChatGPT subscription. Cellar never \
             proxies AI traffic through a hosted service.",
            p,
        ))
        .child(privacy_banner(p))
        .child(separator(p))
        .child(section_block("Provider", rows, p))
        .child(separator(p))
        .child(section_block("Behaviour", vec![writes], p))
        .child(separator(p))
        .child(section_block("Danger zone", vec![danger_zone], p))
}

/// The "local credentials, by design" card above the provider grid.
fn privacy_banner(p: &CellarPalette) -> El {
    row()
        .w_full()
        .items_start()
        .gap(p.px(8.))
        .px(p.px(12.))
        .py(p.px(12.))
        .radius(p.px(6.))
        .border(1.0, p.accent)
        .fill(p.inset)
        .child(
            row()
                .size(p.px(22.), p.px(22.))
                .center()
                .shrink_by(0.0)
                .radius(p.px(5.))
                .border(1.0, p.accent)
                .fill(p.panel)
                .child(
                    icon(&crate::assets::BOT, p.px(12.))
                        .color(p.accent)
                        .a11y_hidden(),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .gap(p.px(2.))
                .child(
                    text("Local credentials, by design")
                        .font(TextStyle::new(p.px(12.5), 600.))
                        .color(p.fg),
                )
                .child(ui::label(
                    "Provider keys stay in the OS keychain. OpenAI and DeepSeek requests run in \
                     Rust; credentials never enter query context or setup exports.",
                    p,
                )),
        )
}

/// A provider or auth card's small pill: `soon`, or the active tick.
fn tag(label_text: &'static str, fill: rune::Color, ink: rune::Color, p: &CellarPalette) -> El {
    row()
        .h(p.px(14.))
        .min_w(if label_text.is_empty() {
            p.px(14.)
        } else {
            0.0
        })
        .px(if label_text.is_empty() { 0.0 } else { p.px(4.) })
        .center()
        .radius(p.px(label_text.chars().count().max(1) as f32 / 2.0 + 2.0))
        .fill(fill)
        .child(
            text(label_text)
                .font(TextStyle::new(p.px(9.5), 500.))
                .color(ink),
        )
}

/// One authentication choice: a labelled card, active on the accent.
fn auth_card(
    key: &'static str,
    label_text: &'static str,
    hint_text: &'static str,
    active: bool,
    p: &CellarPalette,
) -> El {
    col()
        .key(key)
        .min_w(p.px(180.))
        .gap(p.px(1.))
        .px(p.px(8.))
        .py(p.px(6.))
        .radius(p.px(5.))
        .border(1.0, if active { p.accent } else { p.border_strong })
        .fill(if active { p.inset } else { p.panel_raised })
        .child(
            text(label_text)
                .font(TextStyle::new(p.px(12.), 500.))
                .color(p.fg),
        )
        .child(
            text(hint_text)
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        )
}

/// The 12 pt radio ring GPUI draws before each model id.
fn radio_dot(active: bool, p: &CellarPalette) -> El {
    let mut dot = row()
        .size(p.px(12.), p.px(12.))
        .center()
        .shrink_by(0.0)
        .radius(p.px(6.))
        .border(1.0, if active { p.accent } else { p.border_strong });
    if active {
        dot = dot.child(
            el().size(p.px(6.), p.px(6.))
                .radius(p.px(3.))
                .fill(p.accent),
        );
    }
    dot
}
