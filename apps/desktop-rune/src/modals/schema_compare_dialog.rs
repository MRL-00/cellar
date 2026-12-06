//! The schema comparison dialog: choose a live schema or a saved snapshot for
//! each side, manage the snapshot folder, and start the comparison.

use std::cell::RefCell;

use super::*;
use crate::runtime_bridge::{snapshot_directory, valid_snapshot_id};
use crate::state::modals::{CompareSide, CompareSourceDraft, CompareSourceKind};
use crate::theme::CellarPalette;
use cellar_app_core::model::{SchemaCompareConfig, SchemaCompareSource};
use cellar_schema_diff::{SchemaSnapshot, SchemaSnapshotMeta};

thread_local! {
    /// Snapshots are read once per dialog session; save and delete refresh it.
    static SNAPSHOT_CACHE: RefCell<Option<Vec<SchemaSnapshotMeta>>> = const { RefCell::new(None) };
}

/// The saved snapshots, newest first.
pub(super) fn snapshots() -> Vec<SchemaSnapshotMeta> {
    SNAPSHOT_CACHE.with(|cache| {
        if let Some(cached) = cache.borrow().as_ref() {
            return cached.clone();
        }
        let loaded = load_snapshots();
        *cache.borrow_mut() = Some(loaded.clone());
        loaded
    })
}

fn load_snapshots() -> Vec<SchemaSnapshotMeta> {
    let Some(directory) = snapshot_directory() else {
        return Vec::new();
    };
    let mut snapshots = std::fs::read_dir(directory)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| std::fs::read(entry.path()).ok())
        .filter_map(|raw| serde_json::from_slice::<SchemaSnapshot>(&raw).ok())
        .map(|snapshot| snapshot.meta)
        .collect::<Vec<_>>();
    snapshots.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.created_at_ms));
    snapshots
}

/// Drop the cached list, so an async save or a delete is visible next frame.
pub(crate) fn invalidate_snapshots() {
    invalidate();
}

fn invalidate() {
    SNAPSHOT_CACHE.with(|cache| *cache.borrow_mut() = None);
}

pub(super) fn schema_compare_dialog(
    app: &CellarApp,
    p: &CellarPalette,
    vp: Viewport,
) -> Option<El> {
    let state = app.modals.schema_compare.as_ref()?;
    let k = &app.theme.kit;
    let side = state.side;
    let draft = match side {
        CompareSide::Source => &state.source,
        CompareSide::Target => &state.target,
    };
    let snapshots = snapshots();

    let mut body = col().w_full().gap(p.px(10.)).child(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::segments(
                "compare-side",
                &[("source", "Source"), ("target", "Target")],
                match side {
                    CompareSide::Source => "source",
                    CompareSide::Target => "target",
                },
                p,
                |app, value| {
                    if let Some(state) = app.modals.schema_compare.as_mut() {
                        state.side = if value == "source" {
                            CompareSide::Source
                        } else {
                            CompareSide::Target
                        };
                    }
                },
            ))
            .child(el().grow(1.0))
            .child(ui::pill(
                match draft.kind {
                    CompareSourceKind::Live => "LIVE",
                    CompareSourceKind::Snapshot => "SNAP",
                },
                if draft.kind == CompareSourceKind::Live {
                    p.insert
                } else {
                    p.warn
                },
                if draft.kind == CompareSourceKind::Live {
                    p.insert_soft
                } else {
                    p.warn_soft
                },
                p,
            )),
    );

    body = body.child(ui::form_row(
        "Kind",
        None,
        p,
        ui::segments(
            "compare-kind",
            &[("live", "Live connection"), ("snapshot", "Saved snapshot")],
            match draft.kind {
                CompareSourceKind::Live => "live",
                CompareSourceKind::Snapshot => "snapshot",
            },
            p,
            move |app, value| {
                if let Some(state) = app.modals.schema_compare.as_mut() {
                    let draft = state.draft_mut(side);
                    draft.kind = if value == "live" {
                        CompareSourceKind::Live
                    } else {
                        CompareSourceKind::Snapshot
                    };
                }
            },
        ),
    ));

    body = match draft.kind {
        CompareSourceKind::Live => body.child(live_fields(app, side, draft, p)),
        CompareSourceKind::Snapshot => body.child(snapshot_fields(side, draft, &snapshots, p, k)),
    };

    // The snapshot folder, with a delete per entry.
    let mut manager = col().w_full().gap(p.px(2.)).key("compare-snapshots");
    manager = manager.child(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::section_label("Saved snapshots", p))
            .child(el().grow(1.0))
            .child(ui::hint(
                snapshot_directory()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "no data directory".to_owned()),
                p,
            )),
    );
    if snapshots.is_empty() {
        manager = manager.child(ui::empty_state(
            "No snapshots yet. Save one to compare a schema offline later.",
            p,
        ));
    }
    for snapshot in &snapshots {
        let id = snapshot.id.clone();
        manager = manager.child(
            row()
                .key(format!("compare-snapshot-{}", snapshot.id))
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(6.))
                .py(p.px(3.))
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .child(
                    text(snapshot.label.clone())
                        .font(TextStyle::new(p.px(12.), 400.))
                        .color(p.fg)
                        .grow(1.0),
                )
                .child(ui::hint(format!("{} tables", snapshot.table_count), p))
                .child(ui::hint(snapshot.database.clone(), p))
                .child(
                    ui::button(
                        format!("compare-snapshot-delete-{}", snapshot.id),
                        "Delete",
                        ButtonKind::Ghost,
                        true,
                        p,
                    )
                    .on_press(move |app: &mut CellarApp| {
                        delete_snapshot(&id);
                        if let Some(state) = app.modals.schema_compare.as_mut() {
                            state.error = None;
                        }
                    }),
                ),
        );
    }
    body = body.child(manager);

    let live_capture = draft.kind == CompareSourceKind::Live
        && draft.connection_id.is_some()
        && !draft.database.trim().is_empty()
        && !state.busy;
    let save_label = if state.busy {
        "Capturing…"
    } else {
        "Save snapshot"
    };
    let save = ui::button(
        "compare-save-snapshot",
        save_label,
        ButtonKind::Secondary,
        live_capture,
        p,
    );
    let save = if live_capture {
        save.on_press(|app: &mut CellarApp| app.spawn_save_schema_snapshot())
    } else {
        save
    };
    body = body.child(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(save)
            .child(ui::hint(
                "Captures the selected live database into the snapshot folder above.",
                p,
            )),
    );
    body = body.children(
        state
            .message
            .as_ref()
            .map(|message| ui::status_line(message.clone(), p.insert, p)),
    );
    body = body.children(
        state
            .error
            .as_ref()
            .map(|error| ui::status_line(error.clone(), p.prod, p)),
    );

    let ready = resolves(app, &state.source) && resolves(app, &state.target);
    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::hint(
                "The migration transforms the source into the target. Generated SQL is reviewed \
                 before it runs.",
                p,
            ))
            .child(el().grow(1.0))
            .child(
                ui::button("compare-cancel", "Cancel", ButtonKind::Secondary, true, p)
                    .on_press(|app: &mut CellarApp| dismiss(app, Dialog::SchemaCompareDialog)),
            )
            .child(ui::press_if(
                ready,
                ui::button_icon(
                    "compare-run",
                    &crate::assets::DIFF,
                    "Compare",
                    ButtonKind::Primary,
                    ready,
                    p,
                ),
                run_compare,
            )),
        p,
    );

    Some(ui::panel(
        "schema-compare",
        p,
        vp,
        PanelSize::fixed(760.0, p.px(600.).min(vp.max_panel_height(p)) / p.ui_scale),
        ui::header(
            "schema-compare",
            "Compare schemas",
            Some(&crate::assets::DIFF),
            None,
            p,
            |app: &mut CellarApp| dismiss(app, Dialog::SchemaCompareDialog),
        ),
        col()
            .w_full()
            .min_h(0.0)
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .padding(p.px(14.))
            .child(body),
        footer,
    ))
}

fn live_fields(
    app: &CellarApp,
    side: CompareSide,
    draft: &CompareSourceDraft,
    p: &CellarPalette,
) -> El {
    let connections: Vec<(String, String)> = app
        .model
        .connections()
        .iter()
        .map(|config| (config.id.clone(), config.name.clone()))
        .collect();
    let selected_id = draft.connection_id.clone();
    let names: Vec<&str> = connections.iter().map(|(_, name)| name.as_str()).collect();
    let ids: Vec<String> = connections.iter().map(|(id, _)| id.clone()).collect();
    let index = selected_id
        .as_ref()
        .and_then(|id| ids.iter().position(|candidate| candidate == id))
        .unwrap_or(0);

    let database = draft.database.clone();
    let schemas: Vec<String> = app
        .model
        .databases(selected_id.as_deref().unwrap_or(""))
        .iter()
        .find(|candidate| candidate.name == database)
        .map(|candidate| candidate.schemas.iter().map(|s| s.name.clone()).collect())
        .unwrap_or_default();
    let schema_index = schemas
        .iter()
        .position(|name| *name == draft.schema)
        .unwrap_or(0);
    let schema_refs: Vec<&str> = schemas.iter().map(String::as_str).collect();
    let schema_list = schemas.clone();

    col()
        .w_full()
        .gap(p.px(8.))
        .child(ui::form_row(
            "Connection",
            None,
            p,
            if connections.is_empty() {
                ui::hint("Connect a database first.", p)
            } else {
                cycler("compare-connection", index, &names, p, move |app, index| {
                    let Some(id) = ids.get(index).cloned() else {
                        return;
                    };
                    let database = app
                        .connection(&id)
                        .map(|config| config.database.clone())
                        .unwrap_or_default();
                    if let Some(state) = app.modals.schema_compare.as_mut() {
                        let draft = state.draft_mut(side);
                        draft.connection_id = Some(id);
                        draft.database = database;
                        draft.schema.clear();
                    }
                })
            },
        ))
        .child(ui::form_row(
            "Database",
            None,
            p,
            ui::value_box(database.clone(), p),
        ))
        .child(ui::form_row(
            "Schema",
            None,
            p,
            if schemas.is_empty() {
                ui::hint("No schemas loaded for this connection.", p)
            } else {
                cycler(
                    "compare-schema",
                    schema_index,
                    &schema_refs,
                    p,
                    move |app, index| {
                        let Some(name) = schema_list.get(index).cloned() else {
                            return;
                        };
                        if let Some(state) = app.modals.schema_compare.as_mut() {
                            state.draft_mut(side).schema = name;
                        }
                    },
                )
            },
        ))
}

fn snapshot_fields(
    side: CompareSide,
    draft: &CompareSourceDraft,
    snapshots: &[SchemaSnapshotMeta],
    p: &CellarPalette,
    k: &rune_kit::Kit,
) -> El {
    let current = draft.snapshot_id.text.trim().to_owned();
    let mut column = col().w_full().gap(p.px(8.));
    if snapshots.is_empty() {
        column = column.child(ui::hint(
            "No snapshots are saved yet, so a snapshot side cannot resolve.",
            p,
        ));
    } else {
        let index = snapshots
            .iter()
            .position(|snapshot| snapshot.id == current)
            .unwrap_or(0);
        let labels: Vec<&str> = snapshots
            .iter()
            .map(|snapshot| snapshot.label.as_str())
            .collect::<Vec<_>>();
        let ids: Vec<String> = snapshots
            .iter()
            .map(|snapshot| snapshot.id.clone())
            .collect();
        column = column.child(ui::form_row(
            "Snapshot",
            None,
            p,
            cycler(
                "compare-snapshot-pick",
                index,
                &labels,
                p,
                move |app, index| {
                    let Some(id) = ids.get(index).cloned() else {
                        return;
                    };
                    if let Some(state) = app.modals.schema_compare.as_mut() {
                        state.draft_mut(side).snapshot_id.replace_text(id);
                    }
                },
            ),
        ));
    }
    column.child(ui::form_row(
        "Snapshot ID",
        Some("Loaded from ~/.cellar/snapshots"),
        p,
        ui::field_box(
            ui::input(&draft.snapshot_id, "snapshot-id", true, p)
                .on_edit(move |app: &mut CellarApp| {
                    &mut app
                        .modals
                        .schema_compare
                        .as_mut()
                        .expect("compare dialog open")
                        .draft_mut(side)
                        .snapshot_id
                })
                .build(k)
                .key("compare-snapshot-id")
                .grow(1.0),
            p,
        ),
    ))
}

fn resolves(_app: &CellarApp, draft: &CompareSourceDraft) -> bool {
    match draft.kind {
        CompareSourceKind::Live => {
            draft.connection_id.is_some() && !draft.database.is_empty() && !draft.schema.is_empty()
        }
        CompareSourceKind::Snapshot => {
            let id = draft.snapshot_id.text.trim();
            valid_snapshot_id(id)
                && snapshots().iter().any(|snapshot| snapshot.id == id)
                && !draft.schema.is_empty()
        }
    }
}

fn delete_snapshot(id: &str) {
    if !valid_snapshot_id(id) {
        return;
    }
    let Some(directory) = snapshot_directory() else {
        return;
    };
    let path = directory.join(format!("{id}.json"));
    let _ = std::fs::remove_file(path);
    invalidate();
}

fn run_compare(app: &mut CellarApp) {
    let Some(state) = app.modals.schema_compare.as_ref() else {
        return;
    };
    let Some(source) = to_source(&state.source) else {
        return;
    };
    let Some(target) = to_source(&state.target) else {
        return;
    };
    let config = SchemaCompareConfig { source, target };
    let (tab_id, _) = app.model.open_schema_compare(config.clone());
    app.spawn_schema_compare(tab_id, config);
    app.modals.schema_compare = None;
}

fn to_source(draft: &CompareSourceDraft) -> Option<SchemaCompareSource> {
    match draft.kind {
        CompareSourceKind::Live => Some(SchemaCompareSource::Live {
            connection_id: draft.connection_id.clone()?,
            database: draft.database.clone(),
            schema: draft.schema.clone(),
            label: None,
        }),
        CompareSourceKind::Snapshot => Some(SchemaCompareSource::Snapshot {
            id: draft.snapshot_id.text.trim().to_owned(),
            schema: draft.schema.clone(),
            label: None,
        }),
    }
}
