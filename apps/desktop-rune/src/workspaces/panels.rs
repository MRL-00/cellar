//! The bottom panel (results, messages, plan, history, notices) and the AI drawer.

use super::*;

/// The bottom panel: results summary, messages, plan, history, notices.
pub fn render_bottom_panel(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let mut tabs = row()
        .key("bottom-tabs")
        .w_full()
        .h(p.px(24.))
        .items_center()
        .px(p.px(6.))
        .gap(p.px(2.))
        .fill(p.panel);
    for tab in crate::shell::BOTTOM_TABS {
        let active = app.bottom_panel_tab == tab;
        tabs = tabs.child(
            row()
                .key(format!("bottom-tab-{}", tab.label()))
                .h(p.px(20.))
                .px(p.px(8.))
                .center()
                .radius(p.px(3.))
                .fill(if active { p.panel_raised } else { p.panel })
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    app.reveal_bottom_panel(true, tab);
                })
                .child(
                    text(tab.label())
                        .font(TextStyle::new(
                            p.px(11.),
                            if active { 500.0 } else { 400.0 },
                        ))
                        .color(if active { p.fg } else { p.fg_muted }),
                ),
        );
    }
    tabs = tabs.child(el().grow(1.0)).child(
        row()
            .key("bottom-close")
            .size(p.px(18.), p.px(18.))
            .center()
            .radius(p.px(3.))
            .hover_fill(p.menu_hover)
            .on_press(|app: &mut CellarApp| {
                app.panels.bottom_panel_open = false;
            })
            .child(
                icon(&PANEL_BOTTOM, p.px(10.))
                    .color(p.fg_muted)
                    .a11y_hidden(),
            ),
    );

    let body = match app.bottom_panel_tab {
        BottomPanelTabChoice::Results => results_body(app, p, k),
        BottomPanelTabChoice::Messages => messages_body(app, p, k),
        BottomPanelTabChoice::Plan => plan_body(app, p, k),
        BottomPanelTabChoice::History => history_body(app, p, k),
        BottomPanelTabChoice::Notices => notices_body(app, p, k),
    };

    col()
        .key("bottom-panel")
        .w_full()
        .h(app.panels.bottom_panel_height.max(96.0))
        .min_h(0.0)
        .fill(p.panel)
        .child(tabs)
        .child(widgets::divider(p))
        .child(
            col()
                .key("bottom-body")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(p.px(8.))
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
}

fn results_body(app: &CellarApp, p: &CellarPalette, k: &Kit) -> El {
    let summary = app
        .active_tab_id()
        .and_then(|id| app.query_editor(id))
        .and_then(|editor| editor.result.summary.clone());
    match summary {
        Some(summary) => col()
            .gap(p.px(2.))
            .child(
                text(format!(
                    "{} rows in {} ms{}",
                    summary.row_count,
                    summary.duration_ms,
                    if summary.truncated {
                        " (truncated)"
                    } else {
                        ""
                    }
                ))
                .font(k.ty.mono)
                .color(p.fg_secondary),
            )
            .child(
                text(format!(
                    "{} rows affected · total {}",
                    summary.rows_affected.unwrap_or(0),
                    summary
                        .total_rows
                        .map(|total| total.to_string())
                        .unwrap_or_else(|| "unknown".into())
                ))
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
            )
            .children(summary.notices.iter().take(20).map(|notice| {
                text(format!("{:?}: {}", notice.severity, notice.message))
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_muted)
            })),
        None => col().child(
            text("Run a statement to see its summary")
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        ),
    }
}

fn messages_body(app: &CellarApp, p: &CellarPalette, k: &Kit) -> El {
    if app.bottom.messages.is_empty() {
        return text("No messages")
            .font(TextStyle::new(p.px(11.), 400.))
            .color(p.fg_muted);
    }
    col().gap(p.px(1.)).children(
        app.bottom
            .messages
            .iter()
            .rev()
            .take(200)
            .map(|message| text(message.clone()).font(k.ty.mono).color(p.fg_secondary)),
    )
}

fn plan_body(app: &CellarApp, p: &CellarPalette, k: &Kit) -> El {
    if let Some(error) = &app.bottom.plan_error {
        return text(error.clone())
            .font(TextStyle::new(p.px(11.), 400.))
            .color(p.prod);
    }
    let Some(plan) = &app.bottom.active_plan else {
        return text("Explain a statement to see its plan")
            .font(TextStyle::new(p.px(11.), 400.))
            .color(p.fg_muted);
    };
    let mut lines = col().gap(p.px(1.));
    lines = lines.child(
        text(format!(
            "{} · {} · {} ms",
            plan.engine, plan.sql, plan.duration_ms
        ))
        .font(TextStyle::new(p.px(11.), 500.))
        .color(p.fg_secondary),
    );
    for detail in plan.root.details.iter().take(50) {
        lines = lines.child(
            text(format!("{}: {}", detail.label, detail.value))
                .font(k.ty.mono)
                .color(p.fg_muted),
        );
    }
    lines.child(
        text(format!("root: {}", plan.root.node_type))
            .font(k.ty.mono)
            .color(p.fg),
    )
}

fn history_body(app: &CellarApp, p: &CellarPalette, k: &Kit) -> El {
    if let Some(error) = &app.bottom.history_error {
        return text(error.clone())
            .font(TextStyle::new(p.px(11.), 400.))
            .color(p.prod);
    }
    if app.bottom.history.is_empty() {
        return text("No history yet")
            .font(TextStyle::new(p.px(11.), 400.))
            .color(p.fg_muted);
    }
    col()
        .gap(p.px(2.))
        .children(app.bottom.history.iter().take(200).map(|entry| {
            row()
                .key(format!("history-{}", entry.id))
                .gap(p.px(8.))
                .items_center()
                .child(
                    text(if entry.success { "ok" } else { "err" })
                        .font(TextStyle::new(p.px(10.5), 500.))
                        .color(if entry.success { p.insert } else { p.prod }),
                )
                .child(
                    text(entry.sql.clone())
                        .font(k.ty.mono)
                        .color(p.fg_secondary),
                )
        }))
}

fn notices_body(app: &CellarApp, p: &CellarPalette, k: &Kit) -> El {
    if app.bottom.notices.is_empty() {
        return text("No notices")
            .font(TextStyle::new(p.px(11.), 400.))
            .color(p.fg_muted);
    }
    col()
        .gap(p.px(2.))
        .children(app.bottom.notices.iter().take(200).map(|notice| {
            text(format!("{} · {}", notice.timestamp, notice.message))
                .font(k.ty.mono)
                .color(p.fg_secondary)
        }))
}

/// The AI drawer.
pub fn render_ai_panel(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let mut transcript = col().key("ai-transcript").w_full().gap(p.px(6.));
    if app.ai.messages.is_empty() {
        transcript = transcript.child(
            text("Ask about your data, or describe the SQL you need.")
                .font(TextStyle::new(p.px(11.5), 400.))
                .color(p.fg_muted),
        );
    }
    for (index, message) in app.ai.messages.iter().take(200).enumerate() {
        let is_user = message.role == cellar_app_core::domain::ai_message::AiRole::User;
        transcript = transcript.child(
            col()
                .key(format!("ai-message-{index}"))
                .w_full()
                .padding(p.px(6.))
                .gap(p.px(2.))
                .radius(p.px(4.))
                .fill(if is_user { p.panel_muted } else { p.panel })
                .child(
                    text(if is_user { "You" } else { "Cellar" })
                        .font(TextStyle::new(p.px(10.5), 500.))
                        .color(if message.error { p.prod } else { p.fg_muted }),
                )
                .child(
                    text(message.content.clone())
                        .font(k.ty.ui)
                        .color(if message.error { p.prod } else { p.fg })
                        .wrap(),
                ),
        );
    }
    let provider = app.ai.config.provider;
    let model = app
        .ai
        .config
        .model_id
        .clone()
        .unwrap_or_else(|| "No model".into());

    col()
        .key("ai-panel")
        .w(app.panels.ai_panel_width)
        .h_full()
        .min_h(0.0)
        .fill(p.panel)
        .border(1.0, p.border_divider)
        .child(
            row()
                .h(p.px(28.))
                .px(p.px(8.))
                .items_center()
                .gap(p.px(6.))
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
                        .hover_fill(p.menu_hover)
                        .on_press(|app: &mut CellarApp| {
                            app.ai.provider_dropdown_open = !app.ai.provider_dropdown_open;
                        })
                        .child(
                            text(provider.id())
                                .font(TextStyle::new(p.px(11.), 400.))
                                .color(p.fg_secondary),
                        ),
                )
                .child(
                    row()
                        .key("ai-model")
                        .h(p.px(20.))
                        .px(p.px(6.))
                        .center()
                        .radius(p.px(3.))
                        .hover_fill(p.menu_hover)
                        .on_press(|app: &mut CellarApp| {
                            app.ai.model_dropdown_open = !app.ai.model_dropdown_open;
                        })
                        .child(
                            text(model)
                                .font(TextStyle::new(p.px(11.), 400.))
                                .color(p.fg_muted),
                        ),
                ),
        )
        .child(widgets::divider(p))
        .child(
            col()
                .key("ai-messages")
                .grow(1.0)
                .min_h(0.0)
                .padding(p.px(8.))
                .scroll(rune::ScrollSpec { stick_bottom: true })
                .child(transcript),
        )
        .child(widgets::divider(p))
        .child(
            col()
                .key("ai-composer")
                .padding(p.px(8.))
                .gap(p.px(6.))
                .child(
                    widgets::compact_input(&app.ai.composer, "Ask Cellar…", p)
                        .on_edit(|app: &mut CellarApp| &mut app.ai.composer)
                        .on_submit(|app: &mut CellarApp, _tx| app.send_ai_prompt())
                        .build(k)
                        .key("ai-composer-input")
                        .w_full(),
                )
                .child(
                    row()
                        .items_center()
                        .gap(p.px(6.))
                        .child(
                            row()
                                .key("ai-context")
                                .h(p.px(18.))
                                .px(p.px(5.))
                                .center()
                                .radius(p.px(3.))
                                .border(1.0, p.border)
                                .hover_fill(p.menu_hover)
                                .on_press(|app: &mut CellarApp| {
                                    app.ai.show_context_popover = !app.ai.show_context_popover;
                                })
                                .child(
                                    text(format!("context · {}", app.ai.context_chips.len()))
                                        .font(TextStyle::new(p.px(10.5), 400.))
                                        .color(p.fg_muted),
                                ),
                        )
                        .child(el().grow(1.0))
                        .child(
                            row()
                                .key("ai-send")
                                .h(p.px(20.))
                                .px(p.px(6.))
                                .center()
                                .gap(p.px(4.))
                                .radius(p.px(4.))
                                .fill(if app.ai.streaming {
                                    p.panel_raised
                                } else {
                                    p.accent_soft
                                })
                                .on_press(|app: &mut CellarApp| {
                                    if !app.ai.streaming {
                                        app.send_ai_prompt();
                                    }
                                })
                                .child(
                                    icon(&SEND, p.px(11.))
                                        .color(if app.ai.streaming {
                                            p.fg_muted
                                        } else {
                                            p.accent
                                        })
                                        .a11y_hidden(),
                                )
                                .child(
                                    text(if app.ai.streaming {
                                        "Sending…"
                                    } else {
                                        "Send"
                                    })
                                    .font(TextStyle::new(p.px(11.), 500.))
                                    .color(if app.ai.streaming { p.fg_muted } else { p.fg }),
                                ),
                        ),
                )
                .children(app.ai.error.as_ref().map(|error| {
                    text(error.clone())
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.prod)
                        .wrap()
                })),
        )
}
