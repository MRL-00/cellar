//! The AI drawer's transport: one request per send, streamed back in chunks.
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
    AiProvider, SYSTEM_PROMPT, openai_auth_mode, thinking_mode,
};
use cellar_app_core::domain::ai_context::{ai_context, build_ai_prompt};
use cellar_app_core::domain::ai_history::clean_history;
use cellar_app_core::domain::ai_message::{AiMessage, AiRole};

use crate::runtime_bridge::AppEvent;
use crate::state::CellarApp;

/// Characters per streamed chunk. Small enough to feel live, big enough that a
/// long answer does not flood the event queue.
pub const AI_CHUNK_CHARS: usize = 48;

impl CellarApp {
    /// Send the composer's text, streaming the reply back through the bridge.
    pub fn send_ai_prompt(&mut self) {
        let text = self.ai.composer.text.trim().to_owned();
        if text.is_empty() || self.ai.streaming {
            return;
        }
        self.ai.composer = rune::TextEdit::new("");
        self.ai.error = None;
        self.ai.streaming = true;
        self.ai.generation = self.ai.generation.wrapping_add(1);
        let generation = self.ai.generation;

        let query_sql = self
            .active_tab_id()
            .and_then(|id| self.query_editor(id))
            .map(|editor| editor.sql.text.clone());
        let (context, chips) = ai_context(&self.model, query_sql.as_deref());
        self.ai.context_chips = chips
            .iter()
            .map(|chip| format!("{}: {}", chip.kind, chip.value))
            .collect();
        self.ai.context_preview = context.clone();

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
        let history = clean_history(&self.ai.messages);
        let system = format!("{SYSTEM_PROMPT}\n\n{prompt}");
        let messages: Vec<(AiRole, String)> = history
            .into_iter()
            .filter(|(role, _)| *role == AiRole::User)
            .take(1)
            .collect();
        let request_text = messages
            .last()
            .map(|(_, content)| content.clone())
            .unwrap_or_else(|| text.clone());

        let openai_chatgpt = self.ai.config.openai_chatgpt;
        let deepseek_thinking = self.ai.config.deepseek_thinking;
        self.ai.streaming = true;
        let bridge = self.bridge();
        let model_for_reply = model.clone();
        self.runtime.spawn(async move {
            let result = match provider {
                AiProvider::Google => {
                    let service = GoogleService::default();
                    service
                        .generate(GoogleGenerateRequest {
                            model,
                            messages: vec![GoogleChatMessage {
                                role: "user".into(),
                                content: request_text,
                            }],
                            system_instruction: Some(system),
                        })
                        .await
                        .map(|result| (result.text, Some(result.total_tokens)))
                        .map_err(|error| error.to_string())
                }
                AiProvider::Deepseek => {
                    let service = BackendAiService::default();
                    service
                        .generate(
                            BackendAiProvider::Deepseek,
                            BackendAiGenerateRequest {
                                model,
                                messages: vec![BackendAiChatMessage {
                                    role: "user".into(),
                                    content: request_text,
                                }],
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
                    service
                        .generate(
                            openai_auth_mode(openai_chatgpt),
                            OpenAiGenerateRequest {
                                model,
                                messages: vec![OpenAiChatMessage {
                                    role: "user".into(),
                                    content: request_text,
                                }],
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
        self.ai.error = None;
        self.ai.provider_dropdown_open = false;
        let _ = self.ai.config.save();
        // The keychain is per provider, so the new one may already have a key.
        self.spawn_ai_key_status();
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
    pub fn refresh_ai_models(&mut self) {
        if self.ai.models_loading {
            return;
        }
        let provider = self.ai.config.provider;
        if provider == AiProvider::Openai && self.ai.config.openai_chatgpt {
            // The ChatGPT session picks its model in Settings, where OAuth lives.
            return;
        }
        self.ai.models_loading = true;
        self.ai.error = None;
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let models = match provider {
                AiProvider::Google => GoogleService::default()
                    .list_models()
                    .await
                    .map(|models| {
                        models
                            .into_iter()
                            .map(|model| cellar_app_core::domain::ai_config::AiModel {
                                id: model.id,
                                label: model.label,
                            })
                            .collect::<Vec<_>>()
                    })
                    .map_err(|error| error.to_string()),
                _ => BackendAiService::default()
                    .list_models(BackendAiProvider::Deepseek)
                    .await
                    .map(|models| {
                        models
                            .into_iter()
                            .map(|model| cellar_app_core::domain::ai_config::AiModel {
                                id: model.id,
                                label: model.label,
                            })
                            .collect::<Vec<_>>()
                    })
                    .map_err(|error| error.to_string()),
            };
            bridge.send(AppEvent::AiModelsLoaded { models });
        });
    }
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
