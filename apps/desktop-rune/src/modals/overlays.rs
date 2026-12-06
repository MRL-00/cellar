//! The AI context popover: what the next AI prompt will carry.
//!
//! The sidebar's connection menu lives in [`crate::shell::sidebar_menu`] and the
//! update toast in [`crate::shell::toast`]; both are owned and painted by the
//! shell, so nothing here duplicates them.

use super::*;
use crate::theme::CellarPalette;

/// What the next AI prompt will carry, inspectable before it is sent.
pub(super) fn ai_context_popover(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let mut list = col().gap(p.px(2.));
    for chip in app.ai.context_chips.iter().take(20) {
        list = list.child(
            text(chip.clone())
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.fg_secondary),
        );
    }
    if app.ai.context_chips.is_empty() {
        list = list.child(
            text("No schema context attached")
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.fg_muted),
        );
    }
    col()
        .key("ai-context-popover")
        .absolute(p.px(24.), p.px(120.))
        .w(p.px(320.))
        .max_h(p.px(280.))
        .padding(p.px(8.))
        .gap(p.px(4.))
        .radius(p.px(6.))
        .border(1.0, p.border_strong)
        .fill(p.panel_raised)
        .shadow(p.px(4.), p.px(16.), p.overlay)
        .child(
            text("Context sent with your next prompt")
                .font(TextStyle::new(p.px(11.), 600.))
                .color(p.fg),
        )
        .child(
            col()
                .max_h(p.px(200.))
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(
            text(app.ai.context_preview.chars().take(400).collect::<String>())
                .font(k.ty.mono)
                .color(p.fg_muted)
                .wrap(),
        )
}
