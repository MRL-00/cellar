//! The connection editor's SSH tab: the tunnel toggle, the jump-host hop, and
//! the authentication method each hop uses.

use super::*;
use crate::state::modals::{ConnectionEditorState, SshHopState};
use cellar_core::driver::SshAuthMethod;

/// The hop an SSH field belongs to, for lenses and handlers.
pub(super) fn hop_mut(app: &mut CellarApp, jump: bool) -> &mut SshHopState {
    let editor = connection::editor_mut(app);
    if jump {
        &mut editor.ssh_jump
    } else {
        &mut editor.ssh_server
    }
}

pub(super) fn ssh_panel(
    editor: &ConnectionEditorState,
    p: &CellarPalette,
    k: &rune_kit::Kit,
) -> El {
    if !editor.engine.supports_ssh() {
        let mut panel = col()
            .w_full()
            .gap(p.px(8.))
            .key("editor-ssh")
            .child(ui::label(
                "SSH tunnelling supports PostgreSQL (Supabase, Neon), MySQL (PlanetScale), and \
                 SQL Server. Azure SQL is not supported.",
                p,
            ));
        if editor.ssh_enabled {
            panel = panel.child(
                ui::button(
                    "editor-ssh-remove",
                    "Remove saved tunnel",
                    ButtonKind::Secondary,
                    true,
                    p,
                )
                .on_press(|app: &mut CellarApp| {
                    let editor = connection::editor_mut(app);
                    editor.ssh_enabled = false;
                }),
            );
        }
        return panel;
    }

    let mut panel = col()
        .w_full()
        .gap(p.px(10.))
        .key("editor-ssh")
        .child(ui::form_row(
            "Use SSH tunnel",
            None,
            p,
            ui::toggle("editor-ssh-toggle", editor.ssh_enabled, p).on_press(
                |app: &mut CellarApp| {
                    let editor = connection::editor_mut(app);
                    editor.ssh_enabled = !editor.ssh_enabled;
                    editor.message = None;
                },
            ),
        ));
    if !editor.ssh_enabled {
        return panel;
    }
    panel = panel
        .child(host_panel(&editor.ssh_server, false, p, k))
        .child(ui::form_row(
            "Use jump host",
            Some("A bastion in front of the tunnel target"),
            p,
            ui::toggle("editor-ssh-jump-toggle", editor.ssh_jump_enabled, p).on_press(
                |app: &mut CellarApp| {
                    let editor = connection::editor_mut(app);
                    editor.ssh_jump_enabled = !editor.ssh_jump_enabled;
                    editor.message = None;
                },
            ),
        ));
    if editor.ssh_jump_enabled {
        panel = panel.child(host_panel(&editor.ssh_jump, true, p, k));
    }
    panel.child(ui::hint(
        "The database host and port are resolved from the SSH server. Unknown host keys are \
         shown for fingerprint verification before they are trusted; a changed or revoked key is \
         blocked. Passwords and key passphrases are saved in the OS keychain.",
        p,
    ))
}

fn host_panel(hop: &SshHopState, jump: bool, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    let scope = if jump { "jump" } else { "ssh" };
    let title = if jump { "Jump host" } else { "SSH server" };
    let mut panel = col()
        .w_full()
        .gap(p.px(8.))
        .key(format!("editor-{scope}-panel"))
        .child(
            text(title)
                .font(TextStyle::new(p.px(12.), 500.))
                .color(p.fg_secondary),
        )
        .child(ui::form_row(
            "Host",
            None,
            p,
            row()
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .gap(p.px(6.))
                .child(ui::field_box(
                    ui::input(&hop.host, "bastion.example.com", true, p)
                        .on_edit(move |app: &mut CellarApp| &mut hop_mut(app, jump).host)
                        .build(k)
                        .key(format!("editor-{scope}-host"))
                        .grow(1.0),
                    p,
                ))
                .child(
                    row().w(p.px(70.)).child(ui::field_box(
                        ui::input(&hop.port, "22", true, p)
                            .on_edit(move |app: &mut CellarApp| &mut hop_mut(app, jump).port)
                            .build(k)
                            .key(format!("editor-{scope}-port"))
                            .grow(1.0),
                        p,
                    )),
                ),
        ))
        .child(ui::form_row(
            "User",
            None,
            p,
            ui::field_box(
                ui::input(&hop.user, "deploy", true, p)
                    .on_edit(move |app: &mut CellarApp| &mut hop_mut(app, jump).user)
                    .build(k)
                    .key(format!("editor-{scope}-user"))
                    .grow(1.0),
                p,
            ),
        ))
        .child(ui::form_row(
            "Authentication",
            None,
            p,
            authentication(hop, jump, scope, p),
        ));
    if hop.auth_method == SshAuthMethod::Password {
        panel = panel.child(ui::form_row(
            "Password",
            None,
            p,
            secret_field(hop, jump, scope, SecretField::Password, "editor", p, k),
        ));
    }
    if hop.auth_method == SshAuthMethod::PrivateKey {
        panel = panel
            .child(ui::form_row(
                "Private key",
                Some("Path to a local private key"),
                p,
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_center()
                    .gap(p.px(6.))
                    .child(ui::field_box(
                        ui::input(&hop.private_key_path, "~/.ssh/id_ed25519", true, p)
                            .on_edit(move |app: &mut CellarApp| {
                                &mut hop_mut(app, jump).private_key_path
                            })
                            .build(k)
                            .key(format!("editor-{scope}-key"))
                            .grow(1.0),
                        p,
                    ))
                    .child(
                        ui::button(
                            format!("editor-{scope}-pick-key"),
                            "Choose…",
                            ButtonKind::Secondary,
                            true,
                            p,
                        )
                        .on_press_tx(
                            move |_: &mut CellarApp, tx: &mut rune::Tx| {
                                tx.open_file(
                                    rune::FileDialogOptions::new(),
                                    move |app: &mut CellarApp, result, _| {
                                        let Ok(Some(path)) = result else {
                                            return;
                                        };
                                        hop_mut(app, jump)
                                            .private_key_path
                                            .replace_text(path.to_string_lossy().into_owned());
                                    },
                                );
                            },
                        ),
                    ),
            ))
            .child(ui::form_row(
                "Passphrase",
                Some("For encrypted private keys"),
                p,
                secret_field(hop, jump, scope, SecretField::Passphrase, "editor", p, k),
            ));
    }
    panel
}

fn authentication(hop: &SshHopState, jump: bool, scope: &'static str, p: &CellarPalette) -> El {
    let mut track = ui::segment_track(p).key(format!("editor-{scope}-auth"));
    for (method, label) in [
        (SshAuthMethod::Agent, "SSH agent"),
        (SshAuthMethod::PrivateKey, "Private key"),
        (SshAuthMethod::Password, "Password"),
    ] {
        track = track.child(
            ui::segment(
                format!("editor-{scope}-auth-{}", auth_slug(method)),
                label,
                hop.auth_method == method,
                p,
            )
            .on_press(move |app: &mut CellarApp| {
                hop_mut(app, jump).auth_method = method;
            }),
        );
    }
    track
}

fn auth_slug(method: SshAuthMethod) -> &'static str {
    match method {
        SshAuthMethod::Agent => "agent",
        SshAuthMethod::Password => "password",
        SshAuthMethod::PrivateKey => "key",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SecretField {
    Password,
    Passphrase,
}

impl SecretField {
    fn key(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Passphrase => "passphrase",
        }
    }
}

fn secret_field(
    hop: &SshHopState,
    jump: bool,
    scope: &'static str,
    field: SecretField,
    prefix: &'static str,
    p: &CellarPalette,
    k: &rune_kit::Kit,
) -> El {
    let clearing = match field {
        SecretField::Password => hop.clear_password,
        SecretField::Passphrase => hop.clear_passphrase,
    };
    // A blank field keeps the saved secret, so clearing needs its own control —
    // and only a saved method that could have stored one offers it.
    let stored = match field {
        SecretField::Password => hop.saved_auth_method == Some(SshAuthMethod::Password),
        SecretField::Passphrase => hop.saved_auth_method == Some(SshAuthMethod::PrivateKey),
    };
    let clear_label = match (clearing, field) {
        (false, SecretField::Password) => "Clear saved password",
        (true, SecretField::Password) => "Keep saved password",
        (false, SecretField::Passphrase) => "Clear saved passphrase",
        (true, SecretField::Passphrase) => "Keep saved passphrase",
    };
    let mut input_row = row()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(p.px(6.))
        .child(ui::field_box(
            ui::input(
                match field {
                    SecretField::Password => &hop.password,
                    SecretField::Passphrase => &hop.passphrase,
                },
                if clearing { "(cleared on save)" } else { "" },
                true,
                p,
            )
            .secure()
            .on_edit(move |app: &mut CellarApp| {
                let hop = hop_mut(app, jump);
                match field {
                    SecretField::Password => &mut hop.password,
                    SecretField::Passphrase => &mut hop.passphrase,
                }
            })
            .build(k)
            .key(format!("{prefix}-{scope}-{}", field.key()))
            .grow(1.0),
            p,
        ));
    if stored {
        input_row = input_row.child(
            ui::button(
                format!("{prefix}-{scope}-clear-{}", field.key()),
                clear_label,
                ButtonKind::Ghost,
                true,
                p,
            )
            .on_press(move |app: &mut CellarApp| {
                let hop = hop_mut(app, jump);
                match field {
                    SecretField::Password => hop.clear_password = !hop.clear_password,
                    SecretField::Passphrase => hop.clear_passphrase = !hop.clear_passphrase,
                }
            }),
        );
    }
    input_row
}
