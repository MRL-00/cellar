//! The bottom panel: its 28pt tab header and the dispatch to each tab body.
//!
//! Header provenance: `bottom_panel_header.rs` (GPUI 1.0.14). The header is one
//! row of six tabs in the order the reference ships — `Results`, `Messages`,
//! `Plan`, `History`, `Notices`, `Find Usages` — each with an accent icon, its
//! label, and a count pill. A hairline divider and the active target's
//! breadcrumb follow the tabs; the right edge carries icon-only actions (export,
//! expand, collapse) with no text labels.
//!
//! `Structure` is not one of the six: the schema tree reveals it directly, and
//! the header only grows that tab while it is the selected one.

use rune::{El, TextStyle, el, icon, row, text};

use super::bottom_panel_history::history_body;
use super::bottom_panel_views::{messages_body, notices_body, results_body};
use super::{plan, structure};
use crate::assets::{
    CHEVRONS_DOWN, EXPAND, FILE_TEXT, HISTORY, INFO, SEARCH, TABLE, TREE, TRIANGLE_ALERT,
};
use crate::state::{BottomPanelTabChoice, CellarApp};
use crate::theme::CellarPalette;

/// GPUI 1.0.14's header tabs, label for label and in order. `Plan` keeps its
/// short label, and `Results` leads the strip as the default tab.
const PANEL_TABS: [(BottomPanelTabChoice, &str); 6] = [
    (BottomPanelTabChoice::Results, "Results"),
    (BottomPanelTabChoice::Messages, "Messages"),
    (BottomPanelTabChoice::Plan, "Plan"),
    (BottomPanelTabChoice::History, "History"),
    (BottomPanelTabChoice::Notices, "Notices"),
    (BottomPanelTabChoice::FindUsages, "Find Usages"),
];

/// The bottom panel.
pub(super) fn bottom_panel(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let active = app.bottom_panel_tab;
    let body = match active {
        BottomPanelTabChoice::Results => results_body(app),
        BottomPanelTabChoice::Messages => messages_body(app),
        BottomPanelTabChoice::Plan => plan::plan_panel(app),
        BottomPanelTabChoice::History => history_body(app),
        BottomPanelTabChoice::Notices => notices_body(app),
        BottomPanelTabChoice::Structure => structure::structure_panel(app),
        BottomPanelTabChoice::FindUsages => structure::find_usages_panel(app),
    };

    let body_band = rune::col()
        .key("bottom-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(p.inset);
    // The Results body owns its own scroll (a virtualised grid or a centred
    // message); every other tab is a plain list that scrolls here.
    let body_band = if active == BottomPanelTabChoice::Results {
        body_band.child(body)
    } else {
        body_band
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .child(body)
    };

    rune::col()
        .key("bottom-panel")
        .w_full()
        .h(app.panels.bottom_panel_height.max(112.0))
        .min_h(0.0)
        .fill(p.panel)
        .child(header(app, active))
        .child(body_band)
}

/// The 28pt tab header: tabs, divider, breadcrumb, then the icon-only actions.
fn header(app: &CellarApp, active: BottomPanelTabChoice) -> El {
    let p = &app.theme.palette;
    let mut tabs = row()
        .key("bottom-tabs")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(p.px(2.));
    for (tab, label) in PANEL_TABS {
        tabs = tabs.child(tab_button(app, tab, label, tab == active, p));
    }
    if active == BottomPanelTabChoice::Structure {
        tabs = tabs.child(tab_button(app, active, "Structure", true, p));
    }
    tabs = tabs
        .child(el().w(1.).h(p.px(18.)).mx(p.px(6.)).fill(p.border_divider))
        .child(breadcrumb(app, p));

    row()
        .key("bottom-panel-header")
        .w_full()
        .h(p.px(28.))
        .items_center()
        .pl(p.px(6.))
        .pr(p.px(4.))
        .fill(p.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(tabs)
        .child(
            row()
                .key("bottom-controls")
                .items_center()
                .gap(p.px(2.))
                .child(header_icon("bottom-export", &FILE_TEXT, false, p))
                .child(header_icon("bottom-expand", &EXPAND, false, p))
                .child(
                    header_icon("bottom-close", &CHEVRONS_DOWN, true, p).on_press(
                        |app: &mut CellarApp| {
                            app.panels.bottom_panel_open = false;
                        },
                    ),
                ),
        )
}

/// A 24pt square header action, muted until hovered; `enabled` false leaves it
/// visibly disabled at GPUI's 45% opacity.
fn header_icon(
    key: &'static str,
    glyph: &'static rune::Icon,
    enabled: bool,
    p: &CellarPalette,
) -> El {
    let button = row()
        .key(key)
        .size(p.px(24.), p.px(24.))
        .center()
        .radius(p.px(4.))
        .child(icon(glyph, p.px(15.)).color(p.fg_tertiary).a11y_hidden());
    if enabled {
        button.hover_fill(p.panel_raised)
    } else {
        button.opacity(0.45)
    }
}

/// One header tab: accent icon, label, and a count pill when it has one.
fn tab_button(
    app: &CellarApp,
    tab: BottomPanelTabChoice,
    label: &str,
    selected: bool,
    p: &CellarPalette,
) -> El {
    let mut item = row()
        .key(format!("bottom-tab-{}", tab.id()))
        .h(p.px(22.))
        .mt(p.px(3.))
        .px(p.px(8.))
        .center()
        .gap(p.px(6.))
        .radius(p.px(4.))
        .fill(if selected { p.panel_raised } else { p.panel })
        .hover_fill(p.panel_muted)
        .on_press(move |app: &mut CellarApp| app.reveal_bottom_panel(true, tab))
        .child(
            icon(tab_icon(tab), p.px(11.))
                .color(if selected { p.accent } else { p.fg_muted })
                .a11y_hidden(),
        )
        .child(
            text(label.to_owned())
                .font(TextStyle::new(
                    p.px(11.5),
                    if selected { 500. } else { 400. },
                ))
                .color(if selected { p.fg } else { p.fg_tertiary }),
        );
    if let Some(count) = tab_count(app, tab) {
        item = item.child(
            row()
                .h(p.px(15.))
                .min_w(p.px(15.))
                .px(p.px(3.))
                .center()
                .radius(p.px(8.))
                .fill(if selected { p.panel } else { p.panel_muted })
                .child(
                    text(count.to_string())
                        .font(TextStyle::new(p.px(10.5), 500.).mono())
                        .color(if selected { p.fg } else { p.fg_tertiary }),
                ),
        );
    }
    item
}

/// The active target: `database.schema.table · table rows shown above`.
fn breadcrumb(app: &CellarApp, p: &CellarPalette) -> El {
    let (target, detail) = match app.model.active_tab() {
        None => ("no active tab".to_owned(), String::new()),
        Some(tab) => match &tab.kind {
            cellar_app_core::model::TabKind::Table { target, .. } => (
                format!("{}.{}.{}", target.database, target.schema, target.table),
                "table rows shown above".to_owned(),
            ),
            cellar_app_core::model::TabKind::Query { .. } => {
                (tab.title.clone(), "query tab".to_owned())
            }
            cellar_app_core::model::TabKind::ErDiagram { target, .. } => (
                tab.title.clone(),
                format!("ER diagram · {}", target.database),
            ),
            cellar_app_core::model::TabKind::SchemaCompare { .. } => {
                (tab.title.clone(), "schema compare tab".to_owned())
            }
        },
    };
    let mut line = row()
        .key("bottom-breadcrumb")
        .min_w(0.0)
        .items_center()
        .gap(p.px(4.))
        .child(
            text(target)
                .font(TextStyle::new(p.px(10.5), 400.).mono())
                .color(p.fg_tertiary)
                .truncate(),
        );
    if !detail.is_empty() {
        line = line
            .child(
                text("·")
                    .font(TextStyle::new(p.px(10.5), 400.).mono())
                    .color(p.fg_muted),
            )
            .child(
                text(detail)
                    .font(TextStyle::new(p.px(10.5), 400.).mono())
                    .color(p.fg_muted)
                    .truncate(),
            );
    }
    line
}

fn tab_icon(tab: BottomPanelTabChoice) -> &'static rune::Icon {
    match tab {
        BottomPanelTabChoice::Results => &TABLE,
        BottomPanelTabChoice::Messages => &INFO,
        BottomPanelTabChoice::Plan => &TREE,
        BottomPanelTabChoice::History => &HISTORY,
        BottomPanelTabChoice::Notices => &TRIANGLE_ALERT,
        BottomPanelTabChoice::Structure => &TABLE,
        BottomPanelTabChoice::FindUsages => &SEARCH,
    }
}

/// Badge counts, matching the GPUI header: every tab but Plan shows its count.
fn tab_count(app: &CellarApp, tab: BottomPanelTabChoice) -> Option<usize> {
    let summary = app
        .active_tab_id()
        .and_then(|id| app.query_editor(id))
        .and_then(|editor| editor.result.summary.as_ref());
    match tab {
        BottomPanelTabChoice::Results => summary.map(|summary| summary.row_count as usize),
        BottomPanelTabChoice::Messages => {
            Some(app.bottom.messages.len() + usize::from(summary.is_some()))
        }
        BottomPanelTabChoice::Plan => None,
        BottomPanelTabChoice::History => Some(app.bottom.history.len()),
        BottomPanelTabChoice::Notices => {
            Some(app.bottom.notices.len() + summary.map_or(0, |summary| summary.notices.len()))
        }
        BottomPanelTabChoice::Structure => {
            structure::active_table(app).map(|(_, _, table, _)| table.columns.len())
        }
        BottomPanelTabChoice::FindUsages => app
            .bottom
            .find_usages
            .as_ref()
            .map(|state| state.results.len()),
    }
}
