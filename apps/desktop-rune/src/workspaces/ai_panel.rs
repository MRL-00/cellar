//! The right-hand AI chat drawer.
//!
//! Provenance: the schema context chip shows exactly what was sent, the
//! transcript renders assistant prose as Markdown with dedicated SQL cards, and
//! every card action is explicit. No provider key or connection secret ever
//! reaches this module — it only formats text `runtime_bridge::ai` assembled.

use cellar_app_core::domain::ai_config::AiProvider;
use rune::{El, TextStyle, el, icon, row, text};
use rune_kit::{Kit, TextArea};

use super::{action, engine_color, hairline, icon_action, keycap, pill};
use crate::assets::{BOT, CLOSE, SEND, STOP, TRASH, TREE};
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

    let mut transcript = rune::col().key("ai-transcript").w_full().gap(p.px(8.));
    if app.ai.messages.is_empty() {
        transcript = transcript.child(
            rune::col()
                .gap(p.px(4.))
                .py(p.px(8.))
                .child(
                    text("Ask about your data, or describe the SQL you need.")
                        .font(TextStyle::new(p.px(12.), 500.))
                        .color(p.fg_secondary)
                        .wrap(),
                )
                .child(
                    text(
                        "Cellar sends the schema context listed under the context chip. \
                         Replies stay local to this session.",
                    )
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_muted)
                    .wrap(),
                ),
        );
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
                .px(p.px(6.))
                .child(
                    row()
                        .size(p.px(6.), p.px(6.))
                        .radius(p.px(3.))
                        .fill(p.accent),
                )
                .child(
                    text("Streaming reply…")
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.accent),
                ),
        );
    }

    drawer = drawer.child(
        rune::col()
            .key("ai-messages")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .padding(p.px(8.))
            .scroll(rune::ScrollSpec { stick_bottom: true })
            .child(transcript),
    );
    drawer.child(hairline(p)).child(composer(app, k))
}

fn header(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let provider = app.ai.config.provider;
    let model = app
        .ai
        .config
        .model_id
        .clone()
        .unwrap_or_else(|| "no model".into());
    let tables = context_tables(app).len();
    row()
        .key("ai-header")
        .w_full()
        .h(p.px(28.))
        .items_center()
        .gap(p.px(4.))
        .px(p.px(8.))
        .fill(p.panel)
        .child(icon(&BOT, p.px(12.)).color(p.accent).a11y_hidden())
        .child(
            text("Assistant")
                .font(TextStyle::new(p.px(11.5), 600.))
                .color(p.fg),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .key("ai-provider")
                .h(p.px(20.))
                .px(p.px(6.))
                .center()
                .radius(p.px(3.))
                .border(1.0, p.border)
                .hover_fill(p.menu_hover)
                .on_press(|app: &mut CellarApp| {
                    app.ai.provider_dropdown_open = !app.ai.provider_dropdown_open;
                    app.ai.model_dropdown_open = false;
                })
                .child(
                    text(match provider {
                        AiProvider::Google => "Google",
                        AiProvider::Openai => "OpenAI",
                        AiProvider::Deepseek => "DeepSeek",
                    })
                    .font(TextStyle::new(p.px(10.5), 500.))
                    .color(p.fg_secondary),
                ),
        )
        .child(
            row()
                .key("ai-model")
                .h(p.px(20.))
                .max_w(p.px(140.))
                .px(p.px(6.))
                .center()
                .radius(p.px(3.))
                .border(1.0, p.border)
                .hover_fill(p.menu_hover)
                .on_press(|app: &mut CellarApp| {
                    app.ai.model_dropdown_open = !app.ai.model_dropdown_open;
                    app.ai.provider_dropdown_open = false;
                })
                .child(
                    text(model)
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.fg_muted),
                ),
        )
        .child(
            row()
                .key("ai-context")
                .h(p.px(20.))
                .px(p.px(6.))
                .center()
                .gap(p.px(4.))
                .radius(p.px(3.))
                .border(
                    1.0,
                    if app.ai.show_context_popover {
                        p.accent
                    } else {
                        p.border
                    },
                )
                .fill(if app.ai.show_context_popover {
                    p.accent_soft
                } else {
                    p.panel
                })
                .hover_fill(p.menu_hover)
                .on_press(|app: &mut CellarApp| {
                    app.ai.show_context_popover = !app.ai.show_context_popover;
                })
                .child(icon(&TREE, p.px(10.)).color(p.fg_muted).a11y_hidden())
                .child(
                    text(format!("{tables} tables"))
                        .font(TextStyle::new(p.px(10.5), 500.))
                        .color(p.fg_secondary),
                ),
        )
        .child(action(
            icon_action("ai-clear", &TRASH, p),
            !app.ai.messages.is_empty(),
            |app: &mut CellarApp| app.clear_ai_transcript(),
        ))
        .child(
            row()
                .key("ai-close")
                .size(p.px(20.), p.px(20.))
                .center()
                .radius(p.px(3.))
                .hover_fill(p.menu_hover)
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
    let mut menu = rune::row()
        .key("ai-provider-menu")
        .w_full()
        .items_center()
        .gap(p.px(4.))
        .px(p.px(8.))
        .py(p.px(4.))
        .fill(p.panel_muted);
    for provider in [AiProvider::Google, AiProvider::Openai, AiProvider::Deepseek] {
        let active = app.ai.config.provider == provider;
        menu = menu.child(
            row()
                .key(format!("ai-provider-{}", provider.id()))
                .h(p.px(20.))
                .px(p.px(7.))
                .center()
                .radius(p.px(4.))
                .border(1.0, if active { p.accent } else { p.border })
                .fill(if active { p.accent_soft } else { p.panel })
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    app.select_ai_provider(provider);
                    app.ai.provider_dropdown_open = false;
                })
                .child(
                    text(provider.id())
                        .font(TextStyle::new(p.px(10.5), 500.))
                        .color(if active { p.fg } else { p.fg_secondary }),
                ),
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
        .px(p.px(8.))
        .py(p.px(4.))
        .fill(p.panel_muted);
    if app.ai.models.is_empty() {
        menu = menu.child(
            text(if app.ai.models_loading {
                "Loading models…"
            } else {
                "No models for this provider"
            })
            .font(TextStyle::new(p.px(10.5), 400.))
            .color(p.fg_muted),
        );
    }
    for model in app.ai.models.iter().take(12) {
        let id = model.id.clone();
        let active = app.ai.config.model_id.as_deref() == Some(model.id.as_str());
        menu = menu.child(
            row()
                .key(format!("ai-model-{}", model.id))
                .h(p.px(22.))
                .px(p.px(6.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(3.))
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
                ),
        );
    }
    Some(menu)
}

/// The inspectable schema context: chips plus the exact table list sent.
fn context_inspector(app: &CellarApp) -> Option<El> {
    if !app.ai.show_context_popover {
        return None;
    }
    let p = &app.theme.palette;
    let tables = context_tables(app);
    let mut panel = rune::col()
        .key("ai-context-popover")
        .w_full()
        .gap(p.px(3.))
        .px(p.px(8.))
        .py(p.px(6.))
        .fill(p.panel_muted)
        .border(1.0, p.border);
    panel = panel.child(
        row()
            .items_center()
            .gap(p.px(4.))
            .child(
                text("Schema context sent")
                    .font(TextStyle::new(p.px(10.5), 600.))
                    .color(p.fg_secondary),
            )
            .child(el().grow(1.0))
            .child(pill(
                format!("{} / 12 max", tables.len()),
                p.fg_muted,
                p.panel_raised,
                p,
            )),
    );
    if app.ai.context_chips.is_empty() && tables.is_empty() {
        panel = panel.child(
            text("No schema context yet — open a table or query tab first.")
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.fg_muted)
                .wrap(),
        );
    }
    for chip in &app.ai.context_chips {
        panel = panel.child(
            text(chip.clone())
                .font(TextStyle::new(p.px(10.), 400.).mono())
                .color(p.fg_tertiary),
        );
    }
    for table in &tables {
        panel = panel.child(
            row()
                .key(format!("ai-context-{table}"))
                .items_center()
                .gap(p.px(4.))
                .child(
                    row()
                        .size(p.px(4.), p.px(4.))
                        .radius(p.px(2.))
                        .fill(p.accent),
                )
                .child(
                    text(table.clone())
                        .font(TextStyle::new(p.px(10.5), 400.).mono())
                        .color(p.fg_secondary),
                ),
        );
    }
    Some(panel)
}

/// The exact table headers included in the assembled context, in send order.
pub(super) fn context_tables(app: &CellarApp) -> Vec<String> {
    app.ai
        .context_preview
        .lines()
        .filter(|line| {
            line.ends_with('(')
                && line.contains('.')
                && !line.starts_with(' ')
                && !line.starts_with("Engine:")
        })
        .map(|line| line.trim_end_matches(" (").trim().to_owned())
        .take(12)
        .collect()
}

fn composer(app: &CellarApp, k: &Kit) -> El {
    let p = &app.theme.palette;
    let streaming = app.ai.streaming;
    let mut composer = rune::col()
        .key("ai-composer")
        .w_full()
        .gap(p.px(6.))
        .padding(p.px(8.))
        .fill(p.panel)
        .child(
            TextArea::new(&app.ai.composer)
                .placeholder("Ask Cellar…")
                .rows(2)
                .auto_grow(2, 6)
                .max_height(p.px(120.))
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
                .gap(p.px(6.))
                .child(engine_dot(app, p))
                .child(
                    text(ai_provider_label(app.ai.config.provider))
                        .font(TextStyle::new(p.px(10.), 400.))
                        .color(p.fg_muted),
                )
                .child(keycap("⏎ send", false, p))
                .child(keycap("⇧⏎ newline", false, p))
                .child(el().grow(1.0))
                .child(
                    row()
                        .key(if streaming { "ai-stop" } else { "ai-send" })
                        .h(p.px(22.))
                        .px(p.px(8.))
                        .center()
                        .gap(p.px(4.))
                        .radius(p.px(4.))
                        .fill(if streaming {
                            p.panel_raised
                        } else {
                            p.accent_soft
                        })
                        .border(1.0, if streaming { p.border } else { p.accent })
                        .on_press(|app: &mut CellarApp| {
                            if app.ai.streaming {
                                app.ai.streaming = false;
                                app.ai.streaming_message = None;
                            } else {
                                app.send_ai_prompt();
                            }
                        })
                        .child(
                            icon(if streaming { &STOP } else { &SEND }, p.px(11.))
                                .color(if streaming { p.fg_muted } else { p.accent })
                                .a11y_hidden(),
                        )
                        .child(
                            text(if streaming { "Stop" } else { "Send" })
                                .font(TextStyle::new(p.px(11.), 500.))
                                .color(if streaming { p.fg_muted } else { p.fg }),
                        ),
                ),
        )
        .children(app.ai.error.as_ref().map(|error| {
            text(error.clone())
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.prod)
                .wrap()
        }))
        .children(app.ai.streaming.then(|| {
            row()
                .items_center()
                .gap(p.px(4.))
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
        }));
    if !app.ai.allow_writes {
        composer = composer.child(
            text("Read-only: Run is limited to SELECT/WITH/SHOW statements.")
                .font(TextStyle::new(p.px(9.5), 400.))
                .color(p.fg_disabled)
                .wrap(),
        );
    }
    composer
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

fn ai_provider_label(provider: AiProvider) -> &'static str {
    match provider {
        AiProvider::Google => "Google",
        AiProvider::Openai => "OpenAI",
        AiProvider::Deepseek => "DeepSeek",
    }
}
