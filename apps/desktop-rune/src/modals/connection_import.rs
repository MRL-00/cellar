//! Import saved connections from DataGrip or TablePlus.
//!
//! Passwords never travel in those tools' files, so each candidate gets its own
//! editable password field. Importing goes through the same save command the
//! connection editor uses, so the keychain path is identical.

use super::*;
use crate::state::modals::ImportSource;
use cellar_core::driver::{ConnectionConfig, ConnectionSecrets};
use rune_kit::Checkbox;

pub(super) fn connection_import(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let import = app.modals.connection_import.as_ref()?;
    let k = &app.theme.kit;
    let selected = import.candidates.iter().filter(|row| row.selected).count();
    let all_selected = !import.candidates.is_empty() && selected == import.candidates.len();
    let source = import.source;

    let mut body = col().w_full().gap(p.px(10.)).child(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::segments(
                "import-source",
                &[("DataGrip", "DataGrip"), ("TablePlus", "TablePlus")],
                match source {
                    ImportSource::DataGrip => "DataGrip",
                    ImportSource::TablePlus => "TablePlus",
                },
                p,
                |app, value| {
                    if let Some(state) = app.modals.connection_import.as_mut() {
                        state.source = if value == "DataGrip" {
                            ImportSource::DataGrip
                        } else {
                            ImportSource::TablePlus
                        };
                    }
                },
            ))
            .child(el().grow(1.0))
            .child(ui::hint(
                format!("{selected} of {} selected", import.candidates.len()),
                p,
            )),
    );

    body = body.child(ui::hint(source.hint(), p));

    if import.candidates.is_empty() {
        body = body.child(ui::empty_state(
            format!(
                "No {} connection files were found on this machine.",
                source.label()
            ),
            p,
        ));
    } else {
        body = body.child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .child(
                    Checkbox::new(all_selected)
                        .label("Select all")
                        .on_toggle(|app: &mut CellarApp| {
                            if let Some(state) = app.modals.connection_import.as_mut() {
                                let next = !state.candidates.iter().all(|row| row.selected);
                                for row in state.candidates.iter_mut() {
                                    row.selected = next;
                                }
                            }
                        })
                        .build(k)
                        .key("import-select-all"),
                )
                .child(el().grow(1.0))
                .child(ui::pill(
                    source.label().to_owned(),
                    p.accent,
                    p.accent_soft,
                    p,
                )),
        );
        let mut list = col().w_full().gap(p.px(2.)).key("import-candidates");
        for (index, candidate) in import.candidates.iter().enumerate() {
            let conflict = candidate.conflict;
            let folder = candidate.folder.clone();
            let entry = row()
                .key(format!("import-candidate-{index}"))
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(6.))
                .py(p.px(4.))
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .child(
                    Checkbox::new(candidate.selected)
                        .label(candidate.config.name.clone())
                        .on_toggle(move |app: &mut CellarApp| {
                            if let Some(state) = app.modals.connection_import.as_mut()
                                && let Some(row) = state.candidates.get_mut(index)
                            {
                                row.selected = !row.selected;
                            }
                        })
                        .build(k)
                        .key(format!("import-toggle-{index}")),
                )
                .child(
                    row()
                        .min_w(0.0)
                        .grow(1.0)
                        .items_center()
                        .gap(p.px(6.))
                        .child(
                            text(format!(
                                "{} · {}:{}",
                                candidate.config.engine.as_str(),
                                candidate.config.host,
                                candidate.config.port
                            ))
                            .font(TextStyle::new(p.px(11.), 400.).mono())
                            .color(p.fg_muted),
                        )
                        .children(folder.map(|folder| {
                            ui::pill(format!("in {folder}"), p.fg_secondary, p.panel_raised, p)
                        }))
                        .children(
                            conflict
                                .then(|| ui::pill("overwrites existing", p.warn, p.warn_soft, p)),
                        ),
                )
                // The imported file has no database/user password, so both are
                // editable here and written through the same save path.
                .child(
                    row().w(p.px(130.)).shrink_by(0.0).child(ui::field_box(
                        ui::input(&candidate.database, "database", true, p)
                            .on_edit(move |app: &mut CellarApp| {
                                &mut app
                                    .modals
                                    .connection_import
                                    .as_mut()
                                    .expect("import")
                                    .candidates[index]
                                    .database
                            })
                            .build(k)
                            .key(format!("import-database-{index}"))
                            .grow(1.0),
                        p,
                    )),
                )
                .child(
                    row().w(p.px(150.)).shrink_by(0.0).child(ui::field_box(
                        ui::input(&candidate.password, "password (optional)", true, p)
                            .secure()
                            .on_edit(move |app: &mut CellarApp| {
                                &mut app
                                    .modals
                                    .connection_import
                                    .as_mut()
                                    .expect("import")
                                    .candidates[index]
                                    .password
                            })
                            .build(k)
                            .key(format!("import-password-{index}"))
                            .grow(1.0),
                        p,
                    )),
                );
            list = list.child(entry);
        }
        body = body.child(ui::list(320.0, p, list));
    }

    body = body.children(
        import
            .skipped
            .first()
            .map(|skipped| ui::hint(format!("Skipped: {skipped}"), p)),
    );
    body = body.children(import.message.as_ref().map(|message| match message {
        Ok(text) => ui::label(text.clone(), p),
        Err(error) => ui::status_line(error.clone(), p.prod, p),
    }));

    let can_import = selected > 0 && !import.importing;
    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::hint(
                "Passwords are stored in the OS keychain, never in the file.",
                p,
            ))
            .child(el().grow(1.0))
            .child(
                ui::button("import-cancel", "Cancel", ButtonKind::Secondary, true, p)
                    .on_press(|app: &mut CellarApp| dismiss(app, Dialog::ConnectionImport)),
            )
            .child(ui::press_if(
                can_import,
                ui::button(
                    "import-selected",
                    if import.importing {
                        "Importing…"
                    } else {
                        "Import selected"
                    },
                    ButtonKind::Primary,
                    can_import,
                    p,
                ),
                import_selected,
            )),
        p,
    );

    Some(ui::panel(
        "connection-import",
        p,
        vp,
        PanelSize::auto(760.0),
        ui::header(
            "connection-import",
            &format!("Import from {}", source.label()),
            Some(&crate::assets::DOWNLOAD),
            None,
            p,
            |app: &mut CellarApp| dismiss(app, Dialog::ConnectionImport),
        ),
        col()
            .w_full()
            .min_h(0.0)
            .max_h(vp.body_height(p, 20.))
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .padding(p.px(14.))
            .child(body),
        footer,
    ))
}

/// Save every ticked candidate through the connection registry, carrying its
/// in-dialog password into the keychain write.
fn import_selected(app: &mut CellarApp) {
    let Some(state) = app.modals.connection_import.as_ref() else {
        return;
    };
    let mut pending: Vec<(ConnectionConfig, ConnectionSecrets)> = Vec::new();
    for row in state.candidates.iter().filter(|row| row.selected) {
        let password = row.password.text.trim();
        let database = row.database.text.trim();
        let mut config = row.config.clone();
        if !database.is_empty() {
            config.database = database.to_owned();
        }
        pending.push((
            config,
            ConnectionSecrets {
                password: (!password.is_empty()).then(|| password.to_owned()),
                ..ConnectionSecrets::default()
            },
        ));
    }
    if pending.is_empty() {
        return;
    }
    let count = pending.len();
    if let Some(state) = app.modals.connection_import.as_mut() {
        state.importing = true;
        state.message = Some(Ok(format!("Saving {count} connection(s)…")));
    }
    for (config, secrets) in pending {
        app.spawn_save_connection(config, secrets, false);
    }
}
