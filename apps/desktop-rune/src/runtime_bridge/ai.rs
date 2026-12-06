//! The AI drawer's transport: model discovery, provider keys, and one request
//! per send, streamed back in chunks.
//!
//! Provider keys never leave `cellar-secrets`; only the prompt text crosses into
//! [`crate::runtime_bridge`]. The context that was sent is kept in state so the
//! user can inspect it before and after.

use cellar_ai::backend::{
    BackendAiChatMessage, BackendAiGenerateRequest, BackendAiProvider, BackendAiService,
};
use cellar_ai::google::{GoogleChatMessage, GoogleGenerateRequest, GoogleService};
use cellar_ai::openai::{OpenAiChatMessage, OpenAiGenerateRequest, OpenAiService};
use cellar_app_core::domain::ai_config::{
    AiModel, AiProvider, SYSTEM_PROMPT, openai_auth_mode, reconcile_model_id, thinking_mode,
};
use cellar_app_core::domain::ai_context::build_ai_prompt;
use cellar_app_core::domain::ai_history::clean_history;
use cellar_app_core::domain::ai_message::{AiMessage, AiRole};

use crate::runtime_bridge::AppEvent;
use crate::state::CellarApp;
use crate::state::ai_context_ui::{default_model_id, default_models};

/// Characters per streamed chunk. Small enough to feel live, big enough that a
/// long answer does not flood the event queue.
pub const AI_CHUNK_CHARS: usize = 48;

impl CellarApp {
    /// Boot-time AI setup, mirroring the GPUI client's `initialize_ai`.
    ///
    /// Without this the drawer would never ask for the provider's models: GPUI
    /// discovers them at launch and stays in its `Configure a provider` state
    /// until a key answers with a non-empty list.
    pub fn initialize_ai(&mut self) {
        self.ai.error = None;
        self.seed_default_ai_model();
        self.spawn_ai_key_status();
        self.refresh_ai_models();
    }

    /// Fill in a provider default, but only for a provider that already has a
    /// key (or a ChatGPT session).
    ///
    /// GPUI never invents a model: an unconfigured install has `model_id: None`
    /// and its composer reads `No model`, so seeding a default here would show
    /// `deepseek-chat` over a provider that cannot answer a single prompt. The
    /// default is also never written to `ai.json` on its own.
    pub fn seed_default_ai_model(&mut self) {
        if !self.ai.configured {
            return;
        }
        if self
            .ai
            .config
            .model_id
            .as_deref()
            .is_some_and(|id| !id.trim().is_empty())
        {
            return;
        }
        self.ai.config.model_id = Some(default_model_id(self.ai.config.provider).to_owned());
        if self.ai.models.is_empty() {
            self.ai.models = default_models(self.ai.config.provider);
        }
    }

    /// Load models once when the drawer opens, if nothing has been discovered.
    pub fn ensure_ai_models(&mut self) {
        self.seed_default_ai_model();
        if !self.ai.models_loading && self.ai.models.is_empty() {
            self.refresh_ai_models();
        }
    }

    /// Send the composer's text, streaming the reply back through the bridge.
    pub fn send_ai_prompt(&mut self) {
        let text = self.ai.composer.text.trim().to_owned();
        if text.is_empty() || self.ai.streaming {
            return;
        }
        if !self.ai.configured {
            self.ai.error = Some(format!(
                "Add a {} API key in Settings before asking.",
                self.ai.config.provider.id()
            ));
            return;
        }
        self.ai.composer = rune::TextEdit::new("");
        self.ai.error = None;
        self.ai.streaming = true;
        self.ai.generation = self.ai.generation.wrapping_add(1);
        let generation = self.ai.generation;

        // The context is recomputed, not restored, so the preview the user sees
        // is exactly what this request carries.
        self.reload_ai_context();
        let context = self.ai.context_preview.clone();

        self.ai.messages.push(AiMessage {
            role: AiRole::User,
            content: text.clone(),
            api_content: None,
            error: false,
            total_tokens: None,
            model: None,
        });
        self.ai.streaming_message = Some(self.ai.messages.len());

        let provider = self.ai.config.provider;
        let model = self
            .ai
            .config
            .model_id
            .clone()
            .filter(|model| !model.trim().is_empty());
        let Some(model) = model else {
            self.ai.streaming = false;
            self.ai.error = Some("No AI model selected".into());
            return;
        };
        let prompt = build_ai_prompt(
            self.ai.config.allow_writes,
            &context,
            &text,
            chrono::Local::now(),
        );
        // Every turn is sent, not just the first: a follow-up question needs the
        // transcript the user is looking at.
        let history = clean_history(&self.ai.messages)
            .into_iter()
            .map(|(role, content)| (provider.role_name(role), content))
            .collect::<Vec<_>>();
        let system = format!("{SYSTEM_PROMPT}\n\n{prompt}");

        let openai_chatgpt = self.ai.config.openai_chatgpt;
        let deepseek_thinking = self.ai.config.deepseek_thinking;
        let bridge = self.bridge();
        let model_for_reply = model.clone();
        self.runtime.spawn(async move {
            let result = match provider {
                AiProvider::Google => {
                    let service = GoogleService::default();
                    let messages = history
                        .iter()
                        .map(|(role, content)| GoogleChatMessage {
                            role: (*role).into(),
                            content: content.clone(),
                        })
                        .collect();
                    service
                        .generate(GoogleGenerateRequest {
                            model,
                            messages,
                            system_instruction: Some(system),
                        })
                        .await
                        .map(|result| (result.text, Some(result.total_tokens)))
                        .map_err(|error| error.to_string())
                }
                AiProvider::Deepseek => {
                    let service = BackendAiService::default();
                    let messages = history
                        .iter()
                        .map(|(role, content)| BackendAiChatMessage {
                            role: (*role).into(),
                            content: content.clone(),
                        })
                        .collect();
                    service
                        .generate(
                            BackendAiProvider::Deepseek,
                            BackendAiGenerateRequest {
                                model,
                                messages,
                                system_instruction: Some(system),
                                thinking: Some(thinking_mode(deepseek_thinking)),
                            },
                        )
                        .await
                        .map(|result| (result.text, result.usage.map(|usage| usage.total_tokens)))
                        .map_err(|error| error.to_string())
                }
                AiProvider::Openai => {
                    let service = OpenAiService::default();
                    let messages = history
                        .iter()
                        .map(|(role, content)| OpenAiChatMessage {
                            role: (*role).into(),
                            content: content.clone(),
                        })
                        .collect();
                    service
                        .generate(
                            openai_auth_mode(openai_chatgpt),
                            OpenAiGenerateRequest {
                                model,
                                messages,
                                system_instruction: Some(system),
                                thread_id: None,
                            },
                        )
                        .await
                        .map(|result| (result.text, result.usage.map(|usage| usage.total_tokens)))
                        .map_err(|error| error.to_string())
                }
            };
            match result {
                Ok((text, total_tokens)) => {
                    for chunk in chunks_of(&text, AI_CHUNK_CHARS) {
                        bridge.send(AppEvent::AiChunk {
                            generation,
                            text: chunk,
                        });
                    }
                    bridge.send(AppEvent::AiFinished {
                        generation,
                        text,
                        total_tokens,
                    });
                }
                Err(error) => bridge.send(AppEvent::AiError {
                    generation,
                    message: error,
                }),
            }
            let _ = model_for_reply;
        });
    }

    /// Provider and model pickers.
    pub fn select_ai_provider(&mut self, provider: AiProvider) {
        if self.ai.config.provider == provider {
            return;
        }
        self.ai.config.provider = provider;
        self.ai.config.model_id = None;
        self.ai.models.clear();
        // GPUI clears `configured` on a provider switch: the keychain is per
        // provider, so until the new one answers we know nothing.
        self.ai.configured = false;
        self.ai.error = None;
        self.ai.models_loading = false;
        self.ai.provider_dropdown_open = false;
        self.seed_default_ai_model();
        let _ = self.ai.config.save();
        // The keychain is per provider, so the new one may already have a key.
        self.spawn_ai_key_status();
        self.refresh_ai_models();
    }

    pub fn select_ai_model(&mut self, model_id: impl Into<String>) {
        self.ai.config.model_id = Some(model_id.into());
        self.ai.model_dropdown_open = false;
        let _ = self.ai.config.save();
    }

    /// Persist the non-secret AI preferences.
    pub fn persist_ai_config(&mut self) {
        self.ai.config.allow_writes = self.ai.allow_writes;
        let _ = self.ai.config.save();
    }

    // -----------------------------------------------------------------------------------------
    // Provider keys
    // -----------------------------------------------------------------------------------------

    /// The provider id keychain entries are namespaced by (`cellar_ai::store_key`).
    fn ai_provider_key(&self) -> String {
        self.ai.config.provider.id().to_owned()
    }

    /// Write the Settings draft to the OS keychain, then load its models.
    ///
    /// The key itself never enters app state beyond the draft field: the task
    /// owns the string, writes it through `cellar-secrets`, and drops it. A
    /// rejected write is reported in `modals.settings.ai_message`.
    pub fn save_ai_key(&mut self) {
        let key = self
            .modals
            .settings
            .as_ref()
            .map(|settings| settings.ai_key.text.trim().to_owned())
            .unwrap_or_default();
        if key.is_empty() {
            if let Some(settings) = self.modals.settings.as_mut() {
                settings.ai_message = Some(Err("Enter an API key first.".into()));
            }
            return;
        }
        let provider = self.ai_provider_key();
        self.ai.models_loading = true;
        self.ai.error = None;
        if let Some(settings) = self.modals.settings.as_mut() {
            settings.ai_message = None;
        }
        let bridge = self.bridge();
        // An async task that hands the blocking keychain call to the blocking
        // pool: headless tests never drive the runtime, so they never touch the
        // OS keychain, while the live app still keeps it off the UI thread.
        self.runtime.spawn(async move {
            let target = provider.clone();
            let written = tokio::task::spawn_blocking(move || {
                cellar_ai::store_key(&target, &key).map_err(|error| error.to_string())
            })
            .await;
            let result = written.unwrap_or_else(|error| Err(error.to_string()));
            bridge.send(AppEvent::AiKeySaved { provider, result });
        });
    }

    /// Remove the selected provider's key from the keychain.
    pub fn clear_ai_key(&mut self) {
        let provider = self.ai_provider_key();
        self.ai.configured = false;
        self.ai.models.clear();
        self.ai.models_loading = false;
        self.ai.config.model_id = None;
        let _ = self.ai.config.save();
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let target = provider.clone();
            let removed = tokio::task::spawn_blocking(move || {
                cellar_ai::delete_key(&target).map_err(|error| error.to_string())
            })
            .await;
            let result = removed.unwrap_or_else(|error| Err(error.to_string()));
            bridge.send(AppEvent::AiKeyDeleted { provider, result });
        });
    }

    /// Read whether the selected provider already has a key, once per boot.
    pub fn spawn_ai_key_status(&mut self) {
        let provider = self.ai_provider_key();
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let target = provider.clone();
            let read = tokio::task::spawn_blocking(move || {
                cellar_ai::has_key(&target).map_err(|error| error.to_string())
            })
            .await;
            let result = read.unwrap_or_else(|error| Err(error.to_string()));
            bridge.send(AppEvent::AiKeyStatus { provider, result });
        });
    }

    /// Forget the transcript, keeping the provider and model.
    pub fn clear_ai_transcript(&mut self) {
        self.ai.clear_transcript();
    }

    /// Load the provider's model list.
    ///
    /// A provider with no stored key answers `Ok([])` without a network call,
    /// exactly like the GPUI client: an unconfigured install must not show an
    /// authentication error just for opening the drawer.
    pub fn refresh_ai_models(&mut self) {
        if self.ai.models_loading {
            return;
        }
        let provider = self.ai.config.provider;
        let chatgpt = self.ai.config.openai_chatgpt;
        if provider == AiProvider::Openai && chatgpt {
            // The ChatGPT session picks its model in Settings, where OAuth lives.
            return;
        }
        self.ai.models_loading = true;
        self.ai.error = None;
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let key_provider = provider.id().to_owned();
            let has_key = tokio::task::spawn_blocking(move || {
                cellar_ai::has_key(&key_provider).map_err(|error| error.to_string())
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            let models: Result<Vec<AiModel>, String> = match has_key {
                Err(error) => Err(error),
                Ok(false) => Ok(Vec::new()),
                Ok(true) => match provider {
                    AiProvider::Google => GoogleService::default()
                        .list_models()
                        .await
                        .map(|models| {
                            models
                                .into_iter()
                                .map(|model| AiModel {
                                    id: model.id,
                                    label: model.label,
                                })
                                .collect()
                        })
                        .map_err(|error| error.to_string()),
                    AiProvider::Deepseek => BackendAiService::default()
                        .list_models(BackendAiProvider::Deepseek)
                        .await
                        .map(|models| {
                            models
                                .into_iter()
                                .map(|model| AiModel {
                                    id: model.id,
                                    label: model.label,
                                })
                                .collect()
                        })
                        .map_err(|error| error.to_string()),
                    AiProvider::Openai => OpenAiService::default()
                        .list_models(openai_auth_mode(chatgpt))
                        .await
                        .map(|models| {
                            models
                                .into_iter()
                                .map(|model| AiModel {
                                    id: model.id,
                                    label: model.label,
                                })
                                .collect()
                        })
                        .map_err(|error| error.to_string()),
                },
            };
            bridge.send(AppEvent::AiModelsLoaded { models });
        });
    }
}

/// Fold a provider's answer into the drawer's picker state.
///
/// This is GPUI's `refresh_ai_models` fold, kept separate from the event
/// plumbing so the rule is testable without a network call: an empty list means
/// the provider has no usable key, so *nothing* is selected and the composer
/// shows `No model` while the empty state offers `Configure a provider`. A
/// non-empty list keeps the user's model when it is still offered, else picks
/// the first.
pub fn apply_models(
    models: Vec<AiModel>,
    current: Option<&str>,
    _provider: AiProvider,
) -> (Vec<AiModel>, Option<String>) {
    if models.is_empty() {
        return (models, None);
    }
    let selected = reconcile_model_id(&models, current);
    (models, selected)
}

/// Split `text` into chunks on character boundaries, so slicing never panics.
pub fn chunks_of(text: &str, size: usize) -> Vec<String> {
    let size = size.max(1);
    let mut chunks = Vec::new();
    let mut current = String::new();
    for character in text.chars() {
        current.push(character);
        if current.chars().count() >= size {
            chunks.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::{apply_models, chunks_of};
    use cellar_app_core::domain::ai_config::{AiModel, AiProvider};

    fn model(id: &str) -> AiModel {
        AiModel {
            id: id.into(),
            label: id.into(),
        }
    }

    #[test]
    fn discovery_keeps_the_selected_model_when_it_is_still_offered() {
        let models = vec![model("a"), model("b")];
        let (models, selected) = apply_models(models, Some("b"), AiProvider::Google);
        assert_eq!(models.len(), 2);
        assert_eq!(selected.as_deref(), Some("b"));

        // A model that disappeared falls back to the first available one.
        let (_, selected) = apply_models(vec![model("a")], Some("z"), AiProvider::Google);
        assert_eq!(selected.as_deref(), Some("a"));

        // Without a key the provider answers with nothing, and GPUI shows no
        // model at all: the composer reads `No model` and the empty state
        // offers `Configure a provider`.
        let (models, selected) =
            apply_models(Vec::new(), Some("gemini-2.5-pro"), AiProvider::Google);
        assert!(models.is_empty());
        assert_eq!(selected, None);
        let (_, selected) = apply_models(Vec::new(), None, AiProvider::Deepseek);
        assert_eq!(selected, None);
    }

    #[test]
    fn chunks_split_on_character_boundaries() {
        assert_eq!(chunks_of("abcdef", 2), ["ab", "cd", "ef"]);
        assert_eq!(chunks_of("héllo", 2), ["hé", "ll", "o"]);
        assert!(chunks_of("", 4).is_empty());
    }
}
