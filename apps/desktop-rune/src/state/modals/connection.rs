//! Connection editor, SSH hops, and the importer's candidate list.

use super::*;

// ---------------------------------------------------------------------------------------------
// Connection editor
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionEditorTab {
    General,
    Ssh,
    Ssl,
    Options,
}

impl ConnectionEditorTab {
    pub const ALL: [ConnectionEditorTab; 4] = [
        ConnectionEditorTab::General,
        ConnectionEditorTab::Ssh,
        ConnectionEditorTab::Ssl,
        ConnectionEditorTab::Options,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Ssh => "SSH tunnel",
            Self::Ssl => "SSL",
            Self::Options => "Options",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorBusy {
    Testing,
    Saving,
}

/// One SSH hop: the server, or the jump host in front of it.
pub struct SshHopState {
    pub host: TextEdit,
    pub port: TextEdit,
    pub user: TextEdit,
    pub auth_method: SshAuthMethod,
    pub private_key_path: TextEdit,
    pub password: TextEdit,
    pub passphrase: TextEdit,
    /// Auth method the saved connection used, so clear controls only appear
    /// for a method a keychain value can exist for.
    pub saved_auth_method: Option<SshAuthMethod>,
    pub clear_password: bool,
    pub clear_passphrase: bool,
}

impl SshHopState {
    pub fn empty() -> Self {
        Self::from_config(None)
    }

    pub fn from_config(config: Option<&SshHostConfig>) -> Self {
        Self {
            host: TextEdit::new(config.map(|hop| hop.host.clone()).unwrap_or_default()),
            port: TextEdit::new(
                config
                    .map(|hop| hop.port.to_string())
                    .unwrap_or_else(|| "22".into()),
            ),
            user: TextEdit::new(config.map(|hop| hop.user.clone()).unwrap_or_default()),
            auth_method: config
                .map(|hop| hop.auth_method)
                .unwrap_or(SshAuthMethod::Agent),
            private_key_path: TextEdit::new(
                config
                    .and_then(|hop| hop.private_key_path.clone())
                    .unwrap_or_default(),
            ),
            password: TextEdit::new(""),
            passphrase: TextEdit::new(""),
            saved_auth_method: config.map(|hop| hop.auth_method),
            clear_password: false,
            clear_passphrase: false,
        }
    }

    pub fn host_text(&self) -> &str {
        self.host.text.trim()
    }

    pub fn port_value(&self) -> u16 {
        self.port.text.trim().parse().unwrap_or(22)
    }

    pub fn to_config(&self) -> SshHostConfig {
        SshHostConfig {
            host: self.host_text().to_owned(),
            port: self.port_value(),
            user: self.user.text.trim().to_owned(),
            auth_method: self.auth_method,
            private_key_path: (!self.private_key_path.text.trim().is_empty())
                .then(|| self.private_key_path.text.trim().to_owned()),
        }
    }
}

/// The connection editor: every engine, SSL, SSH, and tagging field.
pub struct ConnectionEditorState {
    pub original: Option<ConnectionConfig>,
    pub engine: Engine,
    pub tab: ConnectionEditorTab,
    pub ssh_enabled: bool,
    pub ssh_server: SshHopState,
    pub ssh_jump_enabled: bool,
    pub ssh_jump: SshHopState,
    pub ssl_mode: SslMode,
    pub env_tag: EnvTag,
    pub name: TextEdit,
    pub host: TextEdit,
    pub port: TextEdit,
    pub database: TextEdit,
    pub user: TextEdit,
    pub password: TextEdit,
    pub application_name: TextEdit,
    pub color: TextEdit,
    pub busy: Option<EditorBusy>,
    pub message: Option<Result<String, String>>,
    /// Bumped on every open so stale async results are dropped.
    pub generation: u64,
}

impl ConnectionEditorState {
    pub fn new(config: Option<ConnectionConfig>) -> Self {
        let engine = config
            .as_ref()
            .map(|config| config.engine)
            .unwrap_or(Engine::Postgres);
        let ssh = config.as_ref().and_then(|config| config.ssh.as_ref());
        Self {
            original: config.clone(),
            engine,
            tab: ConnectionEditorTab::General,
            ssh_enabled: ssh.is_some(),
            ssh_server: SshHopState::from_config(ssh.map(|tunnel| &tunnel.server)),
            ssh_jump_enabled: ssh.and_then(|tunnel| tunnel.jump_host.as_ref()).is_some(),
            ssh_jump: SshHopState::from_config(ssh.and_then(|tunnel| tunnel.jump_host.as_ref())),
            ssl_mode: config
                .as_ref()
                .map(|config| config.ssl_mode)
                .unwrap_or(SslMode::Prefer),
            env_tag: config
                .as_ref()
                .and_then(|config| config.env_tag)
                .unwrap_or(EnvTag::Local),
            name: TextEdit::new(config.as_ref().map(|c| c.name.clone()).unwrap_or_default()),
            host: TextEdit::new(config.as_ref().map(|c| c.host.clone()).unwrap_or_default()),
            port: TextEdit::new(
                config
                    .as_ref()
                    .map(|c| c.port.to_string())
                    .unwrap_or_else(|| "5432".into()),
            ),
            database: TextEdit::new(
                config
                    .as_ref()
                    .map(|c| c.database.clone())
                    .unwrap_or_default(),
            ),
            user: TextEdit::new(config.as_ref().map(|c| c.user.clone()).unwrap_or_default()),
            password: TextEdit::new(""),
            application_name: TextEdit::new(
                config
                    .as_ref()
                    .and_then(|c| c.application_name.clone())
                    .unwrap_or_default(),
            ),
            color: TextEdit::new(
                config
                    .as_ref()
                    .and_then(|c| c.color.clone())
                    .unwrap_or_default(),
            ),
            busy: None,
            message: None,
            generation: 0,
        }
    }

    pub fn title(&self) -> &'static str {
        if self.original.is_some() {
            "Edit connection"
        } else {
            "New connection"
        }
    }

    pub fn port_value(&self) -> u16 {
        self.port.text.trim().parse().unwrap_or(0)
    }

    pub fn is_production(&self) -> bool {
        self.env_tag == EnvTag::Prod
    }
}

// ---------------------------------------------------------------------------------------------
// SSH trust
// ---------------------------------------------------------------------------------------------

/// What to retry once the user trusts an unknown host key.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum SshRetry {
    Saved {
        connection_id: String,
        revision: u64,
        reconnect: bool,
        refresh: bool,
    },
    Test {
        editor_generation: u64,
        config: ConnectionConfig,
    },
}

/// One "unknown SSH host key" challenge waiting for the user.
#[derive(Clone, Debug)]
pub struct SshTrustPrompt {
    pub key: SshHostKey,
    pub retry: SshRetry,
}

impl SshTrustPrompt {
    pub fn title(&self) -> &'static str {
        "Unknown SSH host key"
    }

    pub fn confirm_label(&self) -> &'static str {
        match self.retry {
            SshRetry::Saved { .. } => "Trust & Connect",
            SshRetry::Test { .. } => "Trust & Test",
        }
    }

    pub fn message(&self) -> String {
        format!(
            "Host: {}:{}\nAlgorithm: {}\nSHA256 fingerprint:\n{}\n\nVerify this fingerprint with your server administrator through a separate, trusted channel before continuing. Trusting saves this public key to your SSH known_hosts file. Cancel if you cannot verify it.",
            self.key.host, self.key.port, self.key.algorithm, self.key.fingerprint,
        )
    }
}

/// Prompts queued behind the dialog currently on screen.
#[derive(Default)]
pub struct SshTrustQueue {
    queue: VecDeque<SshTrustPrompt>,
}

impl SshTrustQueue {
    pub fn push_back(&mut self, prompt: SshTrustPrompt) {
        self.queue.push_back(prompt);
    }

    pub fn push_front(&mut self, prompt: SshTrustPrompt) {
        self.queue.push_front(prompt);
    }

    pub fn pop_front(&mut self) -> Option<SshTrustPrompt> {
        self.queue.pop_front()
    }

    pub fn front(&self) -> Option<&SshTrustPrompt> {
        self.queue.front()
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn clear(&mut self) {
        self.queue.clear();
    }

    /// Drops prompts whose owning connection/editor has moved on.
    pub fn retain_current(&mut self, mut is_current: impl FnMut(&SshRetry) -> bool) {
        self.queue.retain(|prompt| is_current(&prompt.retry));
    }
}

// ---------------------------------------------------------------------------------------------
// Connection import (DataGrip / TablePlus)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportSource {
    DataGrip,
    TablePlus,
}

impl ImportSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::DataGrip => "DataGrip",
            Self::TablePlus => "TablePlus",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::DataGrip => {
                "Passwords aren't stored by DataGrip — add them now or on first connect."
            }
            Self::TablePlus => {
                "Passwords aren't stored by TablePlus — add them now or on first connect. SSH settings aren't imported; configure the SSH tunnel tab before connecting to a tunnelled database."
            }
        }
    }
}

pub struct ImportCandidateState {
    pub config: ConnectionConfig,
    pub folder: Option<String>,
    pub selected: bool,
    pub conflict: bool,
    pub database: TextEdit,
    pub password: TextEdit,
}

pub struct ConnectionImportState {
    pub source: ImportSource,
    pub candidates: Vec<ImportCandidateState>,
    pub skipped: Vec<String>,
    pub message: Option<Result<String, String>>,
    pub importing: bool,
}
