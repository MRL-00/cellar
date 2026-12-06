//! Workspace settings: general, appearance, editor, grid, and keymap.

use super::settings_sections::{
    ACCENTS, MONO_FONTS, SANS_FONTS, readonly, section_block, separator, setting_row,
};
use super::*;
use cellar_app_core::preferences::{Density, Theme};

// ---------------------------------------------------------------------------------------------
// Workspace
// ---------------------------------------------------------------------------------------------

pub(super) fn general(p: &CellarPalette) -> El {
    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block(
            "General",
            vec![
                setting_row(
                    "Startup",
                    Some("restore the last session"),
                    readonly("Restore last session", p),
                    p,
                ),
                setting_row("Default schema search path", None, readonly("public", p), p),
                setting_row(
                    "Confirm before quitting",
                    Some("sessions are saved on quit"),
                    readonly("On", p),
                    p,
                ),
            ],
            p,
        ))
        .child(separator(p))
        .child(section_block(
            "Updates",
            vec![
                setting_row("Channel", None, readonly("stable", p), p),
                setting_row(
                    "Auto-install on quit",
                    Some("install a downloaded build without a restart prompt"),
                    readonly("Off", p),
                    p,
                ),
            ],
            p,
        ))
}

pub(super) fn appearance(app: &CellarApp, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    let theme = match app.preferences.theme {
        Theme::System => "system",
        Theme::Dark => "dark",
        Theme::Light => "light",
    };
    let density_index = match app.preferences.density {
        Density::Compact => 0,
        Density::Comfortable => 1,
    };
    let sans_index = SANS_FONTS
        .iter()
        .position(|font| *font == app.preferences.interface_font)
        .unwrap_or(1);
    let mono_index = MONO_FONTS
        .iter()
        .position(|font| *font == app.preferences.mono_font)
        .unwrap_or(0);

    let mut swatches = row()
        .w_full()
        .flex_wrap()
        .gap(p.px(6.))
        .key("settings-accents");
    for (hex, name) in ACCENTS {
        let active = app.preferences.accent.eq_ignore_ascii_case(hex);
        swatches = swatches.child(
            ui::swatch(format!("settings-accent-{name}"), hex, active, p).on_press(
                move |app: &mut CellarApp| {
                    app.set_accent(Some(hex.to_owned()));
                },
            ),
        );
    }

    // A custom accent: the swatches cover the presets, the field covers the rest.
    // Only a complete `#rrggbb` is applied, so half-typed text never repaints. The
    // bordered field sits left of Apply; a grown field inside a fixed-width row
    // would collapse to its border, so the row carries the width.
    let mut custom_row = row().w_full().items_center().gap(p.px(8.));
    if let Some(settings) = app.modals.settings.as_ref() {
        let draft = settings.custom_accent_hex.text.trim().to_owned();
        custom_row = custom_row.child(
            ui::swatch(
                "settings-accent-preview",
                &draft,
                ui::parse_hex(&draft).is_some_and(|colour| colour == app.theme.palette.accent),
                p,
            )
            .shrink_by(0.0),
        );
        custom_row = custom_row.child(
            row().w(p.px(100.)).shrink_by(0.0).child(ui::field_box(
                ui::input(&settings.custom_accent_hex, "#a78bfa", true, p)
                    .on_edit(|app: &mut CellarApp| {
                        &mut app
                            .modals
                            .settings
                            .as_mut()
                            .expect("settings open")
                            .custom_accent_hex
                    })
                    .build(k)
                    .key("settings-accent-hex")
                    .grow(1.0),
                p,
            )),
        );
    }
    custom_row = custom_row
        .child(
            ui::button(
                "settings-accent-apply",
                "Apply",
                ButtonKind::Secondary,
                true,
                p,
            )
            .shrink_by(0.0)
            .on_press(|app: &mut CellarApp| {
                let raw = app
                    .modals
                    .settings
                    .as_ref()
                    .map(|settings| settings.custom_accent_hex.text.clone())
                    .unwrap_or_default();
                app.set_accent(CellarApp::parse_accent(&raw));
            }),
        )
        .child(ui::hint("#rrggbb", p));

    let accent_column = col()
        .w_full()
        .gap(p.px(6.))
        .child(swatches)
        .child(custom_row);

    let mut size_row = row().items_center().gap(p.px(8.)).child(
        rune_kit::Slider::new("settings-font-size", app.preferences.font_size_px)
            .range(10.0..=22.0)
            .step(0.5)
            .label("Font size")
            .hide_label()
            .width(p.px(220.))
            .on_change(|app: &mut CellarApp, value, _committed| {
                app.preferences.font_size_px = value.clamp(10.0, 22.0);
                app.refresh_theme();
            })
            .build(k),
    );
    if let Some(settings) = app.modals.settings.as_ref() {
        size_row = size_row.child(
            row().w(p.px(72.)).child(ui::field_box(
                ui::input(&settings.font_size, "13.5", true, p)
                    .on_change(|app: &mut CellarApp, _| {
                        let raw = app
                            .modals
                            .settings
                            .as_ref()
                            .map(|settings| settings.font_size.text.clone())
                            .unwrap_or_default();
                        if let Some(px) = cellar_app_core::preferences::parse_font_size(&raw) {
                            app.preferences.font_size_px = px;
                            app.refresh_theme();
                        }
                    })
                    .build(k)
                    .key("settings-font-size-input")
                    .grow(1.0),
                p,
            )),
        );
    }
    size_row = size_row.child(ui::hint("10–22 px", p));

    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block(
            "Theme",
            vec![
                setting_row(
                    "Theme",
                    None,
                    ui::segments(
                        "settings-theme",
                        &[("system", "system"), ("dark", "dark"), ("light", "light")],
                        theme,
                        p,
                        |app, value| {
                            app.preferences.theme = match value {
                                "light" => Theme::Light,
                                "system" => Theme::System,
                                _ => Theme::Dark,
                            };
                            app.refresh_theme();
                        },
                    ),
                    p,
                ),
                setting_row("Accent", None, accent_column, p),
                setting_row(
                    "Density",
                    None,
                    ui::segments(
                        "settings-density",
                        &[("compact", "compact"), ("comfortable", "comfortable")],
                        if density_index == 0 {
                            "compact"
                        } else {
                            "comfortable"
                        },
                        p,
                        |app, value| {
                            app.preferences.density = if value == "comfortable" {
                                Density::Comfortable
                            } else {
                                Density::Compact
                            };
                            app.refresh_theme();
                        },
                    ),
                    p,
                ),
            ],
            p,
        ))
        .child(separator(p))
        .child(section_block(
            "Type",
            vec![
                setting_row(
                    "Interface font",
                    None,
                    cycler(
                        "settings-ui-font",
                        sans_index,
                        &SANS_FONTS,
                        p,
                        |app, index| {
                            if let Some(font) = SANS_FONTS.get(index) {
                                app.preferences.interface_font = (*font).to_owned();
                                app.refresh_theme();
                            }
                        },
                    ),
                    p,
                ),
                setting_row(
                    "Editor / mono font",
                    None,
                    cycler(
                        "settings-mono-font",
                        mono_index,
                        &MONO_FONTS,
                        p,
                        |app, index| {
                            if let Some(font) = MONO_FONTS.get(index) {
                                app.preferences.mono_font = (*font).to_owned();
                                app.refresh_theme();
                            }
                        },
                    ),
                    p,
                ),
                setting_row("Font size", Some("UI scale follows this"), size_row, p),
                setting_row(
                    "Show traffic lights",
                    None,
                    ui::toggle("settings-traffic-lights", true, p).opacity(0.85),
                    p,
                ),
                setting_row(
                    "Native window controls",
                    None,
                    ui::toggle("settings-native-controls", false, p).opacity(0.85),
                    p,
                ),
            ],
            p,
        ))
        .child(separator(p))
        .child(section_block(
            "Reset",
            vec![setting_row(
                "Appearance",
                Some("Restore theme, accent, density, fonts and size to defaults."),
                ui::button(
                    "settings-reset-appearance",
                    "Reset to defaults",
                    ButtonKind::Secondary,
                    true,
                    p,
                )
                .on_press(reset_appearance),
                p,
            )],
            p,
        ))
}

/// Restore every appearance preference, then rebuild the palette and mirror the
/// accent back into the hex draft so the field never disagrees with the theme.
fn reset_appearance(app: &mut CellarApp) {
    let defaults = cellar_app_core::preferences::Preferences::default();
    app.preferences.theme = defaults.theme;
    app.preferences.density = defaults.density;
    app.preferences.accent = defaults.accent;
    app.preferences.font_size_px = defaults.font_size_px;
    app.preferences.interface_font = defaults.interface_font;
    app.preferences.mono_font = defaults.mono_font;
    let accent = app.preferences.accent.clone();
    app.refresh_theme();
    if let Some(settings) = app.modals.settings.as_mut() {
        settings.sync_accent(&accent);
        settings
            .font_size
            .replace_text(format!("{:.1}", app.preferences.font_size_px));
    }
    app.save_session();
}

pub(super) fn editor(app: &CellarApp, p: &CellarPalette, _k: &rune_kit::Kit) -> El {
    let editor = &app.preferences.editor;
    col()
        .w_full()
        .gap(p.px(8.))
        .child(section_block(
            "SQL editor",
            vec![
                setting_row(
                    "Tab size",
                    None,
                    ui::segments(
                        "settings-tab-size",
                        &[("2", "2"), ("4", "4"), ("8", "8")],
                        match editor.tab_size {
                            2 => "2",
                            8 => "8",
                            _ => "4",
                        },
                        p,
                        |app, value| {
                            app.preferences.editor.tab_size = value.parse().unwrap_or(4);
                        },
                    ),
                    p,
                ),
                setting_row(
                    "Soft wrap",
                    Some("wrap long lines in the editor"),
                    ui::toggle("settings-soft-wrap", editor.soft_wrap, p).on_press(
                        |app: &mut CellarApp| {
                            let next = !app.preferences.editor.soft_wrap;
                            app.preferences.editor.soft_wrap = next;
                            if let Some(id) = app.active_tab_id()
                                && let Some(editor) = app.query_editors.get_mut(&id.to_string())
                            {
                                editor.wrap = next;
                            }
                        },
                    ),
                    p,
                ),
                setting_row(
                    "Show line numbers",
                    Some("gutter"),
                    ui::toggle("settings-line-numbers", editor.line_numbers, p).on_press(
                        |app: &mut CellarApp| {
                            let next = !app.preferences.editor.line_numbers;
                            app.preferences.editor.line_numbers = next;
                            if let Some(id) = app.active_tab_id()
                                && let Some(editor) = app.query_editors.get_mut(&id.to_string())
                            {
                                editor.line_numbers = next;
                            }
                        },
                    ),
                    p,
                ),
                setting_row(
                    "Bracket matching",
                    None,
                    ui::toggle("settings-brackets", editor.bracket_matching, p).on_press(
                        |app: &mut CellarApp| {
                            app.preferences.editor.bracket_matching =
                                !app.preferences.editor.bracket_matching;
                        },
                    ),
                    p,
                ),
            ],
            p,
        ))
        .child(separator(p))
        .child(section_block(
            "Execution",
            vec![
                setting_row(
                    "Statement at cursor runs",
                    None,
                    readonly("current statement, else the selection", p),
                    p,
                ),
                setting_row("Indent with", None, readonly("Spaces", p), p),
                setting_row("Keyword case", None, readonly("Preserve", p), p),
            ],
            p,
        ))
        .child(separator(p))
        .child(ui::hint(
            "Formatting, keyword case, and auto-format-on-save have no preference field yet; \
             the values above are what this build does. Tab size applies to new tabs.",
            p,
        ))
}

pub(super) fn grid(app: &CellarApp, p: &CellarPalette, _k: &rune_kit::Kit) -> El {
    let grid = &app.preferences.grid;
    let null_index = match grid.null_display.as_str() {
        "∅" => 1,
        "(empty)" => 2,
        _ => 0,
    };
    col().w_full().gap(p.px(8.)).child(section_block(
        "Data grid",
        vec![
            setting_row(
                "NULL display",
                Some("how an empty value is drawn"),
                cycler(
                    "settings-null-display",
                    null_index,
                    &["NULL", "∅", "(empty)"],
                    p,
                    |app, index| {
                        app.preferences.grid.null_display = match index {
                            1 => "∅".to_owned(),
                            2 => "(empty)".to_owned(),
                            _ => "NULL".to_owned(),
                        };
                    },
                ),
                p,
            ),
            setting_row(
                "Stripe alternating rows",
                None,
                ui::toggle("settings-stripe-rows", grid.stripe_rows, p).on_press(
                    |app: &mut CellarApp| {
                        app.preferences.grid.stripe_rows = !app.preferences.grid.stripe_rows;
                    },
                ),
                p,
            ),
            setting_row(
                "Remember table sort",
                None,
                ui::toggle("settings-remember-sort", grid.remember_table_sort, p).on_press(
                    |app: &mut CellarApp| {
                        app.preferences.grid.remember_table_sort =
                            !app.preferences.grid.remember_table_sort;
                    },
                ),
                p,
            ),
            setting_row(
                "Row height",
                None,
                readonly(
                    if app.preferences.density == Density::Compact {
                        "25 px (compact)"
                    } else {
                        "28 px (comfortable)"
                    },
                    p,
                ),
                p,
            ),
            setting_row(
                "Page size",
                None,
                readonly("bounded pages, no preference yet", p),
                p,
            ),
        ],
        p,
    ))
}

/// The keymap table: a preset track and every installed shortcut, grouped the
/// way the GPUI client groups them.
pub(super) fn keymap(p: &CellarPalette) -> El {
    type Shortcuts = (
        &'static str,
        &'static [(&'static str, &'static [&'static str])],
    );
    const GROUPS: [Shortcuts; 3] = [
        (
            "Workspace",
            &[
                ("Command palette", &["⌘", "K"]),
                ("New connection", &["⌘", "N"]),
                ("New SQL tab", &["⌘", "T"]),
                ("Close tab", &["⌘", "W"]),
                ("Settings", &["⌘", ","]),
                ("Toggle sidebar", &["⌘", "B"]),
                ("Toggle AI panel", &["⌘", "J"]),
                ("Toggle results panel", &["⌘", "↓"]),
            ],
        ),
        (
            "Editor",
            &[
                ("Run statement", &["⌘", "⏎"]),
                ("Run selection", &["⌥", "⏎"]),
                ("Format", &["⌥", "⇧", "F"]),
                ("Accept ghost text", &["Tab"]),
                ("Show schema for symbol", &["F12"]),
            ],
        ),
        (
            "Grid",
            &[
                ("Edit cell", &["⏎"]),
                ("Revert cell", &["Esc"]),
                ("Commit changes", &["⌘", "S"]),
                ("Revert all pending", &["⌘", "⇧", "Z"]),
                ("Set NULL", &["⌘", "⌫"]),
            ],
        ),
    ];

    // The preset track is informational: rebinding is not implemented, so the
    // inactive presets are drawn as static segments rather than live controls.
    let mut preset = ui::segment_track(p).key("settings-keymap-preset");
    for (index, name) in ["Cellar", "DataGrip", "VS Code", "Linear"]
        .into_iter()
        .enumerate()
    {
        preset = preset.child(ui::segment(
            format!("settings-keymap-preset-{name}"),
            name,
            index == 0,
            p,
        ));
    }

    let mut content = col().w_full().gap(p.px(8.)).child(section_block(
        "Keymap",
        vec![setting_row("Preset", None, preset, p)],
        p,
    ));
    for (group, shortcuts) in GROUPS {
        let mut table = col().w_full();
        for (label, keys) in shortcuts {
            let mut caps = row().gap(p.px(2.));
            for key in keys.iter() {
                caps = caps.child(ui::keycap(*key, p));
            }
            table = table.child(
                row()
                    .w_full()
                    .h(p.px(34.))
                    .items_center()
                    .gap(p.px(12.))
                    .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
                    .border_dash(3.0, 3.0)
                    .child(
                        text(*label)
                            .font(TextStyle::new(p.px(12.), 400.))
                            .color(p.fg_secondary)
                            .grow(1.0),
                    )
                    .child(caps)
                    .child(
                        row()
                            .size(p.px(22.), p.px(22.))
                            .center()
                            .opacity(0.6)
                            .child(
                                icon(&crate::assets::EDIT, p.px(10.))
                                    .color(p.fg_muted)
                                    .a11y_hidden(),
                            ),
                    ),
            );
        }
        content = content
            .child(separator(p))
            .child(section_block(group, vec![table], p));
    }
    content.child(separator(p)).child(ui::hint(
        "Rebinding keys is not implemented yet; the shortcuts listed are the ones this build \
         installs.",
        p,
    ))
}
