//! Settings section content: Workspace, AI, Data, and System.
//!
//! Controls that have a home in [`cellar_app_core::preferences`] write it and
//! rebuild the theme. Controls whose preference does not exist yet are drawn
//! read-only with the value the client actually uses, so nothing pretends to be
//! configurable when it is not.

use super::*;
use cellar_app_core::domain::settings_search::SettingsCategory;

/// Interface families the client can ask Rune to use.
pub(super) const SANS_FONTS: [&str; 7] = [
    "Geist",
    "Inter",
    "SF Pro Text",
    "Helvetica Neue",
    "Arial",
    "Roboto",
    "Segoe UI",
];

/// Monospace families offered for SQL, identifiers, and data.
pub(super) const MONO_FONTS: [&str; 9] = [
    "JetBrains Mono",
    "Geist Mono",
    "SF Mono",
    "Menlo",
    "Monaco",
    "Fira Code",
    "Cascadia Code",
    "Source Code Pro",
    "Consolas",
];

/// The 15 accent swatches, matching the GPUI palette.
pub(super) const ACCENTS: [(&str, &str); 15] = [
    ("#4ade80", "Green"),
    ("#60a5fa", "Blue"),
    ("#a78bfa", "Purple"),
    ("#fbbf24", "Amber"),
    ("#e3b341", "Gold"),
    ("#e07a5f", "Terracotta"),
    ("#b5b3e8", "Periwinkle"),
    ("#b8d670", "Lime"),
    ("#d878a8", "Rose"),
    ("#4dd4d4", "Teal"),
    ("#c44a4a", "Crimson"),
    ("#c9a86a", "Sand"),
    ("#a8475c", "Maroon"),
    ("#ffd60a", "Yellow"),
    ("#8a8a8a", "Graphite"),
];

/// The section body for one category.
pub(super) fn section(
    app: &CellarApp,
    category: SettingsCategory,
    p: &CellarPalette,
    k: &rune_kit::Kit,
) -> El {
    use crate::modals::{settings_ai, settings_data, settings_system, settings_workspace};
    match category {
        SettingsCategory::General => settings_workspace::general(p),
        SettingsCategory::Appearance => settings_workspace::appearance(app, p, k),
        SettingsCategory::Editor => settings_workspace::editor(app, p, k),
        SettingsCategory::Grid => settings_workspace::grid(app, p, k),
        SettingsCategory::Keymap => settings_workspace::keymap(p),
        SettingsCategory::Connections => settings_data::connections(p),
        SettingsCategory::History => settings_data::history(app, p),
        SettingsCategory::Backups => settings_data::backups(app, p),
        SettingsCategory::Ai => settings_ai::ai_settings(app, p, k),
        SettingsCategory::Privacy => settings_system::privacy(app, p),
        SettingsCategory::Updates => settings_system::updates(app, p),
        SettingsCategory::About => settings_system::about(app, p),
    }
}

// ---------------------------------------------------------------------------------------------
// Layout helpers
// ---------------------------------------------------------------------------------------------

pub(super) fn section_block(title: &'static str, rows: Vec<El>, p: &CellarPalette) -> El {
    let mut block = col().w_full().gap(p.px(8.)).child(
        text(title)
            .font(TextStyle::new(p.px(12.5), 600.))
            .color(p.fg),
    );
    for row in rows {
        block = block.child(row);
    }
    block
}

/// A section title with the one-line explanation GPUI puts under it.
pub(super) fn section_intro(title: &'static str, sub: &'static str, p: &CellarPalette) -> El {
    col()
        .w_full()
        .gap(p.px(4.))
        .child(
            text(title)
                .font(TextStyle::new(p.px(12.5), 600.))
                .color(p.fg),
        )
        .child(ui::label(sub, p))
}

/// Rows without a section title, for a block that already carries its own
/// heading and sub-line.
pub(super) fn rows_block(rows: Vec<El>, p: &CellarPalette) -> El {
    let mut block = col().w_full().gap(p.px(8.));
    for row in rows {
        block = block.child(row);
    }
    block
}

pub(super) fn separator(p: &CellarPalette) -> El {
    el().w_full().h(1.0).my(p.px(12.)).fill(p.border_divider)
}

/// A settings row: a 180 pt label column, a hint, and the control.
pub(super) fn setting_row(
    label_text: &'static str,
    hint_text: Option<&'static str>,
    content: El,
    p: &CellarPalette,
) -> El {
    let mut caption = col().w(p.px(180.)).gap(p.px(1.)).child(
        text(label_text)
            .font(TextStyle::new(p.px(12.), 500.))
            .color(p.fg_secondary),
    );
    if let Some(hint_text) = hint_text {
        caption = caption.child(ui::hint(hint_text, p));
    }
    row()
        .w_full()
        .min_h(p.px(24.))
        .items_center()
        .gap(p.px(12.))
        .child(caption)
        .child(row().grow(1.0).min_w(0.0).items_center().child(content))
}

pub(super) fn readonly(value: impl Into<String>, p: &CellarPalette) -> El {
    row()
        .h(p.px(FIELD_HEIGHT))
        .px(p.px(8.))
        .items_center()
        .radius(p.px(4.))
        .border(1.0, p.border_strong)
        .fill(p.inset)
        .child(
            text(value.into())
                .font(TextStyle::new(p.px(12.), 400.).mono())
                .color(p.fg_muted),
        )
}
