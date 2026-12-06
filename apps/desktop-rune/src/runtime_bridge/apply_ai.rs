//! AI drawer completions: model discovery, provider keys, and the streamed
//! reply.
//!
//! Split out of `apply` so that file stays readable: every branch here folds a
//! result for the drawer and reports whether the frame must recommit.

use crate::state::CellarApp;

pub(super) fn ai_models(
    app: &mut CellarApp,
    result: Result<Vec<cellar_app_core::domain::ai_config::AiModel>, String>,
) -> bool {
    app.ai.models_loading = false;
    match result {
        Ok(models) => {
            let provider = app.ai.config.provider;
            // GPUI's `refresh_ai_models`: the provider is configured exactly
            // when it answered with models, which it only does when a key (or
            // ChatGPT session) exists. An unconfigured provider must fall back
            // to `No model` + `Configure a provider`, not keep a stale model.
            let configured = !models.is_empty();
            let (models, selected) = crate::runtime_bridge::ai::apply_models(
                models,
                app.ai.config.model_id.as_deref(),
                provider,
            );
            app.ai.configured = configured;
            app.ai.config.model_id = selected;
            app.ai.models = models;
            app.ai.error = None;
            let _ = app.ai.config.save();
        }
        Err(error) => {
            app.ai.configured = false;
            app.ai.error = Some(error);
        }
    }
    true
}

pub(super) fn ai_key_saved(
    app: &mut CellarApp,
    provider: String,
    result: Result<(), String>,
) -> bool {
    app.ai.models_loading = false;
    // A result for a provider the user switched away from is stale.
    if provider != app.ai.config.provider.id() {
        return false;
    }
    match result {
        Ok(()) => {
            app.ai.configured = true;
            app.ai.error = None;
            if let Some(settings) = app.modals.settings.as_mut() {
                settings.ai_key.replace_text(String::new());
                settings.ai_message = Some(Ok(format!("Key saved for {provider}")));
            }
            // Real discovery replaces the seeded default catalog.
            app.ai.models.clear();
            app.refresh_ai_models();
        }
        Err(error) => {
            app.ai.error = Some(error.clone());
            if let Some(settings) = app.modals.settings.as_mut() {
                settings.ai_message = Some(Err(error));
            }
        }
    }
    true
}

pub(super) fn ai_key_deleted(
    app: &mut CellarApp,
    provider: String,
    result: Result<(), String>,
) -> bool {
    if provider != app.ai.config.provider.id() {
        return false;
    }
    match result {
        Ok(()) => {
            app.ai.configured = false;
            // GPUI's fold after a key removal: no models, so nothing selected.
            app.ai.models.clear();
            app.ai.models_loading = false;
            app.ai.config.model_id = None;
            if let Some(settings) = app.modals.settings.as_mut() {
                settings.ai_message = Some(Ok(format!("Key removed for {provider}")));
            }
        }
        Err(error) => {
            if let Some(settings) = app.modals.settings.as_mut() {
                settings.ai_message = Some(Err(error));
            }
        }
    }
    true
}

pub(super) fn ai_key_status(
    app: &mut CellarApp,
    provider: String,
    result: Result<bool, String>,
) -> bool {
    if provider != app.ai.config.provider.id() {
        return false;
    }
    match result {
        Ok(configured) => {
            let changed = app.ai.configured != configured;
            app.ai.configured = configured;
            if configured {
                app.ai.error = None;
                // A key without a discovered model list still needs one, e.g.
                // when the drawer opened before the keychain answered.
                if app.ai.models.is_empty() && !app.ai.models_loading {
                    app.refresh_ai_models();
                }
            } else {
                // The keychain has no key for this provider: GPUI's models
                // round-trip would answer empty, so the drawer reads
                // `No model` and offers `Configure a provider`.
                app.ai.models.clear();
                app.ai.config.model_id = None;
            }
            changed
        }
        Err(error) => {
            app.ai.error = Some(error);
            false
        }
    }
}

pub(super) fn ai_chunk(app: &mut CellarApp, generation: u64, text: String) -> bool {
    if app.ai.generation != generation {
        return false;
    }
    let index = match app.ai.streaming_message {
        Some(index) => index,
        None => return false,
    };
    match app.ai.messages.get_mut(index) {
        Some(message) => message.content.push_str(&text),
        None => {
            app.ai
                .messages
                .push(cellar_app_core::domain::ai_message::AiMessage {
                    role: cellar_app_core::domain::ai_message::AiRole::Model,
                    content: text,
                    api_content: None,
                    error: false,
                    total_tokens: None,
                    model: None,
                });
        }
    }
    app.panels.ai_panel_open = true;
    true
}

pub(super) fn ai_finished(
    app: &mut CellarApp,
    generation: u64,
    text: String,
    total_tokens: Option<u64>,
) -> bool {
    if app.ai.generation != generation {
        return false;
    }
    app.ai.streaming = false;
    let index = app.ai.streaming_message.take();
    if let Some(message) = index.and_then(|index| app.ai.messages.get_mut(index)) {
        message.content = text;
        message.total_tokens = total_tokens;
        message.model = app.ai.config.model_id.clone();
    }
    true
}

pub(super) fn ai_error(app: &mut CellarApp, generation: u64, message: String) -> bool {
    if app.ai.generation != generation {
        return false;
    }
    app.ai.streaming = false;
    if let Some(index) = app.ai.streaming_message.take()
        && let Some(entry) = app.ai.messages.get_mut(index)
    {
        entry.content = message.clone();
        entry.error = true;
    }
    app.ai.error = Some(message);
    true
}
