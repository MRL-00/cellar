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
    let visible = all
        .iter()
        .filter(|schema| !state.hidden.contains(&schema.name))
        .count();

    let mut list = col().w_full().gap(0.0).key("visibility-list");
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
                .key(format!("visibility-toggle-{name}"))
                .w_full()
                .h(p.px(28.))
                .items_center()
                .gap(p.px(8.))
                .px(p.px(12.))
                .hover_fill(p.panel_raised)
                .on_press(move |app: &mut CellarApp| {
                    if let Some(state) = app.modals.schema_visibility.as_mut() {
                        if !state.hidden.remove(&toggle_name) {
                            state.hidden.insert(toggle_name.clone());
                        }
                        state.show_hidden = true;
                    }
                })
                .child(check_box(shown, p))
                .child(
                    icon(&crate::assets::SCHEMA, p.px(12.))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                )
                .child(
                    text(name.clone())
                        .font(TextStyle::new(p.px(12.), 400.))
                        .color(p.fg_secondary)
                        .grow(1.0),
                )
                .child(
                    text(objects.to_string())
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(p.fg_muted),
                ),
        );
    }

    let body = col()
        .w_full()
        .min_h(0.0)
        .max_h(vp.body_height(p, 60.))
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .gap(p.px(8.))
        .child(
            col()
                .w_full()
                .shrink_by(0.0)
                .gap(p.px(8.))
                .px(p.px(12.))
                .py(p.px(8.))
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
                .child(
                    row()
                        .w_full()
                        .h(p.px(28.))
                        .px(p.px(6.))
                        .items_center()
                        .gap(p.px(6.))
                        .radius(p.px(4.))
                        .border(1.0, p.border_strong)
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
                        .flex_wrap()
                        .gap(p.px(4.))
                        .child(preset_chip("visibility-all", "All", SchemaPreset::All, p))
                        .child(preset_chip(
                            "visibility-none",
                            "None",
                            SchemaPreset::None,
                            p,
                        ))
                        .child(preset_chip(
                            "visibility-non-empty",
                            "Non-empty",
                            SchemaPreset::NonEmpty,
                            p,
                        ))
                        .child(preset_chip(
                            "visibility-empty",
                            "Empty",
                            SchemaPreset::Empty,
                            p,
                        )),
                ),
        )
        .child(ui::list(280.0, p, list));

    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::hint(format!("{visible}/{} visible", all.len()), p))
            .child(el().grow(1.0))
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
            "Visible schemas",
            Some(&crate::assets::SCHEMA),
            Some(
                text(state.database.clone())
                    .font(TextStyle::new(p.px(11.), 400.).mono())
                    .color(p.fg_muted),
            ),
            p,
            |app: &mut CellarApp| dismiss(app, Dialog::SchemaVisibility),
        ),
        body,
        footer,
    ))
}

/// The 14 pt checkbox the GPUI client draws in this list.
fn check_box(checked: bool, p: &CellarPalette) -> El {
    let mut box_ = row()
        .size(p.px(14.), p.px(14.))
        .center()
        .shrink_by(0.0)
        .radius(p.px(3.))
        .border(1.0, if checked { p.accent } else { p.border_strong })
        .fill(if checked { p.accent } else { p.bg });
    if checked {
        box_ = box_.child(
            icon(&crate::assets::CHECK, p.px(9.))
                .color(p.accent_fg)
                .a11y_hidden(),
        );
    }
    box_
}

/// One bulk-selection chip: 20 pt tall, 10.5 pt label, raised on the panel.
fn preset_chip(
    key: &'static str,
    label_text: &'static str,
    preset_value: SchemaPreset,
    p: &CellarPalette,
) -> El {
    row()
        .key(key)
        .h(p.px(20.))
        .px(p.px(8.))
        .center()
        .radius(p.px(3.))
        .border(1.0, p.border_strong)
        .fill(p.panel_raised)
        .hover_fill(p.menu_hover)
        .on_press(move |app: &mut CellarApp| preset(app, preset_value))
        .child(
            text(label_text)
                .font(TextStyle::new(p.px(10.5), 500.))
                .color(p.fg_secondary),
        )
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
