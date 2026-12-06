//! The right-hand AI chat drawer.
//!
//! Provenance: `ai_panel.rs` (GPUI 1.0.14). The drawer is three bands stacked
//! on `panel` with a single left border:
//!
//! 1. a 32pt header that always names the assistant (`AI Assistant`), with the
//!    new-thread, settings, and close icon buttons on the right;
//! 2. a `Context` strip of `schema` / `table` / `query` chips directly under it,
//!    clickable to inspect the exact context a send would carry;
//! 3. the transcript above one compact composer card — model selector and
//!    read-only selector on the left of the bottom row, circular Send on the
//!    right, and no repeated footer lines underneath.
//!
//! The empty state is centred in the height left between the strip and the
//! composer, and swaps its starter prompts for a single `Configure a provider`
//! pill until a key and model exist. No provider key or connection secret ever
//! reaches this module — it only formats text `runtime_bridge::ai` assembled.

use rune::{El, TextStyle, el, icon, row, text};
use rune_kit::{Kit, TextArea};

use super::ai_context_view::{context_chips, context_inspector, model_label, provider_label};
use crate::assets::{BOT, CHEVRON_DOWN, CLOSE, CONTEXT, PLUS, SEND, SETTINGS, STOP};
use crate::state::CellarApp;
use crate::theme::CellarPalette;

/// The AI drawer.
pub(super) fn ai_panel(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    rune::col()
        .key("ai-panel")
        .w(app.panels.ai_panel_width)
        .h_full()
        .min_h(0.0)
        .fill(p.panel)
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border)
        .child(header(app))
        .child(context_strip(app))
        .children(context_inspector(app))
        .child(transcript(app))
        .children(model_menu(app))
        .child(composer(app, k))
}

// ---------------------------------------------------------------------------------------------
// Header
// ---------------------------------------------------------------------------------------------

/// The 32pt header: the assistant's name, then new-thread, settings, and close.
///
/// The title is never dropped: it is the one stable label the drawer carries at
/// every width. New-thread is the only conditional control — with no messages
/// there is nothing to clear, so it greys out instead of disappearing.
fn header(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let has_messages = !app.ai.messages.is_empty();
    row()
        .key("ai-header")
        .w_full()
        .h(p.px(32.))
        .items_center()
        .justify_between()
        .pl(p.px(10.))
        .pr(p.px(8.))
        .fill(p.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            row()
                .items_center()
                .gap(p.px(6.))
                .child(icon(&BOT, p.px(12.)).color(p.accent).a11y_hidden())
                .child(
                    text("AI Assistant")
                        .font(TextStyle::new(p.px(12.), 600.))
                        .color(p.fg)
                        .truncate(),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(p.px(1.))
                .child(header_icon(
                    "ai-new-thread",
                    &PLUS,
                    has_messages,
                    p,
                    |app| {
                        app.clear_ai_transcript();
                    },
                ))
                .child(header_icon("ai-settings", &SETTINGS, true, p, |app| {
                    app.open_settings(
                        cellar_app_core::domain::settings_search::SettingsCategory::Ai,
                    );
                }))
                .child(header_icon("ai-close", &CLOSE, true, p, |app| {
                    app.panels.ai_panel_open = false;
                })),
        )
}

/// A 22pt square icon button, as `panel_icon` draws it: muted glyph, raised
/// hover, and 45% opacity when the action has nothing to do.
fn header_icon(
    key: &'static str,
    glyph: &'static rune::Icon,
    enabled: bool,
    p: &CellarPalette,
    run: impl Fn(&mut CellarApp) + 'static,
) -> El {
    let button = row()
        .key(key)
        .size(p.px(22.), p.px(22.))
        .center()
        .radius(p.px(4.))
        .child(icon(glyph, p.px(12.)).color(p.fg_muted).a11y_hidden());
    if enabled {
        button.hover_fill(p.panel_raised).on_press(run)
    } else {
        button.opacity(0.45)
    }
}

// ---------------------------------------------------------------------------------------------
// Context strip
// ---------------------------------------------------------------------------------------------

/// The strip under the header: `Context` plus one chip per schema / table /
/// query the next request would carry. Clicking it opens the inspector, which
/// lists every column behind those chips.
fn context_strip(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let chips = context_chips(app);
    let open = app.ai.show_context_popover;
    let mut strip = row()
        .key("ai-context")
        .w_full()
        .items_center()
        .flex_wrap()
        .gap(p.px(4.))
        .px(p.px(10.))
        .py(p.px(6.))
        .fill(if open { p.panel_muted } else { p.panel })
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .hover_fill(p.panel_muted)
        .on_press(|app: &mut CellarApp| {
            app.ai.show_context_popover = !app.ai.show_context_popover;
        })
        .child(
            row()
                .items_center()
                .gap(p.px(4.))
                .mr(p.px(2.))
                .child(icon(&CONTEXT, p.px(11.)).color(p.fg_muted).a11y_hidden())
                .child(
                    text("Context")
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_muted),
                ),
        );
    if chips.is_empty() {
        strip = strip.child(
            text("no active connection")
                .font(TextStyle::new(p.px(11.5), 400.))
                .color(p.fg_muted),
        );
    }
    for (kind, value) in chips {
        strip = strip.child(
            row()
                .key(format!("ai-context-chip-{kind}-{value}"))
                .h(p.px(20.))
                .items_center()
                .gap(p.px(4.))
                .radius(p.px(4.))
                .fill(p.panel_raised)
                .px(p.px(6.))
                .child(
                    text(kind)
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_muted),
                )
                .child(
                    text(value)
                        .font(TextStyle::new(p.px(11.5), 400.).mono())
                        .color(p.fg_secondary)
                        .truncate(),
                ),
        );
    }
    strip
}

// ---------------------------------------------------------------------------------------------
// Transcript
// ---------------------------------------------------------------------------------------------

/// The transcript band. With no messages the empty state fills and centres in
/// the whole band; once messages exist the column sticks to the newest text.
fn transcript(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let band = rune::col()
        .key("ai-messages")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(p.px(14.))
        .pt(p.px(14.))
        .pb(p.px(8.));
    if app.ai.messages.is_empty() {
        return band.child(
            rune::col()
                .key("ai-transcript")
                .w_full()
                .grow(1.0)
                .center()
                .child(empty_state(app, p)),
        );
    }
    let mut transcript = rune::col().key("ai-transcript").w_full().gap(p.px(18.));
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
                .gap(p.px(8.))
                .child(icon(&BOT, p.px(13.)).color(p.accent).a11y_hidden())
                .child(
                    text("Thinking…")
                        .font(TextStyle::new(p.px(12.), 400.))
                        .color(p.fg_muted),
                ),
        );
    }
    band.scroll(rune::ScrollSpec { stick_bottom: true })
        .child(transcript)
}

// ---------------------------------------------------------------------------------------------
// Model menu
// ---------------------------------------------------------------------------------------------

/// The model picker, opened from the composer's model selector.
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
        .py(p.px(6.))
        .fill(p.panel_muted)
        .border_sides([1.0, 0.0, 1.0, 0.0], p.border);
    menu = menu.child(
        text(format!(
            "Models · {}",
            provider_label(app.ai.config.provider)
        ))
        .font(TextStyle::new(p.px(10.), 600.))
        .color(p.fg_muted),
    );
    if app.ai.models.is_empty() {
        return Some(
            menu.child(
                row().h(p.px(24.)).px(p.px(6.)).items_center().child(
                    text(if app.ai.models_loading {
                        "Loading models…"
                    } else {
                        "No models for this provider"
                    })
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_muted),
                ),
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

fn empty_state(app: &CellarApp, p: &CellarPalette) -> El {
    let ready = app.ai.configured && app.ai.config.model_id.is_some();
    let mut body = rune::col()
        .key("ai-empty")
        .items_center()
        .center()
        .gap(p.px(8.))
        .px(p.px(24.))
        .child(icon(&BOT, p.px(22.)).color(p.accent).a11y_hidden())
        .child(
            text("Ask Cellar AI")
                .font(TextStyle::new(p.px(14.), 500.))
                .color(p.fg_secondary)
                .align(rune::Align::Center),
        )
        .child(
            text(
                "Write, explain, or optimize SQL with your schema as context. Bring your own \
                 API key; Cellar never proxies.",
            )
            .w(p.px(280.))
            .font(TextStyle::new(p.px(12.), 400.))
            .color(p.fg_muted)
            .align(rune::Align::Center)
            .wrap(),
        );
    if ready {
        return body;
    }
    body = body.child(
        row()
            .key("ai-configure")
            .h(p.px(26.))
            .center()
            .gap(p.px(4.))
            .mt(p.px(8.))
            .radius(p.px(5.))
            .border(1.0, p.accent)
            .fill(p.panel)
            .hover_fill(p.accent_soft)
            .on_press(|app: &mut CellarApp| {
                app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Ai);
            })
            .child(icon(&SETTINGS, p.px(11.)).color(p.accent).a11y_hidden())
            .child(
                text("Configure a provider")
                    .font(TextStyle::new(p.px(11.5), 500.))
                    .color(p.accent),
            ),
    );
    body
}

// ---------------------------------------------------------------------------------------------
// Composer
// ---------------------------------------------------------------------------------------------

/// The composer: one bordered card, with the model and read-only selectors plus
/// the circular Send on its bottom row.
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

    let card = rune::col()
        .key("ai-composer-box")
        .w_full()
        .radius(p.px(10.))
        .border(1.0, p.border_strong)
        .fill(p.inset)
        .child(
            row().w_full().px(p.px(4.)).pt(p.px(4.)).child(
                TextArea::new(&app.ai.composer)
                    .placeholder("Ask about your data, or describe the SQL you need...")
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
            ),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(2.))
                .px(p.px(6.))
                .pb(p.px(6.))
                .child(
                    row()
                        .key("ai-model")
                        .h(p.px(20.))
                        .px(p.px(5.))
                        .center()
                        .gap(p.px(3.))
                        .radius(p.px(4.))
                        .hover_fill(p.panel_raised)
                        .on_press(|app: &mut CellarApp| {
                            app.ai.model_dropdown_open = !app.ai.model_dropdown_open;
                        })
                        .child(
                            text(model_label(app))
                                .font(TextStyle::new(p.px(10.5), 400.))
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
                        .hover_fill(p.panel_raised)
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
                        .size(p.px(26.), p.px(26.))
                        .center()
                        .radius(p.px(13.))
                        .fill(if can_send { p.accent } else { p.panel_raised })
                        .on_press(|app: &mut CellarApp| {
                            if app.ai.streaming {
                                app.ai.streaming = false;
                                app.ai.streaming_message = None;
                            } else {
                                app.send_ai_prompt();
                            }
                        })
                        .child(
                            icon(if streaming { &STOP } else { &SEND }, p.px(12.)).color(
                                if can_send {
                                    p.accent_fg
                                } else if streaming {
                                    p.accent
                                } else {
                                    p.fg_muted
                                },
                            ),
                        ),
                ),
        );

    rune::col()
        .key("ai-composer")
        .w_full()
        .padding(p.px(8.))
        .fill(p.panel)
        .child(card)
        .children(app.ai.error.as_ref().map(|error| {
            row()
                .key("ai-error")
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
}
