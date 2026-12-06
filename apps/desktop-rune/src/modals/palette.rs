//! The command palette and the settings overlay.

use super::*;

pub(super) fn command_palette(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let Some(palette) = app.modals.command_palette.as_ref() else {
        return el();
    };
    let visible = palette.visible();
    let mut list = col().w_full().gap(p.px(1.));
    for (index, entry) in visible.iter().take(24).enumerate() {
        let action = entry.action.clone();
        let active = index == palette.active.min(visible.len().saturating_sub(1));
        list = list.child(
            row()
                .key(format!("palette-entry-{index}"))
                .w_full()
                .h(p.px(26.))
                .px(p.px(8.))
                .items_center()
                .gap(p.px(8.))
                .radius(p.px(4.))
                .fill(if active {
                    p.accent_soft
                } else {
                    p.panel_raised
                })
                .hover_fill(p.menu_hover)
                .on_press_tx(move |app: &mut CellarApp, tx: &mut rune::Tx| {
                    app.run_palette_action(action.clone(), tx);
                })
                .child(
                    text(entry.group.clone())
                        .w(p.px(72.))
                        .font(TextStyle::new(p.px(10.5), 500.))
                        .color(p.fg_muted),
                )
                .child(
                    text(entry.label.clone())
                        .font(k.ty.small)
                        .color(p.fg)
                        .grow(1.0),
                )
                .children((!entry.hint.is_empty()).then(|| {
                    text(entry.hint.clone())
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.fg_muted)
                })),
        );
    }
    if visible.is_empty() {
        list = list.child(
            text("No matching commands")
                .font(TextStyle::new(p.px(11.5), 400.))
                .color(p.fg_muted),
        );
    }

    dialog(
        "palette",
        "Command palette",
        p,
        620.0,
        col()
            .gap(p.px(8.))
            .child(
                widgets::compact_input(&palette.query, "Type a command…", p)
                    .on_edit(|app: &mut CellarApp| {
                        app.modals
                            .command_palette
                            .as_mut()
                            .map(|palette| &mut palette.query)
                            .expect("palette open")
                    })
                    .build(k)
                    .key("palette-input")
                    .w_full(),
            )
            .child(
                col()
                    .max_h(p.px(360.))
                    .scroll(rune::ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(list),
            ),
        row()
            .gap(p.px(8.))
            .child(label("↑↓ to move · Return to run · Esc to close", p))
            .child(el().grow(1.0))
            .child(close_button("palette-close", p)),
    )
}

// ---------------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------------

pub(super) fn settings(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let Some(settings) = app.modals.settings.as_ref() else {
        return el();
    };
    let mut categories = col().w(p.px(180.)).gap(p.px(1.));
    for category in [
        cellar_app_core::domain::settings_search::SettingsCategory::General,
        cellar_app_core::domain::settings_search::SettingsCategory::Appearance,
        cellar_app_core::domain::settings_search::SettingsCategory::Editor,
        cellar_app_core::domain::settings_search::SettingsCategory::Grid,
        cellar_app_core::domain::settings_search::SettingsCategory::History,
        cellar_app_core::domain::settings_search::SettingsCategory::Ai,
        cellar_app_core::domain::settings_search::SettingsCategory::Privacy,
        cellar_app_core::domain::settings_search::SettingsCategory::Updates,
        cellar_app_core::domain::settings_search::SettingsCategory::About,
    ] {
        let active = settings.category == category;
        categories = categories.child(
            row()
                .key(format!("settings-{}", category.label()))
                .h(p.px(24.))
                .px(p.px(8.))
                .items_center()
                .radius(p.px(4.))
                .fill(if active {
                    p.accent_soft
                } else {
                    p.panel_raised
                })
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    if let Some(settings) = app.modals.settings.as_mut() {
                        settings.category = category;
                    }
                })
                .child(
                    text(category.label())
                        .font(TextStyle::new(
                            p.px(11.5),
                            if active { 500.0 } else { 400.0 },
                        ))
                        .color(if active { p.fg } else { p.fg_secondary }),
                ),
        );
    }

    let detail = col()
        .grow(1.0)
        .gap(p.px(8.))
        .child(
            text(settings.category.label().to_owned())
                .font(TextStyle::new(p.px(13.), 600.))
                .color(p.fg),
        )
        .child(label(
            format!(
                "Theme {:?} · density {:?} · {} pt · accent {}",
                app.preferences.theme,
                app.preferences.density,
                app.preferences.font_size_px,
                app.preferences.accent
            ),
            p,
        ))
        .child(label(
            format!(
                "Grid: null as {:?} · stripes {} · remember sort {}",
                app.preferences.grid.null_display,
                app.preferences.grid.stripe_rows,
                app.preferences.grid.remember_table_sort
            ),
            p,
        ))
        .child(label(
            format!(
                "Editor: tab size {} · wrap {} · line numbers {}",
                app.preferences.editor.tab_size,
                app.preferences.editor.soft_wrap,
                app.preferences.editor.line_numbers
            ),
            p,
        ))
        .child(
            row()
                .items_center()
                .gap(p.px(8.))
                .child(
                    text("Updates")
                        .font(TextStyle::new(p.px(11.5), 500.))
                        .color(p.fg_secondary),
                )
                .child(
                    text(app.modals.updater.status.label())
                        .font(k.ty.mono)
                        .color(p.fg_muted),
                )
                .child(
                    row()
                        .key("settings-check-updates")
                        .h(p.px(22.))
                        .px(p.px(8.))
                        .center()
                        .radius(p.px(4.))
                        .border(1.0, p.border)
                        .hover_fill(p.menu_hover)
                        .on_press(|app: &mut CellarApp| app.check_for_updates())
                        .child(
                            text("Check for updates")
                                .font(TextStyle::new(p.px(11.), 400.))
                                .color(p.fg_secondary),
                        ),
                ),
        );

    dialog(
        "settings",
        "Settings",
        p,
        720.0,
        row()
            .gap(p.px(12.))
            .h(p.px(380.))
            .child(categories)
            .child(widgets::divider(p))
            .child(detail),
        row()
            .child(el().grow(1.0))
            .child(close_button("settings-close", p)),
    )
}

// ---------------------------------------------------------------------------------------------
// Confirmation
// ---------------------------------------------------------------------------------------------
