//! What the connection editor's buttons do: test, save, duplicate, delete, and
//! the config/secrets the runtime receives.

use super::*;
use crate::state::modals::{
    ConfirmAction, ConfirmDialogState, ConnectionEditorState, EditorBusy, SshHopState,
};
use cellar_core::driver::Engine;

pub(super) use super::connection::editor_mut;

/// Whether the engine's required fields are filled, as the GPUI footer did.
pub(super) fn can_save(editor: &ConnectionEditorState) -> bool {
    let filled = |edit: &rune::TextEdit| !edit.text.trim().is_empty();
    filled(&editor.name)
        && match editor.engine {
            Engine::Sqlite => filled(&editor.database),
            Engine::Cosmos => {
                filled(&editor.host) && (editor.original.is_some() || filled(&editor.password))
            }
            Engine::Convex => filled(&editor.host),
            Engine::Firestore => filled(&editor.host) && filled(&editor.database),
            _ => filled(&editor.host) && filled(&editor.database) && filled(&editor.user),
        }
}

/// In-memory credentials for a test or a save. A disabled hop contributes
/// nothing, so a stale password cannot ride along with an unrelated engine.
pub(super) fn secrets_for(
    editor: &ConnectionEditorState,
) -> cellar_core::driver::ConnectionSecrets {
    let optional =
        |edit: &rune::TextEdit| (!edit.text.trim().is_empty()).then(|| edit.text.trim().to_owned());
    let hop = |hop: &SshHopState, enabled: bool| {
        if !enabled {
            return (None, None);
        }
        (
            (!hop.clear_password)
                .then(|| optional(&hop.password))
                .flatten(),
            (!hop.clear_passphrase)
                .then(|| optional(&hop.passphrase))
                .flatten(),
        )
    };
    let (ssh_password, ssh_key_passphrase) = hop(&editor.ssh_server, editor.ssh_enabled);
    let (jump_password, jump_key_passphrase) = hop(&editor.ssh_jump, editor.ssh_enabled);
    cellar_core::driver::ConnectionSecrets {
        password: optional(&editor.password),
        ssh_password,
        ssh_key_passphrase,
        jump_password,
        jump_key_passphrase,
    }
}

pub(super) fn test_connection(app: &mut CellarApp) {
    let Some(editor) = app.modals.connection_editor.as_ref() else {
        return;
    };
    let Some(config) = build_config(editor.original.as_ref(), editor) else {
        return;
    };
    let secrets = secrets_for(editor);
    let generation = editor.generation;
    let editor = editor_mut(app);
    editor.busy = Some(EditorBusy::Testing);
    editor.message = None;
    app.spawn_test_connection(config, secrets, generation);
}

pub(super) fn save_connection(app: &mut CellarApp) {
    let Some(editor) = app.modals.connection_editor.as_ref() else {
        return;
    };
    let Some(config) = build_config(editor.original.as_ref(), editor) else {
        return;
    };
    let secrets = secrets_for(editor);
    editor_mut(app).busy = Some(EditorBusy::Saving);
    app.spawn_save_connection(config, secrets, true);
}

/// Duplicate saves nothing: it opens a new-connection editor seeded from the
/// current values, with a fresh id so saving cannot overwrite the original.
pub(super) fn duplicate_connection(app: &mut CellarApp) {
    let Some(editor) = app.modals.connection_editor.as_ref() else {
        return;
    };
    let Some(mut config) = build_config(editor.original.as_ref(), editor) else {
        return;
    };
    let tab = editor.tab;
    config.id = format!("conn-{}", uuid::Uuid::new_v4());
    config.name = format!("{} copy", config.name);
    let mut duplicate = ConnectionEditorState::new(Some(config));
    duplicate.original = None;
    duplicate.tab = tab;
    duplicate.generation = editor.generation.wrapping_add(1);
    app.modals.connection_editor = Some(duplicate);
}

pub(super) fn delete_connection(app: &mut CellarApp) {
    let Some(editor) = app.modals.connection_editor.as_ref() else {
        return;
    };
    let Some(original) = editor.original.as_ref() else {
        return;
    };
    let id = original.id.clone();
    let name = original.name.clone();
    app.modals.confirm = Some(
        ConfirmDialogState::new(
            format!("Remove {name}?"),
            "This deletes the saved connection, its keychain entries, and its \
             remembered layout. Open tabs stay open until you close them.",
            "Remove",
            ConfirmAction::RemoveConnection(id),
        )
        .danger(true),
    );
}

/// The config the editor's fields describe, or `None` when the required fields
/// are empty. Never includes a secret.
pub(super) fn build_config(
    original: Option<&cellar_core::driver::ConnectionConfig>,
    editor: &ConnectionEditorState,
) -> Option<cellar_core::driver::ConnectionConfig> {
    let name = editor.name.text.trim();
    if name.is_empty() {
        return None;
    }
    Some(cellar_core::driver::ConnectionConfig {
        id: original
            .map(|config| config.id.clone())
            .unwrap_or_else(|| format!("conn-{}", uuid::Uuid::new_v4())),
        name: name.to_owned(),
        engine: editor.engine,
        host: editor.host.text.trim().to_owned(),
        port: editor.port_value(),
        database: editor.database.text.trim().to_owned(),
        user: editor.user.text.trim().to_owned(),
        ssl_mode: editor.ssl_mode,
        ssh: (editor.ssh_enabled && editor.engine.supports_ssh()).then(|| {
            cellar_core::driver::SshTunnelConfig {
                server: editor.ssh_server.to_config(),
                jump_host: editor.ssh_jump_enabled.then(|| editor.ssh_jump.to_config()),
            }
        }),
        env_tag: Some(editor.env_tag),
        application_name: (!editor.application_name.text.trim().is_empty())
            .then(|| editor.application_name.text.trim().to_owned()),
        color: (!editor.color.text.trim().is_empty()).then(|| editor.color.text.trim().to_owned()),
    })
}
