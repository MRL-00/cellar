//! Which schemas the sidebar lists for one connection/database pair.
//!
//! Hiding a schema is a display choice: nothing is dropped, and the saved
//! preference is keyed the same way the sidebar reads it.

use super::*;
use crate::theme::CellarPalette;
use cellar_app_core::domain::schema_visibility::{
    SchemaPreset, SchemaVisibilityPrefs, filter_schemas, preset_names, schema_visibility_key,
    set_schema_selection,
};
use cellar_core::schema::Schema;
use rune_kit::Checkbox;

pub(super) fn schema_visibility(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let state = app.modals.schema_visibility.as_ref()?;
    let k = &app.theme.kit;
    let all: Vec<Schema> = app
        .model
        .databases(&state.connection_id)
        .iter()
        .find(|database| database.name == state.database)
        .map(|database| database.schemas.clone())
        .unwrap_or_default();
    let matching = filter_schemas(&all, &state.search.text);
    let visible = all.len() - state.hidden.len();

    let mut list = col().w_full().gap(p.px(2.)).key("visibility-list");
    if all.is_empty() {
        list = list.child(ui::empty_state(
            "This database has no schemas loaded yet.",
            p,
        ));
    } else if matching.is_empty() {
        list = list.child(ui::empty_state("No schema matches that filter.", p));
    }
    for schema in &matching {
        let name = schema.name.clone();
        let toggle_name = name.clone();
        let shown = !state.hidden.contains(&name);
        let objects = schema.tables.len() + schema.views.len();
        list = list.child(
            row()
                .key(format!("visibility-schema-{name}"))
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(6.))
                .py(p.px(3.))
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .child(
                    Checkbox::new(shown)
                        .label(name.clone())
                        .on_toggle(move |app: &mut CellarApp| {
                            if let Some(state) = app.modals.schema_visibility.as_mut() {
                                if !state.hidden.remove(&toggle_name) {
                                    state.hidden.insert(toggle_name.clone());
                                }
                                state.show_hidden = true;
                            }
                        })
                        .build(k)
                        .key(format!("visibility-toggle-{name}")),
                )
                .child(el().grow(1.0))
                .child(ui::hint(format!("{objects} object(s)"), p)),
        );
    }

    let body = col()
        .w_full()
        .min_h(0.0)
        .max_h(vp.body_height(p, 60.))
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .padding(p.px(14.))
        .gap(p.px(8.))
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .child(ui::hint(format!("{visible} of {} visible", all.len()), p))
                .child(el().grow(1.0))
                .child(ui::hint(
                    format!("{}/{}", state.connection_id, state.database),
                    p,
                )),
        )
        .child(
            row()
                .w_full()
                .h(p.px(28.))
                .px(p.px(6.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(4.))
                .border(1.0, p.border)
                .fill(p.inset)
                .child(
                    icon(&crate::assets::SEARCH, p.px(11.))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                )
                .child(
                    ui::input(&state.search, "Filter schemas", false, p)
                        .on_edit(|app: &mut CellarApp| {
                            &mut app
                                .modals
                                .schema_visibility
                                .as_mut()
                                .expect("visibility dialog")
                                .search
                        })
                        .build(k)
                        .key("visibility-filter")
                        .grow(1.0),
                ),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .child(
                    ui::button(
                        "visibility-all",
                        "Select all",
                        ButtonKind::Secondary,
                        true,
                        p,
                    )
                    .on_press(|app: &mut CellarApp| preset(app, SchemaPreset::All)),
                )
                .child(
                    ui::button("visibility-none", "Clear", ButtonKind::Secondary, true, p)
                        .on_press(|app: &mut CellarApp| preset(app, SchemaPreset::None)),
                )
                .child(el().grow(1.0))
                .child(ui::hint(
                    "Hidden schemas stay in the database; only the sidebar changes.",
                    p,
                )),
        )
        .child(ui::list(260.0, p, list));

    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(el().grow(1.0))
            .child(
                ui::button(
                    "visibility-cancel",
                    "Cancel",
                    ButtonKind::Secondary,
                    true,
                    p,
                )
                .on_press(|app: &mut CellarApp| dismiss(app, Dialog::SchemaVisibility)),
            )
            .child(
                ui::button(
                    "visibility-defaults",
                    "Reset defaults",
                    ButtonKind::Secondary,
                    true,
                    p,
                )
                .on_press(|app: &mut CellarApp| {
                    if let Some(state) = app.modals.schema_visibility.as_mut() {
                        state.hidden.clear();
                        state.show_hidden = false;
                    }
                }),
            )
            .child(
                ui::button("visibility-save", "Save", ButtonKind::Primary, true, p).on_press(save),
            ),
        p,
    );

    Some(ui::panel(
        "schema-visibility",
        p,
        vp,
        PanelSize::auto(420.0),
        ui::header(
            "schema-visibility",
            "Choose schemas",
            Some(&crate::assets::SCHEMA),
            None,
            p,
            |app: &mut CellarApp| dismiss(app, Dialog::SchemaVisibility),
        ),
        body,
        footer,
    ))
}

/// Persist the selection the sidebar reads, then close.
fn save(app: &mut CellarApp) {
    let Some(state) = app.modals.schema_visibility.as_ref() else {
        return;
    };
    let key = schema_visibility_key(&state.connection_id, &state.database);
    let prefs = SchemaVisibilityPrefs {
        hidden: state.hidden.clone(),
        show_hidden: state.show_hidden,
    };
    app.schema_visibility.insert(key, prefs);
    app.modals.schema_visibility = None;
    app.save_session();
}

/// Bulk presets: every schema, or none of them.
fn preset(app: &mut CellarApp, preset: SchemaPreset) {
    let Some(state) = app.modals.schema_visibility.as_ref() else {
        return;
    };
    let schemas: Vec<Schema> = app
        .model
        .databases(&state.connection_id)
        .iter()
        .find(|database| database.name == state.database)
        .map(|database| database.schemas.clone())
        .unwrap_or_default();
    let mut prefs = SchemaVisibilityPrefs {
        hidden: state.hidden.clone(),
        show_hidden: state.show_hidden,
    };
    let selected = preset_names(&schemas, preset);
    set_schema_selection(&mut prefs, &schemas, &selected);
    if let Some(state) = app.modals.schema_visibility.as_mut() {
        state.hidden = prefs.hidden;
        state.show_hidden = prefs.show_hidden;
    }
}
