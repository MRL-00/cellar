//! Every overlay: dialogs, the SSH trust prompt, the updater toast, and the AI
//! context popover.
//!
//! Each dialog renders from its state in [`crate::state::modals`] and calls
//! back into [`CellarApp`] through the same commands the menu and palette use,
//! so a dialog can never reach a code path the keyboard cannot.
//!
//! - `ui.rs` — the shared frame and controls every overlay is built from.
//! - `connection.rs`, `connection_ssh.rs` — the connection editor.
//! - `ssh_trust.rs` — the FIFO host-key challenge queue.
//! - `connection_import.rs` — DataGrip / TablePlus import.
//! - `palette.rs` — the command palette.
//! - `settings.rs`, `settings_sections.rs` — Settings and its four sections.
//! - `review.rs` — the commit review.
//! - `csv_import.rs` — CSV import into a table.
//! - `schema_compare_dialog.rs`, `schema_visibility.rs` — schema dialogs.
//! - `setup_transfer.rs` — the `.cellar.setup` bundle.
//! - `confirm.rs`, `save_template.rs` — confirmation and template dialogs.
//! - `overlays.rs` — the context menu, updater toast, and AI context popover.

mod confirm;
mod connection;
mod connection_actions;
mod connection_import;
mod connection_labels;
mod connection_ssh;
mod csv_import;
mod overlays;
mod palette;
mod review;
mod save_template;
mod schema_compare_dialog;
mod schema_visibility;
mod settings;
mod settings_data;
mod settings_sections;
mod settings_system;
mod settings_workspace;
mod setup_transfer;
mod ssh_trust;
mod ui;

#[cfg(test)]
mod tests;

use rune::{Cx, El};

// The shared prelude every overlay submodule starts from. Re-exported rather
// than imported, so `use super::*` in a child brings the builders with it.
pub(crate) use crate::state::CellarApp;
pub(crate) use crate::state::modals::Dialog;
pub(crate) use crate::theme::CellarPalette;
pub(crate) use rune::{TextStyle, col, el, icon, row, text};
pub(crate) use ui::*;
pub(crate) use ui::{ButtonKind, FOOTER_HEIGHT, HEADER_HEIGHT, Viewport};

use confirm::confirm_dialog;
use connection::connection_editor;
use connection_import::connection_import;
use csv_import::csv_import;
use overlays::{ai_context_popover, connection_menu, updater_toast};
use palette::command_palette;
use review::commit_review;
use save_template::save_template;
use schema_compare_dialog::schema_compare_dialog;
use schema_visibility::schema_visibility;
use settings::settings;
use setup_transfer::setup_transfer;
use ssh_trust::ssh_trust_prompt;

/// Appends every open overlay to `layer`, lowest priority first.
///
/// The modal stack is drawn inside-out: the highest-priority dialog is the last
/// child of the window root, so it paints and hit-tests above the rest while
/// each one still traps focus for as long as it is mounted.
pub fn render_overlays(app: &CellarApp, cx: &mut Cx<CellarApp>, layer: &mut Vec<El>) {
    let p = &app.theme.palette;
    let vp = Viewport::new(cx.window_size().0, cx.window_size().1);
    for dialog in app.modals.open_dialogs().into_iter().rev() {
        let element = match dialog {
            Dialog::CommitReview => commit_review(app, p, vp),
            Dialog::CsvImport => csv_import(app, p, vp),
            Dialog::ConnectionImport => connection_import(app, p, vp),
            Dialog::ConnectionEditor => connection_editor(app, p, vp),
            Dialog::CommandPalette => command_palette(app, p, vp),
            Dialog::Settings => settings(app, p, vp),
            Dialog::Confirm => confirm_dialog(app, p, vp),
            Dialog::SetupTransfer => setup_transfer(app, p, vp),
            Dialog::SchemaCompareDialog => schema_compare_dialog(app, p, vp),
            Dialog::SchemaVisibility => schema_visibility(app, p, vp),
            Dialog::SaveTemplate => save_template(app, p, vp),
            // Context menus, the preset draft, and folder rename are owned by the
            // sidebar and grid, which paint them against their own pointer anchors.
            Dialog::ContextMenu | Dialog::PresetDraft | Dialog::FolderRename => None,
        };
        if let Some(element) = element {
            layer.push(element);
        }
    }
    // Pointer-anchored menus and the toast sit above dialogs a user has already
    // dismissed; they are cheap and never block input.
    if let Some(menu) = app.modals.menus.connection.as_ref() {
        layer.push(connection_menu(
            app,
            menu.connection_id.clone(),
            menu.x,
            menu.y,
            p,
        ));
    }
    if app.modals.updater.visible() {
        layer.push(updater_toast(app, p));
    }
    if app.ai.show_context_popover {
        layer.push(ai_context_popover(app, p));
    }
    // The trust prompt outranks every dialog: it is a security decision.
    if let Some(prompt) = app.modals.ssh_trust.front() {
        layer.push(ssh_trust_prompt(prompt, app.modals.ssh_trust.len(), p, vp));
    }
}

/// The tab keys that currently have an editor, for the modals that act on one.
pub fn editor_tab_keys(app: &CellarApp) -> Vec<String> {
    app.model
        .tabs()
        .iter()
        .map(|tab| crate::state::workspace_ui::tab_key(tab.id))
        .collect()
}

/// Retry hint for an SSH prompt the user has not answered yet.
pub fn ssh_retry_label(retry: &crate::state::modals::SshRetry) -> &'static str {
    match retry {
        crate::state::modals::SshRetry::Saved { .. } => "Saved connection",
        crate::state::modals::SshRetry::Test { .. } => "Editor test",
    }
}

/// Close the modal whose key the caller owns, without disturbing a dialog that
/// was stacked on top of it.
pub(super) fn dismiss(app: &mut CellarApp, dialog: Dialog) {
    match dialog {
        Dialog::SaveTemplate => app.modals.save_template = None,
        Dialog::SchemaVisibility => app.modals.schema_visibility = None,
        Dialog::SchemaCompareDialog => app.modals.schema_compare = None,
        Dialog::SetupTransfer => app.modals.setup_transfer = None,
        Dialog::Confirm => {
            app.modals.confirm = None;
        }
        Dialog::Settings => app.modals.settings = None,
        Dialog::CommandPalette => app.modals.command_palette = None,
        Dialog::ConnectionEditor => {
            app.modals.connection_editor = None;
            // A pending test challenge belongs to the editor that just closed.
            let stale = app.modals.ssh_trust.front().is_some_and(|prompt| {
                matches!(prompt.retry, crate::state::modals::SshRetry::Test { .. })
            });
            if stale {
                app.modals.ssh_trust.clear();
            }
            app.show_next_connection_error();
        }
        Dialog::ConnectionImport => app.modals.connection_import = None,
        Dialog::CsvImport => app.modals.csv_import = None,
        Dialog::CommitReview => app.modals.commit_review = None,
        Dialog::ContextMenu | Dialog::PresetDraft | Dialog::FolderRename => {}
    }
}
