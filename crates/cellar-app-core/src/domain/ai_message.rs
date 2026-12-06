//! AI chat transcript entries.

#[derive(Clone, Debug)]
pub struct AiMessage {
    pub role: AiRole,
    pub content: String,
    pub api_content: Option<String>,
    pub error: bool,
    pub total_tokens: Option<u64>,
    /// The model that produced a reply; `None` for user turns.
    pub model: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiRole {
    User,
    Model,
}
