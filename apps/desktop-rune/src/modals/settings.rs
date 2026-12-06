//! Settings: a category rail on the left, the section's controls on the right,
//! and a live search that jumps straight to a matching row.
//!
//! Every control writes `CellarApp::preferences` and rebuilds the theme, so a
//! change is visible before the dialog closes.

use super::*;
use crate::state::modals::SettingsState;
use cellar_app_core::domain::settings_search::{self, SettingsCategory};

/// Rail width in points, before UI scale.
const RAIL_WIDTH: f32 = 200.0;

/// Section groupings, matching the GPUI rail.
pub(super) const GROUPS: [(&str, &[SettingsCategory]); 4] = [
    (
        "Workspace",
        &[
            SettingsCategory::General,
            SettingsCategory::Appearance,
            SettingsCategory::Editor,
            SettingsCategory::Grid,
            SettingsCategory::Keymap,
        ],
    ),
    (
        "Data",
        &[
            SettingsCategory::Connections,
            SettingsCategory::History,
            SettingsCategory::Backups,
        ],
    ),
    ("Intelligence", &[SettingsCategory::Ai]),
    (
        "System",
        &[
            SettingsCategory::Privacy,
            SettingsCategory::Updates,
            SettingsCategory::About,
        ],
    ),
];

fn settings_mut(app: &mut CellarApp) -> &mut SettingsState {
    app.modals.settings.as_mut().expect("settings open")
}

pub(super) fn settings(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let state = app.modals.settings.as_ref()?;
    let k = &app.theme.kit;
    let query = state.search.text.trim().to_owned();
    let results = settings_search::search(&query);

    let header = row()
        .w_full()
        .h(p.px(42.))
        .pl(p.px(12.))
        .pr(p.px(8.))
        .items_center()
        .gap(p.px(10.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            icon(&crate::assets::SETTINGS, p.px(14.))
                .color(p.accent)
                .a11y_hidden(),
        )
        .child(
            text("Settings")
                .font(TextStyle::new(p.px(14.), 600.))
                .color(p.fg),
        )
        .child(el().h(p.px(14.)).w(1.0).fill(p.border_divider))
        .child(
            text(state.category.label().to_owned())
                .font(TextStyle::new(p.px(12.), 400.).mono())
                .color(p.fg_secondary),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .w(p.px(260.))
                .h(p.px(24.))
                .px(p.px(7.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(4.))
                .border(1.0, p.border_strong)
                .fill(p.inset)
                .child(
                    icon(&crate::assets::SEARCH, p.px(11.))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                )
                .child(
                    ui::input(&state.search, "Search settings…", false, p)
                        .on_edit(|app: &mut CellarApp| &mut settings_mut(app).search)
                        .build(k)
                        .key("settings-search")
                        .grow(1.0),
                )
                .child(ui::keycap("⌘F", p)),
        )
        .child(
            row()
                .key("settings-close")
                .size(p.px(24.), p.px(24.))
                .center()
                .radius(p.px(4.))
                .hover_fill(p.panel_raised)
                .on_press(|app: &mut CellarApp| dismiss(app, Dialog::Settings))
                .child(
                    icon(&crate::assets::CLOSE, p.px(13.))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                ),
        );

    let content = if query.is_empty() {
        settings_sections::section(app, state.category, p, k)
    } else {
        search_results(&query, &results, p)
    };

    // Section bodies inset 24 pt from the rail, 18 pt under the header, as the
    // GPUI content pane does.
    let pane = col()
        .key("settings-pane")
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .px(p.px(24.))
        .pt(p.px(18.))
        .pb(p.px(24.))
        .child(content);

    let body = row()
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(nav(app, p, k, &query, &results))
        .child(el().h_full().w(1.0).fill(p.border))
        .child(pane);

    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(6.))
            .child(
                el().size(p.px(6.), p.px(6.))
                    .radius(p.px(3.))
                    .fill(p.insert),
            )
            .child(ui::hint("Saved locally", p))
            .child(
                text("~/.cellar".to_owned())
                    .font(TextStyle::new(p.px(11.), 400.).mono())
                    .color(p.fg_secondary),
            )
            .child(el().grow(1.0))
            .child(ui::button(
                "settings-reset-section",
                "Reset section",
                ButtonKind::Secondary,
                false,
                p,
            ))
            .child(
                ui::button_icon(
                    "settings-done",
                    &crate::assets::CHECK,
                    "Done",
                    ButtonKind::Primary,
                    true,
                    p,
                )
                .on_press(|app: &mut CellarApp| dismiss(app, Dialog::Settings)),
            ),
        p,
    );

    let height = p.px(660.).min(vp.max_panel_height(p));
    Some(ui::panel(
        "settings",
        p,
        vp,
        PanelSize::fixed(960.0, height / p.ui_scale),
        header,
        body,
        footer,
    ))
}

fn nav(
    app: &CellarApp,
    p: &CellarPalette,
    _k: &rune_kit::Kit,
    query: &str,
    results: &[settings_search::Entry],
) -> El {
    let state = app.modals.settings.as_ref().expect("settings open");
    let mut rail = col()
        .key("settings-nav")
        .w(p.px(RAIL_WIDTH))
        .h_full()
        .py(p.px(8.))
        .fill(p.bg)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    let needle = query.to_ascii_lowercase();
    for (group, categories) in GROUPS {
        let group_matches = !needle.is_empty() && group.to_ascii_lowercase().contains(&needle);
        let visible: Vec<SettingsCategory> = categories
            .iter()
            .copied()
            .filter(|category| {
                needle.is_empty()
                    || group_matches
                    || category.label().to_ascii_lowercase().contains(&needle)
                    || results.iter().any(|entry| entry.category == *category)
            })
            .collect();
        if visible.is_empty() {
            continue;
        }
        rail = rail.child(
            row()
                .w_full()
                .px(p.px(14.))
                .py(p.px(4.))
                .child(ui::section_label(group, p)),
        );
        for category in visible {
            let active = category == state.category;
            let count = results
                .iter()
                .filter(|entry| entry.category == category)
                .count();
            let mut item = row()
                .key(format!("settings-nav-{}", category.label()))
                .w_full()
                .h(p.px(26.))
                .pl(p.px(14.))
                .pr(p.px(10.))
                .items_center()
                .gap(p.px(8.))
                .border_sides([0.0, 0.0, 0.0, 2.0], if active { p.accent } else { p.bg })
                .fill(if active { p.accent_soft } else { p.bg })
                .hover_fill(if active {
                    p.accent_soft
                } else {
                    p.panel_raised
                })
                .on_press(move |app: &mut CellarApp| {
                    settings_mut(app).category = category;
                })
                .child(
                    icon(
                        crate::assets::icon(category.icon()).unwrap_or(&crate::assets::SETTINGS),
                        p.px(12.),
                    )
                    .color(if active { p.accent } else { p.fg_tertiary })
                    .a11y_hidden(),
                )
                .child(
                    text(category.label())
                        .font(TextStyle::new(p.px(12.), if active { 500. } else { 400. }))
                        .color(if active { p.accent } else { p.fg_secondary })
                        .grow(1.0),
                );
            if !query.is_empty() && count > 0 {
                item = item.child(
                    text(count.to_string())
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(if active { p.accent } else { p.fg_muted }),
                );
            }
            if query.is_empty() && category == SettingsCategory::Ai {
                item = item.child(
                    ui::pill("BYO KEY", p.accent, p.accent_soft, p)
                        .border(1.0, p.accent.alpha(0.32)),
                );
            }
            rail = rail.child(item);
        }
    }
    rail.child(el().grow(1.0)).child(
        row()
            .w_full()
            .items_center()
            .gap(p.px(4.))
            .pl(p.px(14.))
            .py(p.px(10.))
            .border_sides([1.0, 0.0, 0.0, 0.0], p.border_divider)
            .child(
                text(concat!("v", env!("CARGO_PKG_VERSION")).to_owned())
                    .font(TextStyle::new(p.px(11.), 400.).mono())
                    .color(p.fg_muted),
            )
            .child(
                text("·".to_owned())
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_muted),
            )
            .child(ui::hint("docs", p).opacity(0.7)),
    )
}

/// Live search: every matching row, grouped by category, that jumps the pane.
fn search_results(query: &str, results: &[settings_search::Entry], p: &CellarPalette) -> El {
    let mut list = col()
        .w_full()
        .gap(p.px(2.))
        .key("settings-search-results")
        .child(ui::label(
            settings_search::results_summary(results.len(), query),
            p,
        ));
    if results.is_empty() {
        return list.child(ui::empty_state(
            "Try “theme”, “font”, “null”, “provider”, or “updates”.",
            p,
        ));
    }
    let mut previous = None;
    for (index, entry) in results.iter().enumerate() {
        if previous != Some(entry.category) {
            previous = Some(entry.category);
            list = list.child(
                row()
                    .w_full()
                    .pt(p.px(6.))
                    .pb(p.px(2.))
                    .child(ui::section_label(entry.category.label(), p)),
            );
        }
        let category = entry.category;
        list = list.child(
            row()
                .key(format!("settings-result-{index}"))
                .w_full()
                .h(p.px(30.))
                .px(p.px(8.))
                .items_center()
                .gap(p.px(8.))
                .radius(p.px(4.))
                .hover_fill(p.panel_raised)
                .on_press(move |app: &mut CellarApp| {
                    let settings = settings_mut(app);
                    settings.category = category;
                    settings.search.replace_text("");
                })
                .child(
                    text(entry.label)
                        .font(TextStyle::new(p.px(12.5), 500.))
                        .color(p.fg)
                        .grow(1.0),
                )
                .child(
                    text(entry.section)
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                ),
        );
    }
    list
}
