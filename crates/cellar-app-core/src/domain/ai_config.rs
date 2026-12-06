//! AI assistant configuration: provider/model selection, the system prompt,
//! and the persisted `ai.json` settings file.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use cellar_ai::{backend::AiThinkingMode, openai::OpenAiAuthMode};
use serde::{Deserialize, Serialize};

use super::ai_message::AiRole;

pub const SYSTEM_PROMPT: &str = r#"You are Cellar's built-in SQL assistant, embedded in a desktop database client.

Rules:
- The user works against a real database. Prefer correct, dialect-appropriate SQL over generic advice.
- When you return SQL, put it in a single fenced ```sql code block so the app can render and gate it.
- Use the schema context provided. Never invent table or column names; ask when one is missing.
- Infer what the user wants (write, explain, optimize or migrate SQL) from their message.
- Each request states whether the session is read-only or read-write. In read-only sessions, return only read-only SQL.
- Flag destructive statements explicitly.
- Be concise and technical. The user understands SQL."#;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    #[default]
    Google,
    Openai,
    Deepseek,
}

impl AiProvider {
    pub fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Openai => "openai",
            Self::Deepseek => "deepseek",
        }
    }

    /// Whether this provider authenticates with a stored API key (rather than
    /// a ChatGPT OAuth session).
    pub fn uses_api_key(self, openai_chatgpt: bool) -> bool {
        self != Self::Openai || !openai_chatgpt
    }

    /// The wire role name the provider's chat API expects for `role`.
    pub fn role_name(self, role: AiRole) -> &'static str {
        match (self, role) {
            (_, AiRole::User) => "user",
            (Self::Google, AiRole::Model) => "model",
            (Self::Openai | Self::Deepseek, AiRole::Model) => "assistant",
        }
    }
}

/// OpenAI auth mode for the ChatGPT toggle.
pub fn openai_auth_mode(chatgpt: bool) -> OpenAiAuthMode {
    if chatgpt {
        OpenAiAuthMode::Chatgpt
    } else {
        OpenAiAuthMode::ApiKey
    }
}

/// DeepSeek thinking mode for the thinking toggle.
pub fn thinking_mode(enabled: bool) -> AiThinkingMode {
    if enabled {
        AiThinkingMode::Enabled
    } else {
        AiThinkingMode::Disabled
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiModel {
    pub id: String,
    pub label: String,
}

/// Keeps the current model when it is still offered, else falls back to the
/// first available model.
pub fn reconcile_model_id(models: &[AiModel], current: Option<&str>) -> Option<String> {
    match current {
        Some(id) if models.iter().any(|model| model.id == id) => Some(id.to_owned()),
        _ => models.first().map(|model| model.id.clone()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PersistedAi {
    pub provider: AiProvider,
    pub model_id: Option<String>,
    pub openai_chatgpt: bool,
    pub deepseek_thinking: bool,
    pub allow_writes: bool,
}

impl Default for PersistedAi {
    fn default() -> Self {
        Self {
            provider: AiProvider::Google,
            model_id: None,
            openai_chatgpt: false,
            deepseek_thinking: true,
            allow_writes: false,
        }
    }
}

impl PersistedAi {
    /// Loads `~/.cellar/ai.json`, falling back to defaults when missing or
    /// unreadable.
    pub fn load() -> Self {
        ai_path()
            .map(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Persists to `~/.cellar/ai.json` (best effort).
    pub fn save(&self) -> Result<(), String> {
        let path = ai_path().ok_or("Cellar data directory is unavailable.")?;
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        write_private(path, &bytes)
    }
}

pub fn ai_path() -> Option<PathBuf> {
    Some(cellar_runtime::cellar_dir()?.join("ai.json"))
}

/// Atomically writes `bytes` with owner-only permissions.
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Choose a file inside a folder.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    #[cfg(windows)]
    if path.exists() {
        fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    fs::rename(temporary, path).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_ai_round_trips_and_defaults_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai.json");
        assert_eq!(PersistedAi::load_from(&path), PersistedAi::default());
        let value = PersistedAi {
            provider: AiProvider::Deepseek,
            model_id: Some("deepseek-chat".into()),
            openai_chatgpt: true,
            deepseek_thinking: false,
            allow_writes: true,
        };
        value.save_to(&path).unwrap();
        assert_eq!(PersistedAi::load_from(&path), value);
        let partial: PersistedAi = serde_json::from_str(r#"{"provider":"openai"}"#).unwrap();
        assert_eq!(partial.provider, AiProvider::Openai);
        assert!(partial.deepseek_thinking);
    }

    #[test]
    fn model_reconcile_and_role_names() {
        let models = vec![
            AiModel {
                id: "a".into(),
                label: "A".into(),
            },
            AiModel {
                id: "b".into(),
                label: "B".into(),
            },
        ];
        assert_eq!(reconcile_model_id(&models, Some("b")).as_deref(), Some("b"));
        assert_eq!(reconcile_model_id(&models, Some("z")).as_deref(), Some("a"));
        assert_eq!(reconcile_model_id(&[], Some("a")), None);
        assert_eq!(AiProvider::Google.role_name(AiRole::Model), "model");
        assert_eq!(AiProvider::Openai.role_name(AiRole::Model), "assistant");
        assert!(!AiProvider::Openai.uses_api_key(true));
        assert!(AiProvider::Google.uses_api_key(true));
    }
}
