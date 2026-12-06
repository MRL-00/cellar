//! The confirmation dialog: destructive actions, reconnects, and the deferred
//! connection-error queue.
//!
//! Laid out as the GPUI client's confirmation card: a 420 pt panel with the
//! title, the message lines, and the two actions at the end — no header band and
//! no footer band, so the sentence you are agreeing to is the first thing on the
//! card.
//!
//! A bare Return cancels — the dialog autofocuses Cancel, as AppKit dialogs do
//! — so confirming always takes a deliberate second action.

use super::*;
use crate::state::modals::ConfirmAction;
use crate::theme::CellarPalette;

pub(super) fn confirm_dialog(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let dialog = app.modals.confirm.as_ref()?;
    let danger = dialog.danger || matches!(dialog.action, ConfirmAction::RemoveConnection(_));
    let queued = app.modals.pending_connection_errors.len();
    let connect_error = matches!(dialog.action, ConfirmAction::Reconnect(_));

    let mut body = col()
        .w_full()
        .min_w(0.0)
        .gap(p.px(12.))
        .key("confirm-body")
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .child(
                    icon(
                        if danger {
                            &crate::assets::TRIANGLE_ALERT
                        } else {
                            &crate::assets::INFO
                        },
                        p.px(13.),
                    )
                    .color(if danger { p.prod } else { p.accent })
                    .a11y_hidden(),
                )
                .child(
                    text(dialog.title.clone())
                        .font(TextStyle::new(p.px(14.), 600.))
                        .color(p.fg)
                        .wrap()
                        .grow(1.0),
                ),
        );
    // Long server errors keep their line breaks rather than collapsing into one
    // paragraph, and scroll instead of growing past the panel.
    let mut message = col()
        .w_full()
        .min_w(0.0)
        .max_h(p.px(220.))
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    for line in dialog.message.lines() {
        message = message.child(
            text(line.to_owned())
                .font(TextStyle::new(p.px(13.), 400.).lh(p.px(21.)))
                .color(p.fg_secondary)
                .wrap(),
        );
    }
    body = body.child(message);
    if danger {
        body = body.child(ui::status_line(
            "This action can destroy data. It cannot be undone from Cellar.",
            p.prod,
            p,
        ));
    }
    if connect_error && queued > 0 {
        body = body.child(ui::hint(
            format!("{queued} more connection error(s) are queued."),
            p,
        ));
    }
    if danger {
        body = body.child(ui::hint(
            "Return cancels · choose the red action to continue",
            p,
        ));
    } else {
        body = body.child(ui::hint("Return cancels · Escape closes", p));
    }

    body = body.child(
        row()
            .w_full()
            .items_center()
            .justify_end()
            .gap(p.px(8.))
            .child(
                ui::button(
                    "confirm-cancel",
                    dialog.cancel_label.clone(),
                    ButtonKind::Secondary,
                    true,
                    p,
                )
                .on_press(|app: &mut CellarApp| app.resolve_confirmation(false)),
            )
            .child(
                ui::button(
                    "confirm-accept",
                    dialog.confirm_label.clone(),
                    if danger {
                        ButtonKind::Danger
                    } else {
                        ButtonKind::Primary
                    },
                    true,
                    p,
                )
                .on_press(|app: &mut CellarApp| app.resolve_confirmation(true)),
            ),
    );

    Some(ui::card("confirm", p, vp, PanelSize::auto(420.0), body))
}
