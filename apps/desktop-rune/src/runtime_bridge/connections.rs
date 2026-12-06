//! Connection lifecycle: connect, disconnect, refresh, test, save, delete.

use std::sync::Arc;

use cellar_core::driver::{ConnectionConfig, ConnectionSecrets};
use cellar_core::error::CellarError;

use crate::runtime_bridge::{AppEvent, ConnectedPayload, SshRetry};
use crate::state::CellarApp;
use crate::state::modals::SshTrustPrompt;

impl CellarApp {
    /// Open (or reopen) a saved connection and introspect its schema.
    pub fn spawn_connect(&mut self, connection_id: impl Into<String>) {
        let connection_id = connection_id.into();
        if !self.model.begin_connect(&connection_id) {
            return;
        }
        self.spawn_introspect(connection_id, false, false);
    }

    /// Reconnect a connection whose pool was lost, retrying failed tabs.
    pub fn spawn_reconnect(&mut self, connection_id: impl Into<String>) {
        let connection_id = connection_id.into();
        if !self.model.begin_reconnect(&connection_id) {
            return;
        }
        self.spawn_introspect(connection_id, true, true);
    }

    /// Refresh the cached schema tree without dropping an open pool.
    pub fn spawn_refresh_connection(&mut self, connection_id: impl Into<String>) {
        let connection_id = connection_id.into();
        if !self.model.begin_reconnect(&connection_id) {
            return;
        }
        self.spawn_introspect(connection_id, false, true);
    }

    fn spawn_introspect(&mut self, connection_id: String, reconnect: bool, refresh: bool) {
        let Some(revision) = self.model.connection_revision(&connection_id) else {
            return;
        };
        if !self
            .model
            .connection_revision_is_current(&connection_id, revision)
        {
            return;
        }
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        let task_id = connection_id.clone();
        let retry_id = connection_id.clone();
        self.runtime.spawn(async move {
            let outcome = async {
                let info = if reconnect {
                    registry.reconnect_saved(&task_id).await?
                } else {
                    registry.connect_saved(&task_id).await?
                };
                let databases = registry.introspect(&task_id, refresh).await?;
                Ok::<_, CellarError>(ConnectedPayload { info, databases })
            }
            .await;
            match outcome {
                Ok(payload) => bridge.send(AppEvent::Connected {
                    connection_id: task_id,
                    revision,
                    result: Ok(payload),
                }),
                Err(CellarError::SshHostKeyUnknown(key)) => bridge.send(AppEvent::SshTrustPrompt {
                    connection_id: task_id,
                    revision,
                    key: Box::new(key),
                    retry: SshRetry::Saved {
                        connection_id: retry_id,
                        revision,
                        reconnect,
                        refresh,
                    },
                }),
                Err(error) => bridge.send(AppEvent::Connected {
                    connection_id: task_id,
                    revision,
                    result: Err(error.to_string()),
                }),
            }
        });
    }

    /// Close a connection's pool and forget its schema.
    pub fn spawn_disconnect(&mut self, connection_id: impl Into<String>) {
        let connection_id = connection_id.into();
        if !self.model.begin_disconnect(&connection_id) {
            return;
        }
        let Some(revision) = self.model.connection_revision(&connection_id) else {
            return;
        };
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = registry
                .disconnect(&connection_id)
                .await
                .map_err(|error| error.to_string());
            bridge.send(AppEvent::Disconnected {
                connection_id,
                revision,
                result,
            });
        });
    }

    /// Test unsaved editor values without touching the saved connection list.
    pub fn spawn_test_connection(
        &mut self,
        config: ConnectionConfig,
        secrets: ConnectionSecrets,
        generation: u64,
    ) {
        let connection_id = config.id.clone();
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = registry
                .test_with_secrets(&config, secrets)
                .await
                .map_err(|error| match error {
                    CellarError::SshHostKeyUnknown(key) => {
                        // The editor turns this into a trust prompt on the UI side.
                        format!("SSH_HOST_KEY_UNKNOWN:{}", key.fingerprint)
                    }
                    other => other.to_string(),
                });
            bridge.send(AppEvent::ConnectionTested {
                connection_id,
                generation,
                result,
            });
        });
    }

    /// Save (or update) a connection, optionally connecting right after.
    pub fn spawn_save_connection(
        &mut self,
        config: ConnectionConfig,
        secrets: ConnectionSecrets,
        connect: bool,
    ) {
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = registry
                .save_with_secrets(config, &secrets)
                .await
                .map_err(|error| error.to_string());
            bridge.send(AppEvent::ConnectionSaved { result, connect });
        });
    }

    /// Delete a saved connection and its keychain entries.
    pub fn spawn_delete_connection(&mut self, connection_id: impl Into<String>) {
        let connection_id = connection_id.into();
        let registry = Arc::clone(&self.registry);
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = registry
                .delete_with_secret(&connection_id)
                .await
                .map_err(|error| error.to_string());
            bridge.send(AppEvent::ConnectionDeleted {
                connection_id,
                result,
            });
        });
    }

    /// Push a trust prompt for an unknown host key discovered while testing.
    pub fn queue_ssh_trust(&mut self, prompt: SshTrustPrompt) {
        self.modals.ssh_trust.push_back(prompt);
    }

    /// The retry a saved-connection prompt must run once trusted.
    pub fn trusted_ssh_retry(&self) -> Option<SshRetry> {
        self.modals
            .ssh_trust
            .front()
            .map(|prompt| prompt.retry.clone())
    }
}
