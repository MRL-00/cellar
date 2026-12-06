//! Save the current query as a reusable template.

use super::*;
use crate::theme::CellarPalette;

pub(super) fn save_template(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let state = app.modals.save_template.as_ref()?;
    let k = &app.theme.kit;
    let can_save = state.to_template().is_some() && !state.saving;

    let body = col()
        .w_full()
        .min_h(0.0)
        .max_h(vp.body_height(p, 40.))
        .padding(p.px(14.))
        .gap(p.px(10.))
        .child(ui::form_row(
            "Name",
            Some("Shown in the palette's Templates group"),
            p,
            ui::field_box(
                ui::input(&state.name, "Active users by plan", false, p)
                    .on_edit(|app: &mut CellarApp| {
                        &mut app.modals.save_template.as_mut().expect("template").name
                    })
                    .build(k)
                    .key("template-name")
                    .grow(1.0),
                p,
            ),
        ))
        .child(ui::form_row(
            "Description",
            Some("What this query answers"),
            p,
            ui::field_box(
                ui::input(
                    &state.description,
                    "Counts signups per plan for the last 30 days",
                    false,
                    p,
                )
                .on_edit(|app: &mut CellarApp| {
                    &mut app
                        .modals
                        .save_template
                        .as_mut()
                        .expect("template")
                        .description
                })
                .build(k)
                .key("template-description")
                .grow(1.0),
                p,
            ),
        ))
        .child(ui::form_row(
            "SQL",
            None,
            p,
            ui::code_block(state.sql.clone(), Some(220.0), p, k),
        ))
        .children(
            state
                .error
                .as_ref()
                .map(|error| ui::status_line(error.clone(), p.prod, p)),
        );

    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::hint(
                "Templates stay on this machine with your other query history.",
                p,
            ))
            .child(el().grow(1.0))
            .child(
                ui::button("template-cancel", "Cancel", ButtonKind::Secondary, true, p)
                    .on_press(|app: &mut CellarApp| dismiss(app, Dialog::SaveTemplate)),
            )
            .child(ui::press_if(
                can_save,
                ui::button(
                    "template-save",
                    if state.saving {
                        "Saving…"
                    } else {
                        "Save template"
                    },
                    ButtonKind::Primary,
                    can_save,
                    p,
                ),
                save,
            )),
        p,
    );

    Some(ui::panel(
        "save-template",
        p,
        vp,
        PanelSize::auto(560.0),
        ui::header(
            "save-template",
            "Save query as template",
            Some(&crate::assets::STAR),
            None,
            p,
            |app: &mut CellarApp| dismiss(app, Dialog::SaveTemplate),
        ),
        body,
        footer,
    ))
}

/// Keep the template in memory for this session and persist it best-effort, so
/// the palette offers it immediately.
fn save(app: &mut CellarApp) {
    let Some(state) = app.modals.save_template.as_ref() else {
        return;
    };
    let Some(template) = state.to_template() else {
        return;
    };
    if let Some(state) = app.modals.save_template.as_mut() {
        state.saving = true;
        state.error = None;
    }
    app.query_templates
        .retain(|existing| existing.name != template.name);
    app.query_templates.push(template.clone());
    app.runtime.spawn(async move {
        let _ = cellar_runtime::query_templates::save(template).await;
    });
    app.modals.save_template = None;
}
