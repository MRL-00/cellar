//! The right-hand AI chat drawer.
//!
//! Provenance: the schema context chip is computed live from
//! [`cellar_app_core::domain::ai_context`] over [`CellarApp::model`], so it
//! counts the tables the next request would actually send — not just the ones
//! the last request happened to use. The transcript renders assistant prose as
//! Markdown with dedicated SQL cards, and every card action is explicit. No
//! provider key or connection secret ever reaches this module — it only formats
//! text `runtime_bridge::ai` assembled.

use cellar_app_core::domain::ai_config::AiProvider;
use rune::{El, TextStyle, el, icon, row, text};
use rune_kit::{Kit, TextArea};

use super::ai_context_view::{
    context_inspector, context_snapshot, model_label, provider_default_model, provider_label,
};
use super::{engine_color, hairline, icon_action, keycap};
use crate::assets::{BOT, CHEVRON_DOWN, CLOSE, SEND, STOP, TRASH, TREE};
use crate::state::CellarApp;
use crate::theme::CellarPalette;

/// The AI drawer.
pub(super) fn ai_panel(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let mut drawer = rune::col()
        .key("ai-panel")
        .w(app.panels.ai_panel_width)
        .h_full()
        .min_h(0.0)
        .fill(p.panel)
        .border(1.0, p.border_divider)
        .child(header(app))
        .children(provider_menu(app))
        .children(model_menu(app))
        .children(context_inspector(app))
        .child(hairline(p));

    let mut transcript = rune::col().key("ai-transcript").w_full().gap(p.px(12.));
    if app.ai.messages.is_empty() {
        transcript = transcript.child(empty_state(app, p));
    }
    for (index, message) in app.ai.messages.iter().enumerate().take(200) {
        transcript = transcript.child(super::ai_transcript::message_bubble(
            app, index, message, p, k,
        ));
    }
    if app.ai.streaming {
        transcript = transcript.child(
            row()
                .key("ai-streaming")
                .items_center()
                .gap(p.px(6.))
                .px(p.px(2.))
                .child(
                    row()
                        .size(p.px(5.), p.px(5.))
                        .radius(p.px(3.))
                        .fill(p.accent),
                )
                .child(
                    text("Thinking…")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                ),
        );
    }

    drawer = drawer.child(
        rune::col()
            .key("ai-messages")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .padding(p.px(12.))
            .scroll(rune::ScrollSpec { stick_bottom: true })
            .child(transcript),
    );
    drawer.child(hairline(p)).child(composer(app, k))
}

// ---------------------------------------------------------------------------------------------
// Header
// ---------------------------------------------------------------------------------------------

/// The 32pt header: title, provider pill, live context chip, clear, and close.
/// The model picker lives in the composer, as `ai_panel.rs` puts it.
fn header(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    // A narrow drawer drops the title text rather than squeezing the pills; the
    // bot glyph still marks the drawer, and the provider pill keeps its menu.
    let show_title = app.panels.ai_panel_width >= 320.0;
    let provider = app.ai.config.provider;
    let tables = context_snapshot(app).tables.len();
    let context_text = if tables == 1 {
        "1 table".to_owned()
    } else {
        format!("{tables} tables")
    };
    let pill_style = |open: bool| {
        rune::el()
            .h(p.px(22.))
            .px(p.px(5.))
            .center()
            .gap(p.px(4.))
            .radius(p.px(4.))
            .border(1.0, if open { p.accent } else { p.border })
            .fill(if open { p.accent_soft } else { p.panel_raised })
    };

    let provider_pill = pill_style(app.ai.provider_dropdown_open)
        .key("ai-provider")
        .hover_fill(p.menu_hover)
        .on_press(|app: &mut CellarApp| {
            app.ai.provider_dropdown_open = !app.ai.provider_dropdown_open;
            app.ai.model_dropdown_open = false;
        })
        .child(
            text(provider_label(provider))
                .font(TextStyle::new(p.px(11.), 500.))
                .color(p.fg_secondary),
        )
        .child(
            icon(&CHEVRON_DOWN, p.px(9.))
                .color(if app.ai.provider_dropdown_open {
                    p.accent
                } else {
                    p.fg_muted
                })
                .a11y_hidden(),
        );

    let context_open = app.ai.show_context_popover;
    let context_pill = pill_style(context_open)
        .key("ai-context")
        .hover_fill(p.menu_hover)
        .on_press(|app: &mut CellarApp| {
            app.ai.show_context_popover = !app.ai.show_context_popover;
        })
        .child(
            icon(&TREE, p.px(10.))
                .color(if context_open { p.accent } else { p.fg_muted })
                .a11y_hidden(),
        )
        .child(
            text(context_text)
                .font(TextStyle::new(p.px(11.), 500.))
                .color(if tables > 0 {
                    p.fg_secondary
                } else {
                    p.fg_muted
                }),
        );

    row()
        .key("ai-header")
        .w_full()
        .h(p.px(32.))
        .items_center()
        .gap(p.px(3.))
        .pl(p.px(10.))
        .pr(p.px(6.))
        .fill(p.panel)
        .border(1.0, p.border_divider)
        .child(icon(&BOT, p.px(12.)).color(p.accent).a11y_hidden())
        .children(show_title.then(|| {
            text("Assistant")
                .font(TextStyle::new(p.px(12.), 600.))
                .color(p.fg)
        }))
        .child(el().grow(1.0))
        .child(provider_pill)
        .child(context_pill)
        .children((!app.ai.messages.is_empty()).then(|| {
            icon_action("ai-clear", &TRASH, p)
                .on_press(|app: &mut CellarApp| app.clear_ai_transcript())
        }))
        .child(
            row()
                .key("ai-close")
                .size(p.px(22.), p.px(22.))
                .center()
                .radius(p.px(4.))
                .hover_fill(p.panel_raised)
                .on_press(|app: &mut CellarApp| {
                    app.panels.ai_panel_open = false;
                })
                .child(icon(&CLOSE, p.px(11.)).color(p.fg_muted).a11y_hidden()),
        )
}

fn provider_menu(app: &CellarApp) -> Option<El> {
    if !app.ai.provider_dropdown_open {
        return None;
    }
    let p = &app.theme.palette;
    let mut menu = rune::col()
        .key("ai-provider-menu")
        .w_full()
        .gap(p.px(2.))
        .px(p.px(8.))
        .py(p.px(6.))
        .fill(p.panel_muted)
        .border(1.0, p.border_divider);
    menu = menu.child(
        text("Provider")
            .font(TextStyle::new(p.px(10.), 600.))
            .color(p.fg_muted),
    );
    for provider in [AiProvider::Google, AiProvider::Openai, AiProvider::Deepseek] {
        let active = app.ai.config.provider == provider;
        menu = menu.child(
            row()
                .key(format!("ai-provider-{}", provider.id()))
                .h(p.px(24.))
                .px(p.px(7.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(4.))
                .border(1.0, if active { p.accent } else { p.border })
                .fill(if active {
                    p.accent_soft
                } else {
                    p.panel_raised
                })
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    app.select_ai_provider(provider);
                    app.ai.provider_dropdown_open = false;
                })
                .child(
                    text(provider_label(provider))
                        .font(TextStyle::new(p.px(11.5), 500.))
                        .color(if active { p.fg } else { p.fg_secondary }),
                )
                .child(el().grow(1.0))
                .child(
                    text(provider_default_model(provider))
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(p.fg_muted),
                )
                .children(active.then(|| {
                    text("✓")
                        .font(TextStyle::new(p.px(11.), 600.))
                        .color(p.accent)
                })),
        );
    }
    Some(menu)
}

fn model_menu(app: &CellarApp) -> Option<El> {
    if !app.ai.model_dropdown_open {
        return None;
    }
    let p = &app.theme.palette;
    let mut menu = rune::col()
        .key("ai-model-menu")
        .w_full()
        .gap(p.px(1.))
        .padding(p.px(4.))
        .fill(p.panel_muted)
        .border(1.0, p.border_divider);
    if app.ai.models.is_empty() {
        menu = menu.child(
            row().h(p.px(24.)).px(p.px(6.)).items_center().child(
                text(if app.ai.models_loading {
                    "Loading models…"
                } else {
                    "No models for this provider"
                })
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
            ),
        );
    }
    for model in app.ai.models.iter().take(12) {
        let id = model.id.clone();
        let active = app.ai.config.model_id.as_deref() == Some(model.id.as_str());
        menu = menu.child(
            row()
                .key(format!("ai-model-{}", model.id))
                .h(p.px(24.))
                .px(p.px(6.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(4.))
                .fill(if active { p.accent_soft } else { p.panel_muted })
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    app.select_ai_model(id.clone());
                    app.ai.model_dropdown_open = false;
                })
                .child(
                    text(model.label.clone())
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(if active { p.fg } else { p.fg_secondary }),
                )
                .child(el().grow(1.0))
                .children(active.then(|| {
                    text("✓")
                        .font(TextStyle::new(p.px(11.), 600.))
                        .color(p.accent)
                })),
        );
    }
    Some(menu)
}

// ---------------------------------------------------------------------------------------------
// Empty state
// ---------------------------------------------------------------------------------------------

/// Prompts a fresh drawer offers, so the first message never starts blank.
const STARTERS: &[(&str, &str)] = &[
    (
        "Explain this schema",
        "Explain the tables and relationships in my schema.",
    ),
    ("Write a query", "Write a query for the table I have open."),
    (
        "Speed this up",
        "Why is the statement in my editor slow, and how do I make it faster?",
    ),
    (
        "Add an index",
        "Which index would speed up the query in my editor?",
    ),
];

fn empty_state(app: &CellarApp, p: &CellarPalette) -> El {
    let ready = app.ai.configured && app.ai.config.model_id.is_some();
    let mut body = rune::col()
        .key("ai-empty")
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .px(p.px(24.))
        .pt(p.px(28.))
        .pb(p.px(16.))
        .child(icon(&BOT, p.px(22.)).color(p.accent).a11y_hidden())
        .child(
            text("Ask Cellar AI")
                .font(TextStyle::new(p.px(14.), 600.))
                .color(p.fg_secondary)
                .align(rune::Align::Center),
        )
        .child(
            text(
                "Write, explain, or optimize SQL with your schema as context. Bring your own \
                 API key; Cellar never proxies.",
            )
            .w(p.px(280.))
            .font(TextStyle::new(p.px(11.5), 400.))
            .color(p.fg_muted)
            .align(rune::Align::Center)
            .wrap(),
        );
    let mut starters = rune::col().w_full().gap(p.px(3.)).pt(p.px(6.));
    for (title, prompt) in STARTERS {
        let prompt = (*prompt).to_owned();
        starters = starters.child(
            row()
                .key(format!("ai-starter-{title}"))
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .px(p.px(8.))
                .py(p.px(5.))
                .radius(p.px(5.))
                .border(1.0, p.border)
                .fill(p.panel_raised)
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    app.ai.composer.replace_text(prompt.clone());
                    app.ai.composer.set_caret(app.ai.composer.text.len());
                })
                .child(icon(&SEND, p.px(10.)).color(p.fg_muted).a11y_hidden())
                .child(
                    text(title.to_owned())
                        .font(TextStyle::new(p.px(11.), 500.))
                        .color(p.fg_secondary),
                ),
        );
    }
    body = body.child(starters);
    if ready {
        return body;
    }
    body.child(
        row()
            .key("ai-configure")
            .h(p.px(24.))
            .px(p.px(8.))
            .center()
            .gap(p.px(4.))
            .radius(p.px(5.))
            .border(1.0, p.accent)
            .fill(p.accent_soft)
            .hover_fill(p.menu_hover)
            .on_press(|app: &mut CellarApp| {
                app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Ai);
            })
            .child(
                text("Configure a provider")
                    .font(TextStyle::new(p.px(11.), 500.))
                    .color(p.accent),
            ),
    )
}

// ---------------------------------------------------------------------------------------------
// Composer
// ---------------------------------------------------------------------------------------------

fn composer(app: &CellarApp, k: &Kit) -> El {
    let p = &app.theme.palette;
    let streaming = app.ai.streaming;
    let empty = app.ai.composer.text.trim().is_empty();
    let can_send = !streaming && !empty;
    let access = if app.ai.allow_writes {
        "Read-write"
    } else {
        "Read-only"
    };

    let boxed = rune::col()
        .key("ai-composer-box")
        .w_full()
        .gap(p.px(4.))
        .padding(p.px(6.))
        .radius(p.px(6.))
        .border(1.0, p.border_strong)
        .fill(p.inset)
        .child(
            TextArea::new(&app.ai.composer)
                .placeholder("Ask Cellar…")
                .plain()
                .width(None)
                .rows(2)
                .auto_grow(2, 6)
                .max_height(p.px(140.))
                .scroll_bar(true)
                .on_edit(|app: &mut CellarApp| &mut app.ai.composer)
                .on_key_preview(|app: &mut CellarApp, ev: &rune::KeyEvent, _tx| {
                    if ev.key == rune::Key::Enter && !ev.mods.shift {
                        app.send_ai_prompt();
                        return true;
                    }
                    false
                })
                .build(k)
                .key("ai-composer-input"),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(2.))
                .child(
                    row()
                        .key("ai-model")
                        .h(p.px(20.))
                        .px(p.px(5.))
                        .center()
                        .gap(p.px(3.))
                        .radius(p.px(4.))
                        .hover_fill(p.menu_hover)
                        .on_press(|app: &mut CellarApp| {
                            app.ai.model_dropdown_open = !app.ai.model_dropdown_open;
                            app.ai.provider_dropdown_open = false;
                        })
                        .child(
                            text(model_label(app))
                                .font(TextStyle::new(p.px(10.5), 400.).mono())
                                .color(p.fg_muted),
                        )
                        .child(
                            icon(&CHEVRON_DOWN, p.px(8.))
                                .color(p.fg_muted)
                                .a11y_hidden(),
                        ),
                )
                .child(
                    row()
                        .key("ai-composer-access")
                        .h(p.px(20.))
                        .px(p.px(5.))
                        .center()
                        .gap(p.px(3.))
                        .radius(p.px(4.))
                        .hover_fill(p.menu_hover)
                        .on_press(|app: &mut CellarApp| {
                            app.ai.allow_writes = !app.ai.allow_writes;
                            app.persist_ai_config();
                        })
                        .child(text(access).font(TextStyle::new(p.px(10.5), 400.)).color(
                            if app.ai.allow_writes {
                                p.warn
                            } else {
                                p.fg_muted
                            },
                        ))
                        .child(
                            icon(&CHEVRON_DOWN, p.px(8.))
                                .color(p.fg_muted)
                                .a11y_hidden(),
                        ),
                )
                .child(el().grow(1.0))
                .child(
                    row()
                        .key(if streaming { "ai-stop" } else { "ai-send" })
                        .size(p.px(24.), p.px(24.))
                        .center()
                        .radius(p.px(12.))
                        .fill(if streaming {
                            p.panel_raised
                        } else if can_send {
                            p.accent
                        } else {
                            p.panel_raised
                        })
                        .border(
                            1.0,
                            if streaming || !can_send {
                                p.border
                            } else {
                                p.accent
                            },
                        )
                        .on_press(|app: &mut CellarApp| {
                            if app.ai.streaming {
                                app.ai.streaming = false;
                                app.ai.streaming_message = None;
                            } else {
                                app.send_ai_prompt();
                            }
                        })
                        .child(
                            icon(if streaming { &STOP } else { &SEND }, p.px(11.)).color(
                                if streaming {
                                    p.fg_muted
                                } else if can_send {
                                    p.accent_fg
                                } else {
                                    p.fg_muted
                                },
                            ),
                        ),
                ),
        );

    let mut composer = rune::col()
        .key("ai-composer")
        .w_full()
        .gap(p.px(5.))
        .padding(p.px(8.))
        .fill(p.panel)
        .child(boxed)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .px(p.px(2.))
                .child(engine_dot(app, p))
                .child(
                    text(format!(
                        "{} · {}",
                        provider_label(app.ai.config.provider),
                        model_label(app)
                    ))
                    .font(TextStyle::new(p.px(10.), 400.))
                    .color(p.fg_muted)
                    .truncate(),
                )
                .child(el().grow(1.0))
                .children((app.panels.ai_panel_width >= 320.0).then(|| keycap("↩ send", false, p)))
                .children(
                    (app.panels.ai_panel_width >= 360.0).then(|| keycap("⇧↩ newline", false, p)),
                ),
        );
    if !app.ai.allow_writes {
        composer = composer.child(
            text("Read-only: Run is limited to SELECT/WITH/SHOW statements.")
                .font(TextStyle::new(p.px(9.5), 400.))
                .color(p.fg_disabled)
                .wrap(),
        );
    }
    composer
        .children(app.ai.error.as_ref().map(|error| {
            row()
                .w_full()
                .items_center()
                .gap(p.px(4.))
                .px(p.px(6.))
                .py(p.px(3.))
                .radius(p.px(4.))
                .border(1.0, p.prod)
                .fill(p.delete_soft)
                .child(
                    text(error.clone())
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.prod)
                        .wrap(),
                )
        }))
        .children(app.ai.streaming.then(|| {
            row()
                .items_center()
                .gap(p.px(4.))
                .px(p.px(2.))
                .child(
                    row()
                        .size(p.px(5.), p.px(5.))
                        .radius(p.px(3.))
                        .fill(p.accent),
                )
                .child(
                    text("streaming…")
                        .font(TextStyle::new(p.px(10.), 400.))
                        .color(p.accent),
                )
        }))
}

fn engine_dot(app: &CellarApp, p: &CellarPalette) -> El {
    let engine = app
        .model
        .active_tab()
        .and_then(|tab| match &tab.kind {
            cellar_app_core::model::TabKind::Table { target, .. } => {
                Some(target.connection_id.clone())
            }
            cellar_app_core::model::TabKind::Query { target, .. } => {
                Some(target.connection_id.clone())
            }
            cellar_app_core::model::TabKind::ErDiagram { target, .. } => {
                Some(target.connection_id.clone())
            }
            cellar_app_core::model::TabKind::SchemaCompare { .. } => None,
        })
        .and_then(|connection_id| app.connection(&connection_id))
        .map(|config| config.engine);
    row()
        .size(p.px(6.), p.px(6.))
        .radius(p.px(3.))
        .fill(engine.and_then(engine_color).unwrap_or(p.fg_muted))
}
