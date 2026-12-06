//! The SSH host-key trust prompt.
//!
//! One challenge is on screen at a time, first in first out. Trusting saves the
//! public key to the user's `known_hosts` and replays the operation that
//! discovered it; rejecting drops the challenge and never writes anything.

use super::*;
use crate::state::modals::{ConfirmAction, ConfirmDialogState, SshTrustPrompt};

pub(super) fn ssh_trust_prompt(
    prompt: &SshTrustPrompt,
    total: usize,
    p: &CellarPalette,
    vp: Viewport,
) -> El {
    let key = &prompt.key;
    let confirm_label = prompt.confirm_label();
    let retry = match &prompt.retry {
        crate::state::modals::SshRetry::Saved { .. } => "Saved connection",
        crate::state::modals::SshRetry::Test { .. } => "Editor test",
    };
    let banner = ui::pill(
        match total {
            0 | 1 => "1 of 1".to_owned(),
            _ => format!("1 of {total}"),
        },
        p.warn,
        p.warn_soft,
        p,
    );

    let body = col()
        .w_full()
        .min_h(0.0)
        .max_h(vp.body_height(p, 40.))
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .padding(p.px(14.))
        .gap(p.px(10.))
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .child(banner)
                .child(ui::hint(
                    format!("Discovered while connecting · {retry}"),
                    p,
                )),
        )
        .child(
            col()
                .w_full()
                .gap(p.px(4.))
                .child(ui::form_row(
                    "Host",
                    None,
                    p,
                    ui::mono(format!("{}:{}", key.host, key.port), p),
                ))
                .child(ui::form_row(
                    "Algorithm",
                    None,
                    p,
                    ui::mono(key.algorithm.clone(), p),
                )),
        )
        .child(
            col()
                .w_full()
                .gap(p.px(4.))
                .child(ui::section_label("SHA256 fingerprint", p))
                .child(
                    row()
                        .key("ssh-trust-fingerprint")
                        .w_full()
                        .padding(p.px(8.))
                        .radius(p.px(4.))
                        .border(1.0, p.border_strong)
                        .fill(p.inset)
                        .child(
                            text(key.fingerprint.clone())
                                .font(TextStyle::new(p.px(12.), 500.).mono())
                                .color(p.fg)
                                .wrap(),
                        ),
                ),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .child(
                    icon(&crate::assets::TRIANGLE_ALERT, p.px(12.))
                        .color(p.warn)
                        .a11y_hidden(),
                )
                .child(ui::status_line(
                    "A changed or revoked key can mean the host is impersonated. Cellar never \
                     offers to trust one: fix the key on the server you expected instead.",
                    p.warn,
                    p,
                )),
        )
        .child(ui::label(
            "Trusting saves this public key to your SSH known_hosts file and replays the \
             operation that discovered it.",
            p,
        ));

    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::hint("Verify the fingerprint out of band first.", p))
            .child(el().grow(1.0))
            .child(
                ui::button("ssh-trust-reject", "Reject", ButtonKind::Secondary, true, p)
                    .on_press(reject),
            )
            .child(
                ui::button(
                    "ssh-trust-accept",
                    confirm_label,
                    ButtonKind::Primary,
                    true,
                    p,
                )
                .on_press(trust),
            ),
        p,
    );

    ui::panel(
        "ssh-trust",
        p,
        vp,
        PanelSize::auto(560.0),
        ui::header(
            "ssh-trust",
            prompt.title(),
            Some(&crate::assets::SSH),
            None,
            p,
            reject,
        ),
        body,
        footer,
    )
}

/// Dropping the challenge leaves the connection unopened; the next queued
/// error gets the dialog slot.
fn reject(app: &mut CellarApp) {
    app.modals.ssh_trust.pop_front();
    app.show_next_connection_error();
}

/// Trusting reuses the confirmation path so the key is written, the queue is
/// advanced, and the original operation is replayed exactly once.
fn trust(app: &mut CellarApp) {
    let Some(prompt) = app.modals.ssh_trust.front().cloned() else {
        return;
    };
    app.modals.confirm = Some(ConfirmDialogState::new(
        prompt.title(),
        prompt.message(),
        prompt.confirm_label(),
        ConfirmAction::TrustSsh(prompt),
    ));
    app.resolve_confirmation(true);
}
