//! The command palette (⌘K): a focused search field over ranked groups.
//!
//! Arrow keys, Return, and Escape are handled by the global shortcut table, so
//! the palette only has to show which entry is active and run one on click.

use super::*;
use crate::state::modals::{CommandPaletteState, PaletteEntry};

/// Group order, best first.
const GROUP_ORDER: [&str; 7] = [
    "Actions",
    "Templates",
    "Tabs",
    "Connections",
    "Catalog",
    "Columns",
    "View",
];

/// How many results the list shows, before and after typing.
const IDLE_LIMIT: usize = 80;
const QUERY_LIMIT: usize = 120;

fn group_rank(group: &str) -> usize {
    GROUP_ORDER
        .iter()
        .position(|candidate| *candidate == group)
        .unwrap_or(GROUP_ORDER.len())
}

fn group_icon(group: &str) -> &'static rune::Icon {
    match group {
        "Actions" => &crate::assets::BOLT,
        "Templates" => &crate::assets::STAR,
        "Catalog" => &crate::assets::TABLE,
        "Columns" => &crate::assets::BRACKET,
        "Connections" => &crate::assets::DATABASE,
        "Tabs" => &crate::assets::TERMINAL,
        _ => &crate::assets::LAYOUT,
    }
}

fn group_icon_color(group: &str, p: &CellarPalette) -> rune::Color {
    match group {
        "Actions" => p.warn,
        _ => p.fg_tertiary,
    }
}

/// The visible entries, ranked by group and capped.
pub(super) fn ranked(palette: &CommandPaletteState) -> Vec<&PaletteEntry> {
    let query = !palette.query.text.trim().is_empty();
    let mut visible = palette.visible();
    visible.sort_by_key(|entry| group_rank(&entry.group));
    visible.truncate(if query { QUERY_LIMIT } else { IDLE_LIMIT });
    visible
}

pub(super) fn command_palette(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let palette = app.modals.command_palette.as_ref()?;
    let k = &app.theme.kit;
    let visible = ranked(palette);
    let count = visible.len();
    let query = palette.query.text.trim().to_owned();
    let active = palette.active.min(count.saturating_sub(1));

    let mut list = col()
        .w_full()
        .pt(p.px(4.))
        .pb(p.px(6.))
        .key("palette-results");
    let mut previous = String::new();
    for (index, entry) in visible.iter().enumerate() {
        if entry.group != previous {
            previous = entry.group.clone();
            list = list.child(
                row()
                    .w_full()
                    .pt(p.px(6.))
                    .pb(p.px(2.))
                    .px(p.px(14.))
                    .child(ui::section_label(entry.group.clone(), p)),
            );
        }
        list = list.child(entry_row(index, entry, index == active, p));
    }
    if count == 0 {
        list = list.child(ui::empty_state(
            if query.is_empty() {
                "No commands available".to_owned()
            } else {
                format!("No matches for “{query}”")
            },
            p,
        ));
    }

    let header = row()
        .w_full()
        .h(p.px(HEADER_HEIGHT))
        .px(p.px(12.))
        .items_center()
        .gap(p.px(9.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            icon(&crate::assets::SEARCH, p.px(13.))
                .color(p.fg_muted)
                .a11y_hidden(),
        )
        .child(
            ui::input(
                &palette.query,
                "Search tables, columns, commands…",
                false,
                p,
            )
            .on_edit(|app: &mut CellarApp| {
                &mut app
                    .modals
                    .command_palette
                    .as_mut()
                    .expect("palette open")
                    .query
            })
            .build(k)
            .key("palette-input")
            .grow(1.0),
        )
        .child(ui::keycap("esc", p));

    let footer = ui::footer_sized(
        row()
            .w_full()
            .items_center()
            .gap(p.px(12.))
            .child(
                row()
                    .items_center()
                    .gap(p.px(4.))
                    .child(ui::keycap("↑↓", p))
                    .child(ui::hint("navigate", p)),
            )
            .child(
                row()
                    .items_center()
                    .gap(p.px(4.))
                    .child(ui::keycap("⏎", p))
                    .child(ui::hint("select", p)),
            )
            .child(el().grow(1.0))
            .child(ui::hint(format!("{count} matches"), p)),
        30.0,
        p,
    );

    Some(ui::panel(
        "palette",
        p,
        vp,
        PanelSize::auto(580.0).top(0.14),
        header,
        col()
            .w_full()
            .min_h(0.0)
            .max_h(vp.body_height(p, 60.).min(p.px(420.)))
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .child(list),
        footer,
    ))
}

fn entry_row(index: usize, entry: &PaletteEntry, active: bool, p: &CellarPalette) -> El {
    let action = entry.action.clone();
    let mut line = row()
        .key(format!("palette-entry-{index}"))
        .w_full()
        .min_h(p.px(32.))
        .px(p.px(14.))
        .py(p.px(6.))
        .items_center()
        .gap(p.px(10.))
        .fill(if active { p.accent_soft } else { p.panel })
        .hover_fill(if active { p.accent_soft } else { p.panel_muted })
        .on_press_tx(move |app: &mut CellarApp, tx: &mut rune::Tx| {
            app.run_palette_action(action.clone(), tx);
        })
        .child(
            row().w(p.px(18.)).items_center().child(
                icon(group_icon(&entry.group), p.px(11.))
                    .color(group_icon_color(&entry.group, p))
                    .a11y_hidden(),
            ),
        )
        .child(
            text(entry.label.clone())
                .font(TextStyle::new(p.px(12.5), 500.))
                .color(if active { p.accent } else { p.fg_secondary }),
        );
    if !entry.hint.is_empty() {
        line = line.child(
            text(entry.hint.clone())
                .font(TextStyle::new(p.px(12.), 400.))
                .color(p.fg_muted)
                .grow(1.0),
        );
    } else {
        line = line.child(el().grow(1.0));
    }
    if !entry.kbd.is_empty() {
        line = line.child(ui::keycaps(&entry.kbd, p));
    }
    line
}
