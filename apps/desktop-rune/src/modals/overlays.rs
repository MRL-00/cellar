//! Pointer-anchored menus and the two floating surfaces the shell owns: the
//! updater toast and the AI context popover.

use super::*;
use crate::assets::{CHECK, CLOSE};
use crate::state::modals::PaletteAction;
use crate::theme::CellarPalette;

/// The sidebar's connection context menu.
pub(super) fn connection_menu(
    app: &CellarApp,
    connection_id: String,
    x: f32,
    y: f32,
    p: &CellarPalette,
) -> El {
    let k = &app.theme.kit;
    let mut menu = col()
        .key("connection-menu")
        .absolute(x, y)
        .w(p.px(200.))
        .py(p.px(4.))
        .radius(p.px(6.))
        .border(1.0, p.border_strong)
        .fill(p.panel_raised)
        .shadow(p.px(4.), p.px(16.), p.overlay);
    let entries: [(&'static str, PaletteAction); 3] = [
        ("Edit connection", PaletteAction::NewConnection),
        (
            "Refresh schema",
            PaletteAction::RefreshConnection(connection_id.clone()),
        ),
        (
            "Toggle connection",
            PaletteAction::ToggleConnection(connection_id.clone()),
        ),
    ];
    for (label, action) in entries {
        let id = connection_id.clone();
        menu = menu.child(
            row()
                .key(format!("connection-menu-{label}"))
                .h(p.px(24.))
                .px(p.px(8.))
                .items_center()
                .hover_fill(p.menu_hover)
                .on_press_tx(
                    move |app: &mut CellarApp, tx: &mut rune::Tx| match &action {
                        PaletteAction::NewConnection => app.edit_connection(&id),
                        other => app.run_palette_action(other.clone(), tx),
                    },
                )
                .child(text(label).font(k.ty.small).color(p.fg)),
        );
    }
    menu
}

/// The "update available" toast, top-right under the titlebar.
pub(super) fn updater_toast(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let status = app.modals.updater.status.label();
    let version = app
        .modals
        .updater
        .available()
        .map(|update| update.version.clone());
    row()
        .key("updater-toast")
        .absolute(p.px(16.), p.px(56.))
        .w(p.px(360.))
        .padding(p.px(10.))
        .gap(p.px(8.))
        .items_center()
        .radius(p.px(8.))
        .border(1.0, p.border_strong)
        .fill(p.panel_raised)
        .shadow(p.px(4.), p.px(20.), p.overlay)
        .child(icon(&CHECK, p.px(14.)).color(p.insert).a11y_hidden())
        .child(
            col()
                .grow(1.0)
                .gap(p.px(2.))
                .child(
                    text("Update available")
                        .font(TextStyle::new(p.px(11.5), 600.))
                        .color(p.fg),
                )
                .child(text(status).font(k.ty.small).color(p.fg_muted)),
        )
        .child(
            row()
                .key("updater-install")
                .h(p.px(20.))
                .px(p.px(8.))
                .center()
                .radius(p.px(4.))
                .fill(p.accent)
                .on_press(|app: &mut CellarApp| app.install_update())
                .child(
                    text("Install")
                        .font(TextStyle::new(p.px(11.), 500.))
                        .color(p.accent_fg),
                ),
        )
        .child(
            row()
                .key("updater-dismiss")
                .size(p.px(20.), p.px(20.))
                .center()
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .on_press(|app: &mut CellarApp| app.dismiss_update())
                .child(icon(&CLOSE, p.px(10.)).color(p.fg_muted).a11y_hidden()),
        )
        .children(version.map(|version| {
            text(version)
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.fg_muted)
        }))
}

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
