//! Every overlay: dialogs, context menus, the updater toast, and the AI popovers.
//!
//! Each dialog renders from its state in [`crate::state::modals`] and calls back
//! into [`CellarApp`] through the same commands the menu and palette use, so a
//! dialog can never reach a code path the keyboard cannot.
//!
//! - `connection.rs` — the connection editor.
//! - `palette.rs` — the command palette and settings.
//! - `review.rs` — commit review, imports, setup transfer, compare dialogs.

mod connection;
mod palette;
mod review;

use rune::{Cx, El, TextStyle, col, el, icon, row, text};

use crate::assets::{CHECK, CLOSE, TRIANGLE_ALERT};
use crate::state::CellarApp;
use crate::state::modals::{
    CompareSide, ConfirmAction, ConnectionEditorTab, Dialog, PaletteAction, SetupTransferMode,
    SshRetry,
};
use crate::state::workspace_ui::tab_key;
use crate::theme::CellarPalette;
use crate::widgets;
use connection::connection_editor;
use palette::{command_palette, settings};
use review::{
    commit_review, connection_import, csv_import, save_template, schema_compare_dialog,
    schema_visibility, setup_transfer,
};

/// Appends every open overlay to `layer`, lowest priority first.
pub fn render_overlays(app: &CellarApp, _cx: &mut Cx<CellarApp>, layer: &mut Vec<El>) {
    let p = &app.theme.palette;
    for dialog in app.modals.open_dialogs().into_iter().rev() {
        match dialog {
            Dialog::CommitReview => push(layer, commit_review(app, p)),
            Dialog::CsvImport => push(layer, csv_import(app, p)),
            Dialog::ConnectionImport => push(layer, connection_import(app, p)),
            Dialog::ConnectionEditor => push(layer, connection_editor(app, p)),
            Dialog::CommandPalette => push(layer, command_palette(app, p)),
            Dialog::Settings => push(layer, settings(app, p)),
            Dialog::Confirm => push(layer, confirm(app, p)),
            Dialog::SetupTransfer => push(layer, setup_transfer(app, p)),
            Dialog::SchemaCompareDialog => push(layer, schema_compare_dialog(app, p)),
            Dialog::SchemaVisibility => push(layer, schema_visibility(app, p)),
            Dialog::ContextMenu => {}
            Dialog::SaveTemplate => push(layer, save_template(app, p)),
            Dialog::FolderRename => {}
            Dialog::PresetDraft => {}
        }
    }
    // Pointer-anchored menus and the toast sit above dialogs a user has already
    // dismissed; they are cheap and never block input.
    if let Some(menu) = app.modals.menus.connection.as_ref() {
        push(
            layer,
            connection_menu(app, menu.connection_id.clone(), menu.x, menu.y, p),
        );
    }
    if app.modals.updater.visible() {
        push(layer, updater_toast(app, p));
    }
    if app.ai.show_context_popover {
        push(layer, ai_context_popover(app, p));
    }
    if let Some(prompt) = app.modals.ssh_trust.front() {
        push(
            layer,
            ssh_prompt(prompt.message(), prompt.confirm_label(), p),
        );
    }
}

fn push(layer: &mut Vec<El>, element: El) {
    layer.push(element);
}

/// A scrim plus a centred panel.
fn dialog(
    key: &'static str,
    title: &str,
    p: &CellarPalette,
    width: f32,
    body: El,
    footer: El,
) -> El {
    col()
        .key(format!("overlay-{key}"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .fill(p.overlay)
        .child(
            col()
                .key(format!("dialog-{key}"))
                .w(p.px(width))
                .radius(p.px(10.))
                .border(1.0, p.border_strong)
                .fill(p.panel_raised)
                .shadow(p.px(12.), p.px(32.), p.overlay)
                .child(
                    row()
                        .w_full()
                        .h(p.px(34.))
                        .px(p.px(12.))
                        .items_center()
                        .gap(p.px(6.))
                        .child(
                            text(title.to_owned())
                                .font(TextStyle::new(p.px(13.), 600.))
                                .color(p.fg),
                        )
                        .child(el().grow(1.0)),
                )
                .child(widgets::divider(p))
                .child(col().w_full().padding(p.px(12.)).gap(p.px(8.)).child(body))
                .child(widgets::divider(p))
                .child(
                    row()
                        .w_full()
                        .h(p.px(38.))
                        .px(p.px(12.))
                        .items_center()
                        .gap(p.px(8.))
                        .child(footer),
                ),
        )
}

fn close_button(key: &'static str, p: &CellarPalette) -> El {
    row()
        .key(key)
        .h(p.px(22.))
        .px(p.px(10.))
        .center()
        .radius(p.px(4.))
        .border(1.0, p.border)
        .hover_fill(p.menu_hover)
        .on_press(|app: &mut CellarApp| {
            app.dismiss_top_dialog();
        })
        .child(
            text("Close")
                .font(TextStyle::new(p.px(11.5), 400.))
                .color(p.fg_secondary),
        )
}

fn label(text_value: impl Into<String>, p: &CellarPalette) -> El {
    text(text_value.into())
        .font(TextStyle::new(p.px(11.5), 400.))
        .color(p.fg_secondary)
        .wrap()
}

// ---------------------------------------------------------------------------------------------
// Connection editor
// ---------------------------------------------------------------------------------------------

fn confirm(app: &CellarApp, p: &CellarPalette) -> El {
    let Some(dialog_state) = app.modals.confirm.as_ref() else {
        return el();
    };
    let action = dialog_state.action.clone();
    let danger = dialog_state.danger || matches!(action, ConfirmAction::RemoveConnection(_));
    dialog(
        "confirm",
        &dialog_state.title,
        p,
        520.0,
        col()
            .gap(p.px(8.))
            .children(danger.then(|| {
                row()
                    .gap(p.px(6.))
                    .items_center()
                    .child(icon(&TRIANGLE_ALERT, p.px(14.)).color(p.prod).a11y_hidden())
                    .child(
                        text("This action can destroy data")
                            .font(TextStyle::new(p.px(11.5), 500.))
                            .color(p.prod),
                    )
            }))
            .child(label(dialog_state.message.clone(), p)),
        row()
            .gap(p.px(8.))
            .child(el().grow(1.0))
            .child(
                row()
                    .key("confirm-cancel")
                    .h(p.px(22.))
                    .px(p.px(10.))
                    .center()
                    .radius(p.px(4.))
                    .border(1.0, p.border)
                    .hover_fill(p.menu_hover)
                    .on_press(|app: &mut CellarApp| app.resolve_confirmation(false))
                    .child(
                        text(dialog_state.cancel_label.clone())
                            .font(TextStyle::new(p.px(11.5), 400.))
                            .color(p.fg_secondary),
                    ),
            )
            .child(
                row()
                    .key("confirm-accept")
                    .h(p.px(22.))
                    .px(p.px(12.))
                    .center()
                    .radius(p.px(4.))
                    .fill(if danger { p.prod } else { p.accent })
                    .on_press(|app: &mut CellarApp| app.resolve_confirmation(true))
                    .child(
                        text(dialog_state.confirm_label.clone())
                            .font(TextStyle::new(p.px(11.5), 500.))
                            .color(p.accent_fg),
                    ),
            ),
    )
}

fn ssh_prompt(message: String, confirm_label: &str, p: &CellarPalette) -> El {
    dialog(
        "ssh-trust",
        "Unknown SSH host key",
        p,
        560.0,
        col().gap(p.px(6.)).child(label(message, p)).child(label(
            format!("Choosing \"{confirm_label}\" saves the key to known_hosts."),
            p,
        )),
        row()
            .gap(p.px(8.))
            .child(label("Verify the fingerprint out of band first.", p))
            .child(el().grow(1.0)),
    )
}

// ---------------------------------------------------------------------------------------------
// Commit review, CSV import, connection import, setup transfer
// ---------------------------------------------------------------------------------------------

fn connection_menu(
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
    for (label_text, action) in entries {
        let connection_id = connection_id.clone();
        menu = menu.child(
            row()
                .key(format!("connection-menu-{label_text}"))
                .h(p.px(24.))
                .px(p.px(8.))
                .items_center()
                .hover_fill(p.menu_hover)
                .on_press_tx(
                    move |app: &mut CellarApp, tx: &mut rune::Tx| match &action {
                        PaletteAction::NewConnection => app.edit_connection(&connection_id),
                        other => app.run_palette_action(other.clone(), tx),
                    },
                )
                .child(text(label_text).font(k.ty.small).color(p.fg)),
        );
    }
    menu
}

fn updater_toast(app: &CellarApp, p: &CellarPalette) -> El {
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

fn ai_context_popover(app: &CellarApp, p: &CellarPalette) -> El {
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

/// The tab keys that currently have an editor, for the modals that act on one.
pub fn editor_tab_keys(app: &CellarApp) -> Vec<String> {
    app.model.tabs().iter().map(|tab| tab_key(tab.id)).collect()
}

/// Retry hint for an SSH prompt the user has not answered yet.
pub fn ssh_retry_label(retry: &SshRetry) -> &'static str {
    match retry {
        SshRetry::Saved { .. } => "Saved connection",
        SshRetry::Test { .. } => "Editor test",
    }
}
