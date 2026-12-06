//! The confirmation dialog: destructive actions, reconnects, and the deferred
//! connection-error queue.
//!
//! A bare Return cancels — the dialog autofocuses Cancel, as AppKit dialogs do
//! — so confirming always takes a deliberate second action.

use super::*;
use crate::state::modals::ConfirmAction;
use crate::theme::CellarPalette;

pub(super) fn confirm_dialog(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let dialog = app.modals.confirm.as_ref()?;
    let danger = dialog.danger || matches!(dialog.action, ConfirmAction::RemoveConnection(_));
    let glyph = if danger {
        &crate::assets::TRIANGLE_ALERT
    } else {
        &crate::assets::INFO
    };
    let queued = app.modals.pending_connection_errors.len();
    let connect_error = matches!(dialog.action, ConfirmAction::Reconnect(_));

    let mut body = col().w_full().gap(p.px(10.)).child(
        row()
            .w_full()
            .items_center()
            .gap(p.px(10.))
            .child(
                row()
                    .size(p.px(28.), p.px(28.))
                    .center()
                    .radius(p.px(6.))
                    .fill(if danger { p.delete_soft } else { p.accent_soft })
                    .child(icon(glyph, p.px(15.)).color(if danger { p.prod } else { p.accent })),
            )
            .child(ui::label(dialog.title.clone(), p).grow(1.0)),
    );
    // Long server errors keep their line breaks rather than collapsing into one
    // paragraph, and scroll instead of growing past the panel.
    let mut message = col().w_full().max_h(p.px(220.)).scroll(rune::ScrollSpec {
        stick_bottom: false,
    });
    for line in dialog.message.lines() {
        message = message.child(
            text(line.to_owned())
                .font(TextStyle::new(p.px(12.5), 400.).lh(p.px(19.)))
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

    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::hint(
                if danger {
                    "Return cancels · choose the red action to continue"
                } else {
                    "Return cancels"
                },
                p,
            ))
            .child(el().grow(1.0))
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
        p,
    );

    Some(ui::panel(
        "confirm",
        p,
        vp,
        PanelSize::auto(420.0),
        ui::header(
            "confirm",
            &dialog.title,
            Some(glyph),
            None,
            p,
            |app: &mut CellarApp| app.resolve_confirmation(false),
        ),
        body,
        footer,
    ))
}
