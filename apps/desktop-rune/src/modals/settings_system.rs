//! System settings: the AI assistant, privacy, updates, and about.

use super::settings_sections::{readonly, section_block, separator, setting_row};
use super::*;
use cellar_app_core::domain::ai_config::AiProvider;

pub(super) fn ai_settings(app: &CellarApp, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    let config = &app.ai.config;
    let endpoint = match config.provider {
        AiProvider::Google => "https://generativelanguage.googleapis.com/v1beta",
        AiProvider::Openai => "https://api.openai.com/v1",
        AiProvider::Deepseek => "https://api.deepseek.com",
    };
    let mut providers = row()
        .w_full()
        .flex_wrap()
        .gap(p.px(6.))
        .key("settings-providers");
    for (provider, label, sub) in [
        (AiProvider::Google, "Google", "gemini-* family"),
        (AiProvider::Openai, "OpenAI", "GPT + ChatGPT"),
        (AiProvider::Deepseek, "DeepSeek", "V4 Flash + Pro"),
    ] {
        let active = config.provider == provider;
        providers = providers.child(
            col()
                .key(format!("settings-provider-{}", provider.id()))
                .w(p.px(150.))
                .h(p.px(46.))
                .justify_between()
                .px(p.px(8.))
                .py(p.px(6.))
                .radius(p.px(5.))
                .border(
                    if active { 1.5 } else { 1.0 },
                    if active { p.accent } else { p.border },
                )
                .fill(if active { p.inset } else { p.panel_raised })
                .on_press(move |app: &mut CellarApp| app.select_ai_provider(provider))
                .child(
                    text(label)
                        .font(TextStyle::new(p.px(12.5), 500.))
                        .color(p.fg),
                )
                .child(
                    text(sub)
                        .font(TextStyle::new(p.px(10.5), 400.).mono())
                        .color(p.fg_muted),
                ),
        );
    }

    let settings = app.modals.settings.as_ref();
    let has_draft = settings.is_some_and(|settings| !settings.ai_key.text.trim().is_empty());
    let can_save = has_draft && !app.ai.models_loading;
    let key_field = settings.map(|settings| {
        ui::field_box(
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
        )
    });
    let mut key_row = row().items_center().gap(p.px(6.));
    if let Some(key_field) = key_field {
        key_row = key_row.child(key_field);
    }
    key_row = key_row.child(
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
    );

    let models: Vec<&str> = app
        .ai
        .models
        .iter()
        .map(|model| model.id.as_str())
        .collect();
    let mut model_row = col().gap(p.px(4.)).child(ui::hint(
        if app.ai.models_loading {
            "Loading models…".to_owned()
        } else if models.is_empty() {
            "No models loaded — refresh once a key is stored".to_owned()
        } else {
            format!("{} models available", models.len())
        },
        p,
    ));
    for model in app.ai.models.iter().take(8) {
        let active = config.model_id.as_deref() == Some(model.id.as_str());
        let id = model.id.clone();
        model_row = model_row.child(
            row()
                .key(format!("settings-model-{}", model.id))
                .w_full()
                .h(p.px(24.))
                .px(p.px(8.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(4.))
                .fill(if active { p.accent_soft } else { p.panel })
                .hover_fill(p.panel_raised)
                .on_press(move |app: &mut CellarApp| app.select_ai_model(id.clone()))
                .child(
                    text(model.label.clone())
                        .font(TextStyle::new(p.px(12.), 400.))
                        .color(if active { p.accent } else { p.fg_secondary })
                        .grow(1.0),
                )
                .child(
                    text(model.id.clone())
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(p.fg_muted),
                ),
        );
    }

    col()
        .w_full()
        .gap(p.px(8.))
        .child(ui::hint(
            "Cellar talks to the provider directly with your own key. Traffic never passes \
             through a hosted Cellar service.",
            p,
        ))
        .child(separator(p))
        .child(section_block(
            "Provider",
            vec![
                setting_row("Provider", None, providers, p),
                setting_row(
                    "API key",
                    Some("stored in the OS keychain, never written to config"),
                    key_row,
                    p,
                ),
                setting_row(
                    "Key storage",
                    Some("written through the OS keychain, never to a config file"),
                    row()
                        .items_center()
                        .gap(p.px(8.))
                        .child(ui::press_if(
                            can_save,
                            ui::button(
                                "settings-ai-save-key",
                                if app.ai.models_loading {
                                    "Saving…"
                                } else {
                                    "Save key"
                                },
                                ButtonKind::Primary,
                                can_save,
                                p,
                            ),
                            |app: &mut CellarApp| app.save_ai_key(),
                        ))
                        .child(ui::press_if(
                            app.ai.configured,
                            ui::button(
                                "settings-ai-clear-key",
                                "Clear key",
                                ButtonKind::Danger,
                                app.ai.configured,
                                p,
                            ),
                            |app: &mut CellarApp| app.clear_ai_key(),
                        ))
                        .child(ui::hint(
                            if app.ai.configured {
                                "a key is stored for this provider"
                            } else {
                                "no key stored for this provider"
                            },
                            p,
                        )),
                    p,
                ),
                setting_row(
                    "Key status",
                    None,
                    ui::status_line(
                        match settings.and_then(|settings| settings.ai_message.clone()) {
                            Some(Ok(message)) => message,
                            Some(Err(message)) => message,
                            None => "Paste a key and save; Cellar stores it in the OS keychain."
                                .to_owned(),
                        },
                        match settings.and_then(|settings| settings.ai_message.as_ref()) {
                            Some(Err(_)) => p.prod,
                            Some(Ok(_)) => p.insert,
                            None => p.fg_muted,
                        },
                        p,
                    ),
                    p,
                ),
                setting_row("Model", None, model_row, p),
                setting_row(
                    "Refresh models",
                    None,
                    ui::button(
                        "settings-ai-refresh",
                        "Refresh",
                        ButtonKind::Secondary,
                        !app.ai.models_loading,
                        p,
                    )
                    .on_press(|app: &mut CellarApp| app.refresh_ai_models()),
                    p,
                ),
                setting_row("Endpoint", None, readonly(endpoint, p), p),
                setting_row(
                    "Allow writes",
                    Some("let the assistant propose INSERT / UPDATE / DELETE"),
                    ui::toggle("settings-ai-writes", config.allow_writes, p).on_press(
                        |app: &mut CellarApp| {
                            app.ai.allow_writes = !app.ai.allow_writes;
                            app.persist_ai_config();
                        },
                    ),
                    p,
                ),
                setting_row(
                    "Max schema tables",
                    None,
                    readonly("bounded by the active schema", p),
                    p,
                ),
            ],
            p,
        ))
}

pub(super) fn privacy(p: &CellarPalette) -> El {
    col().w_full().gap(p.px(8.)).child(section_block(
        "Telemetry",
        vec![
            setting_row(
                "Send anonymous usage stats",
                Some("opt-in only"),
                readonly("Off", p),
                p,
            ),
            setting_row("Send crash reports", None, readonly("Off", p), p),
            setting_row(
                "Stored locally only",
                Some("history, snapshots, schemas"),
                readonly("~/.cellar", p),
                p,
            ),
        ],
        p,
    ))
}

pub(super) fn updates(app: &CellarApp, p: &CellarPalette) -> El {
    let status = &app.modals.updater.status;
    let mut rows = vec![
        setting_row(
            "Version",
            Some("this build"),
            readonly(concat!("v", env!("CARGO_PKG_VERSION")), p),
            p,
        ),
        setting_row(
            "Last checked",
            None,
            readonly(
                app.modals
                    .updater
                    .last_checked
                    .clone()
                    .unwrap_or_else(|| "never".to_owned()),
                p,
            ),
            p,
        ),
        setting_row(
            "Check for updates",
            None,
            ui::button(
                "settings-check-updates",
                "Check now",
                ButtonKind::Secondary,
                !app.modals.updater.installing,
                p,
            )
            .on_press(|app: &mut CellarApp| app.check_for_updates()),
            p,
        ),
    ];
    if let Some(update) = app.modals.updater.available() {
        let version = update.version.clone();
        let notes = update
            .notes
            .clone()
            .unwrap_or_else(|| "No release notes were published for this build.".to_owned());
        rows.push(setting_row("Available", None, readonly(version, p), p));
        rows.push(setting_row(
            "Release notes",
            None,
            ui::code_block(notes, Some(160.0), p, &app.theme.kit),
            p,
        ));
        rows.push(setting_row(
            "Install",
            None,
            ui::button(
                "settings-install-update",
                "Install and restart",
                ButtonKind::Primary,
                !app.modals.updater.installing,
                p,
            )
            .on_press(|app: &mut CellarApp| app.install_update()),
            p,
        ));
    }
    if let cellar_app_core::domain::updater_core::UpdateStatus::Downloading(fraction) = status {
        rows.push(setting_row(
            "Progress",
            None,
            readonly(format!("{:.0}%", fraction * 100.0), p),
            p,
        ));
    }
    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block("Updates", rows, p))
        .child(ui::hint(status.label(), p))
}

pub(super) fn about(app: &CellarApp, p: &CellarPalette) -> El {
    let connections = app.model.connections().len();
    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block(
            "Cellar",
            vec![
                setting_row(
                    "Version",
                    None,
                    readonly(concat!("v", env!("CARGO_PKG_VERSION")), p),
                    p,
                ),
                setting_row("Licence", None, readonly("MIT", p), p),
                setting_row(
                    "Connections",
                    None,
                    readonly(format!("{connections} saved"), p),
                    p,
                ),
                setting_row(
                    "Links",
                    None,
                    row()
                        .items_center()
                        .gap(p.px(6.))
                        .child(
                            ui::button("about-github", "GitHub", ButtonKind::Secondary, true, p)
                                .on_press_tx(|_: &mut CellarApp, tx: &mut rune::Tx| {
                                    let _ = tx.open_url("https://github.com/MRL-00/cellar");
                                }),
                        )
                        .child(
                            ui::button(
                                "about-changelog",
                                "Changelog",
                                ButtonKind::Secondary,
                                true,
                                p,
                            )
                            .on_press_tx(
                                |_: &mut CellarApp, tx: &mut rune::Tx| {
                                    let _ =
                                        tx.open_url("https://github.com/MRL-00/cellar/releases");
                                },
                            ),
                        ),
                    p,
                ),
            ],
            p,
        ))
        .child(ui::hint(
            "Cellar runs entirely on this machine. No telemetry, no hosted proxy, no cloud sync.",
            p,
        ))
}
