//! Export and import of a `.cellar.setup` bundle.
//!
//! The bundle carries connection metadata, preferences, and saved table
//! layouts. Passwords and keys never leave the OS keychain, so an imported
//! connection connects only after its secret is entered once.

use super::*;
use crate::state::modals::{SetupTransferMode, SetupTransferState};
use crate::theme::CellarPalette;
use cellar_app_core::domain::setup_transfer::{
    ImportDecision, ImportSummary, SetupSection, import_plan, parse_setup, prepared_connections,
    serialize_setup, setup_bundle, write_setup,
};
use rune_kit::Checkbox;

pub(super) fn setup_transfer(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let state = app.modals.setup_transfer.as_ref()?;
    let k = &app.theme.kit;
    let mode = state.mode;
    let busy = state.busy;
    let has_plan = state.plan.is_some();

    let mut body = col().w_full().gap(p.px(10.)).child(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::segments(
                "setup-mode",
                &[("export", "Export"), ("import", "Import")],
                match mode {
                    SetupTransferMode::Export => "export",
                    SetupTransferMode::Import => "import",
                },
                p,
                |app, value| {
                    if let Some(state) = app.modals.setup_transfer.as_mut() {
                        let next = if value == "export" {
                            SetupTransferMode::Export
                        } else {
                            SetupTransferMode::Import
                        };
                        if state.mode != next {
                            state.mode = next;
                            state.plan = None;
                            state.message = None;
                        }
                    }
                },
            ))
            .child(el().grow(1.0))
            .child(ui::pill(
                format!(
                    "v{}",
                    cellar_app_core::domain::setup_transfer::SETUP_VERSION
                ),
                p.accent,
                p.accent_soft,
                p,
            )),
    );
    body = body.child(ui::hint(
        "Connection metadata only: passwords and keys never leave the OS keychain.",
        p,
    ));
    body = match mode {
        SetupTransferMode::Export => body.child(export_sections(state, app, p, k)),
        SetupTransferMode::Import => body.child(import_sections(state, p, k)),
    };
    body = body.children(state.message.as_ref().map(|message| match message {
        Ok(text) => ui::label(text.clone(), p),
        Err(error) => ui::status_line(error.clone(), p.prod, p),
    }));

    let mut actions = row()
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .child(ui::hint(
            match mode {
                SetupTransferMode::Export => {
                    "Writes one JSON bundle you can move between machines."
                }
                SetupTransferMode::Import => {
                    "Reads a bundle, then lets you review every duplicate."
                }
            },
            p,
        ))
        .child(el().grow(1.0))
        .child(
            ui::button("setup-cancel", "Cancel", ButtonKind::Secondary, !busy, p)
                .on_press(|app: &mut CellarApp| dismiss(app, Dialog::SetupTransfer)),
        );
    match mode {
        SetupTransferMode::Export => {
            actions = actions.child(ui::press_tx_if(
                !busy,
                ui::button("setup-write", "Export…", ButtonKind::Primary, !busy, p),
                export_bundle,
            ));
        }
        SetupTransferMode::Import => {
            actions = actions
                .child(ui::press_tx_if(
                    !busy,
                    ui::button(
                        "setup-open",
                        "Choose file…",
                        ButtonKind::Secondary,
                        !busy,
                        p,
                    ),
                    pick_import,
                ))
                .child(ui::press_if(
                    !busy && has_plan,
                    ui::button(
                        "setup-apply",
                        "Apply",
                        ButtonKind::Primary,
                        !busy && has_plan,
                        p,
                    ),
                    apply_plan,
                ));
        }
    }

    Some(ui::panel(
        "setup",
        p,
        vp,
        PanelSize::fixed(720.0, p.px(620.).min(vp.max_panel_height(p)) / p.ui_scale),
        ui::header(
            "setup",
            match mode {
                SetupTransferMode::Export => "Export setup",
                SetupTransferMode::Import => "Import setup",
            },
            Some(&crate::assets::CLOUD),
            None,
            p,
            |app: &mut CellarApp| dismiss(app, Dialog::SetupTransfer),
        ),
        col()
            .w_full()
            .min_h(0.0)
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .padding(p.px(14.))
            .child(body),
        ui::footer(actions, p),
    ))
}

fn export_sections(
    state: &SetupTransferState,
    app: &CellarApp,
    p: &CellarPalette,
    k: &rune_kit::Kit,
) -> El {
    let export = &state.export;
    let mut sections = col().w_full().gap(p.px(6.)).key("setup-sections");
    for (section, label, hint) in [
        (
            SetupSection::Settings,
            "Preferences",
            "theme, fonts, editor and grid defaults",
        ),
        (
            SetupSection::Connections,
            "Connections",
            "names, engines, hosts, and tags — no secrets",
        ),
        (
            SetupSection::TableLayouts,
            "Table layouts",
            "column widths, order, and frozen columns",
        ),
    ] {
        let checked = export.selected.contains(&section);
        sections = sections.child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(6.))
                .py(p.px(3.))
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .child(
                    Checkbox::new(checked)
                        .label(label)
                        .on_toggle(move |app: &mut CellarApp| {
                            if let Some(state) = app.modals.setup_transfer.as_mut()
                                && !state.export.selected.remove(&section)
                            {
                                state.export.selected.insert(section);
                            }
                        })
                        .build(k)
                        .key(format!("setup-section-{label}")),
                )
                .child(el().grow(1.0))
                .child(ui::hint(hint, p)),
        );
    }

    let include = export.selected.contains(&SetupSection::Connections);
    let mut connections = col().w_full().gap(p.px(2.)).key("setup-connections");
    for config in app.model.connections() {
        let id = config.id.clone();
        let key_id = id.clone();
        let checked = export.connection_ids.contains(&id);
        connections = connections.child(
            row()
                .key(format!("setup-connection-{id}"))
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(6.))
                .py(p.px(2.))
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .opacity(if include { 1.0 } else { 0.5 })
                .child(
                    Checkbox::new(checked)
                        .label(config.name.clone())
                        .on_toggle(move |app: &mut CellarApp| {
                            if let Some(state) = app.modals.setup_transfer.as_mut()
                                && !state.export.connection_ids.remove(&id)
                            {
                                state.export.connection_ids.insert(id.clone());
                            }
                        })
                        .build(k)
                        .key(format!("setup-toggle-{key_id}")),
                )
                .child(el().grow(1.0))
                .child(
                    text(format!("{} · {}", config.engine.as_str(), config.host))
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(p.fg_muted),
                ),
        );
    }
    if app.model.connections().is_empty() {
        connections = connections.child(ui::empty_state("No saved connections to export.", p));
    }

    col()
        .w_full()
        .gap(p.px(8.))
        .child(sections)
        .child(ui::divider(p))
        .child(ui::section_label("Connection list", p))
        .child(ui::list(220.0, p, connections))
}

fn import_sections(state: &SetupTransferState, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    let Some(plan) = state.plan.as_ref() else {
        return col().w_full().gap(p.px(8.)).child(ui::empty_state(
            "Choose a .cellar.setup file to review what it contains.",
            p,
        ));
    };
    let mut list = col().w_full().gap(p.px(2.)).key("setup-import-list");
    for item in &plan.connections {
        let id = item.incoming.id.clone();
        let key_id = id.clone();
        let labels: Vec<&'static str> = if item.duplicate_id.is_some() {
            vec!["Skip", "Overwrite", "Rename"]
        } else {
            vec!["Add", "Rename"]
        };
        let current = if item.duplicate_id.is_some() {
            match item.decision {
                ImportDecision::Skip => 0,
                ImportDecision::Add | ImportDecision::Replace => 1,
                ImportDecision::Copy => 2,
            }
        } else {
            match item.decision {
                ImportDecision::Copy => 1,
                _ => 0,
            }
        };
        let duplicate = item.duplicate_id.is_some();
        let name = item.incoming.name.clone();
        list = list.child(
            row()
                .key(format!("setup-import-{key_id}"))
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(6.))
                .py(p.px(3.))
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .child(
                    text(name)
                        .font(TextStyle::new(p.px(12.), 400.))
                        .color(p.fg)
                        .grow(1.0),
                )
                .children(duplicate.then(|| ui::pill("exists", p.warn, p.warn_soft, p)))
                .child(decision_track(&id, current, &labels, duplicate, p)),
        );
    }
    if plan.connections.is_empty() {
        list = list.child(ui::hint("This bundle has no connections.", p));
    }

    let mut layouts = col().w_full().gap(p.px(2.)).key("setup-import-layouts");
    for item in &plan.layouts {
        let key = item.key.clone();
        let row_key = key.clone();
        let toggle_key = key.clone();
        let apply = item.apply;
        layouts = layouts.child(
            row()
                .key(format!("setup-layout-{row_key}"))
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(6.))
                .py(p.px(2.))
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .child(
                    Checkbox::new(apply)
                        .label(key.clone())
                        .on_toggle(move |app: &mut CellarApp| {
                            if let Some(state) = app.modals.setup_transfer.as_mut()
                                && let Some(plan) = state.plan.as_mut()
                                && let Some(item) =
                                    plan.layouts.iter_mut().find(|item| item.key == key)
                            {
                                item.apply = !item.apply;
                            }
                        })
                        .build(k)
                        .key(format!("setup-layout-toggle-{toggle_key}")),
                )
                .child(el().grow(1.0))
                .children(
                    item.exists
                        .then(|| ui::pill("overwrite", p.warn, p.warn_soft, p)),
                ),
        );
    }

    let mut sections = col().w_full().gap(p.px(8.));
    if let Some((preferences, apply)) = plan.settings.as_ref() {
        let apply = *apply;
        sections = sections.child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(6.))
                .py(p.px(3.))
                .child(
                    Checkbox::new(apply)
                        .label("Apply preferences")
                        .on_toggle(|app: &mut CellarApp| {
                            if let Some(state) = app.modals.setup_transfer.as_mut()
                                && let Some(plan) = state.plan.as_mut()
                                && let Some((_, apply)) = plan.settings.as_mut()
                            {
                                *apply = !*apply;
                            }
                        })
                        .build(k)
                        .key("setup-apply-preferences"),
                )
                .child(el().grow(1.0))
                .child(ui::hint(
                    format!("{} · {} px", preferences.accent, preferences.font_size_px),
                    p,
                )),
        );
    }
    sections
        .child(ui::section_label("Connections", p))
        .child(ui::list(200.0, p, list))
        .child(ui::section_label("Table layouts", p))
        .child(ui::list(140.0, p, layouts))
}

fn decision_track(
    id: &str,
    current: usize,
    labels: &[&'static str],
    duplicate: bool,
    p: &CellarPalette,
) -> El {
    let mut track = ui::segment_track(p);
    for (index, label) in labels.iter().enumerate() {
        let id = id.to_owned();
        let decision = match (duplicate, index) {
            (true, 0) => ImportDecision::Skip,
            (true, 1) => ImportDecision::Replace,
            (true, 2) => ImportDecision::Copy,
            (false, 0) => ImportDecision::Add,
            _ => ImportDecision::Copy,
        };
        track = track.child(
            ui::segment(
                format!("setup-decision-{id}-{index}"),
                *label,
                current == index,
                p,
            )
            .on_press(move |app: &mut CellarApp| {
                if let Some(state) = app.modals.setup_transfer.as_mut()
                    && let Some(plan) = state.plan.as_mut()
                    && let Some(item) = plan
                        .connections
                        .iter_mut()
                        .find(|item| item.incoming.id == id)
                {
                    item.decision = decision;
                }
            }),
        );
    }
    track
}

/// Write the bundle through the native save dialog.
fn export_bundle(app: &mut CellarApp, tx: &mut rune::Tx) {
    let Some(state) = app.modals.setup_transfer.as_ref() else {
        return;
    };
    let bundle = setup_bundle(
        &state.export,
        &app.preferences,
        app.model.connections(),
        &app.table_layouts,
    );
    if let Some(state) = app.modals.setup_transfer.as_mut() {
        state.busy = true;
        state.message = None;
    }
    let mut options =
        rune::FileDialogOptions::new().filter("Cellar setup", &["cellar.setup", "json"]);
    options.title = "Export Cellar setup".to_owned();
    options.file_name = Some("cellar.setup".to_owned());
    tx.save_file(options, move |app: &mut CellarApp, result, _| {
        let outcome = match result {
            Ok(Some(path)) => serialize_setup(&bundle)
                .and_then(|bytes| write_setup(&path, &bytes))
                .map(|()| format!("Wrote {}", path.display())),
            Ok(None) => Ok("Export cancelled".to_owned()),
            Err(error) => Err(error.to_string()),
        };
        if let Some(state) = app.modals.setup_transfer.as_mut() {
            state.busy = false;
            state.message = Some(outcome);
        }
    });
}

/// Read a bundle through the native open dialog, then plan the import.
fn pick_import(app: &mut CellarApp, tx: &mut rune::Tx) {
    if let Some(state) = app.modals.setup_transfer.as_mut() {
        state.message = None;
    }
    let mut options =
        rune::FileDialogOptions::new().filter("Cellar setup", &["cellar.setup", "json"]);
    options.title = "Import Cellar setup".to_owned();
    tx.open_file(options, |app: &mut CellarApp, result, _| match result {
        Ok(Some(path)) => load_bundle(app, &path),
        Ok(None) => {}
        Err(error) => {
            if let Some(state) = app.modals.setup_transfer.as_mut() {
                state.message = Some(Err(error.to_string()));
            }
        }
    });
}

fn apply_plan(app: &mut CellarApp) {
    let Some(state) = app.modals.setup_transfer.as_ref() else {
        return;
    };
    let Some(plan) = state.plan.clone() else {
        return;
    };
    let connections = prepared_connections(
        &plan,
        app.model
            .connections()
            .iter()
            .map(|config| config.id.clone()),
    );
    let imported = connections.len();
    for config in connections {
        app.spawn_save_connection(config, Default::default(), false);
    }
    for item in plan.layouts.iter().filter(|item| item.apply) {
        app.table_layouts
            .insert(item.key.clone(), item.layout.clone());
    }
    let settings_applied = matches!(plan.settings.as_ref(), Some((_, true)));
    if let Some((preferences, true)) = plan.settings.as_ref() {
        app.preferences = preferences.clone().sanitized();
        app.refresh_theme();
    }
    let summary = ImportSummary::from_plan(&plan);
    if let Some(state) = app.modals.setup_transfer.as_mut() {
        state.busy = false;
        state.plan = None;
        state.message = Some(Ok(format!(
            "Applied {imported} connection(s) · {} skipped · {} layout(s) · preferences {}",
            summary.connections_skipped,
            summary.layouts_added + summary.layouts_replaced,
            if settings_applied { "applied" } else { "kept" }
        )));
    }
    app.save_session();
}

/// Parse bytes chosen by the caller; shared with tests.
pub(super) fn load_bundle(app: &mut CellarApp, path: &std::path::Path) {
    let parsed = std::fs::read(path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| parse_setup(&bytes));
    match parsed {
        Ok(bundle) => {
            let plan = import_plan(&bundle, app.model.connections(), &app.table_layouts);
            let incoming = plan.connections.len();
            if let Some(state) = app.modals.setup_transfer.as_mut() {
                state.plan = Some(plan);
                state.message = Some(Ok(format!(
                    "Read {} · {incoming} connection(s)",
                    path.display()
                )));
            }
        }
        Err(error) => {
            if let Some(state) = app.modals.setup_transfer.as_mut() {
                state.message = Some(Err(error));
            }
        }
    }
}
