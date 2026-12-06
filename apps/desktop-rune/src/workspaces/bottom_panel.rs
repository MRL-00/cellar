//! The bottom panel: its 28pt tab header and the dispatch to each tab body.
//!
//! Header provenance: `bottom_panel_header.rs` — tabs carry an accent icon and
//! a count pill, the active tab sits on `panel_raised`, and the active target's
//! breadcrumb follows the tabs before the Clear and Collapse controls.

use rune::{El, TextStyle, el, icon, row, text};

use super::bottom_panel_history::history_body;
use super::bottom_panel_views::{messages_body, notices_body};
use super::{action, hairline, plan, structure};
use crate::assets::{CHEVRONS_DOWN, HISTORY, INFO, SEARCH, TABLE, TREE, TRIANGLE_ALERT};
use crate::state::{BottomPanelTabChoice, CellarApp};
use crate::theme::CellarPalette;

/// The six tabs the Rune port shows, in header order. `Results` shares the
/// Messages tab: query rows render inline in the query workspace, so the panel
/// lands on messages once a statement finishes.
const PANEL_TABS: [BottomPanelTabChoice; 6] = [
    BottomPanelTabChoice::Messages,
    BottomPanelTabChoice::Notices,
    BottomPanelTabChoice::History,
    BottomPanelTabChoice::Plan,
    BottomPanelTabChoice::Structure,
    BottomPanelTabChoice::FindUsages,
];

/// The bottom panel.
pub(super) fn bottom_panel(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let active = header_tab(app);
    let body = match active {
        BottomPanelTabChoice::Notices => notices_body(app),
        BottomPanelTabChoice::History => history_body(app),
        BottomPanelTabChoice::Plan => plan::plan_panel(app),
        BottomPanelTabChoice::Structure => structure::structure_panel(app),
        BottomPanelTabChoice::FindUsages => structure::find_usages_panel(app),
        BottomPanelTabChoice::Messages | BottomPanelTabChoice::Results => messages_body(app),
    };

    rune::col()
        .key("bottom-panel")
        .w_full()
        .h(app.panels.bottom_panel_height.max(112.0))
        .min_h(0.0)
        .fill(p.panel)
        .child(header(app, active))
        .child(hairline(p))
        .child(
            rune::col()
                .key("bottom-body")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .fill(p.inset)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
}

/// The tab the header highlights; `Results` is folded into Messages.
fn header_tab(app: &CellarApp) -> BottomPanelTabChoice {
    match app.bottom_panel_tab {
        BottomPanelTabChoice::Results => BottomPanelTabChoice::Messages,
        other => other,
    }
}

/// The 28pt tab header: tabs, count pills, breadcrumb, clear, and collapse.
fn header(app: &CellarApp, active: BottomPanelTabChoice) -> El {
    let p = &app.theme.palette;
    let mut tabs = row()
        .key("bottom-tabs")
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(p.px(2.));
    for tab in PANEL_TABS {
        tabs = tabs.child(tab_button(app, tab, tab == active, p));
    }
    tabs = tabs
        .child(el().w(1.).h(p.px(16.)).mx(p.px(6.)).fill(p.border_divider))
        .child(breadcrumb(app, p));

    let mut controls = row()
        .key("bottom-controls")
        .items_center()
        .gap(p.px(2.))
        .pl(p.px(6.));
    if let Some(clear_target) = clear_action(active) {
        let enabled = clear_count(app, clear_target) > 0;
        controls = controls.child(action(
            row()
                .key("bottom-clear")
                .h(p.px(20.))
                .px(p.px(6.))
                .center()
                .radius(p.px(4.))
                .border(1.0, p.border)
                .hover_fill(p.panel_muted)
                .child(
                    text("Clear")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_secondary),
                ),
            enabled,
            move |app: &mut CellarApp| clear(app, clear_target),
        ));
    }
    controls = controls.child(
        row()
            .key("bottom-close")
            .h(p.px(22.))
            .px(p.px(6.))
            .center()
            .gap(p.px(4.))
            .radius(p.px(4.))
            .hover_fill(p.panel_raised)
            .on_press(|app: &mut CellarApp| {
                app.panels.bottom_panel_open = false;
            })
            .child(
                icon(&CHEVRONS_DOWN, p.px(13.))
                    .color(p.fg_tertiary)
                    .a11y_hidden(),
            )
            .child(
                text("Collapse")
                    .font(TextStyle::new(p.px(10.5), 400.))
                    .color(p.fg_tertiary),
            ),
    );

    row()
        .key("bottom-panel-header")
        .w_full()
        .h(p.px(28.))
        .items_center()
        .pl(p.px(6.))
        .pr(p.px(4.))
        .fill(p.panel)
        .border(1.0, p.border_divider)
        .child(tabs)
        .child(controls)
}

/// One header tab: accent icon, label, and a count pill when it has one.
fn tab_button(app: &CellarApp, tab: BottomPanelTabChoice, selected: bool, p: &CellarPalette) -> El {
    let mut item = row()
        .key(format!("bottom-tab-{}", tab.id()))
        .h(p.px(22.))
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
            text(tab.label())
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
                        .font(TextStyle::new(p.px(10.), 500.).mono())
                        .color(if selected { p.fg } else { p.fg_tertiary }),
                ),
        );
    }
    item
}

/// The active target: `database.schema.table · what the panel is showing`.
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
                .color(p.fg_tertiary),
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
                    .color(p.fg_muted),
            );
    }
    line
}

fn tab_icon(tab: BottomPanelTabChoice) -> &'static rune::Icon {
    match tab {
        BottomPanelTabChoice::Messages | BottomPanelTabChoice::Results => &INFO,
        BottomPanelTabChoice::Notices => &TRIANGLE_ALERT,
        BottomPanelTabChoice::History => &HISTORY,
        BottomPanelTabChoice::Plan => &TREE,
        BottomPanelTabChoice::Structure => &TABLE,
        BottomPanelTabChoice::FindUsages => &SEARCH,
    }
}

/// Badge counts, matching the GPUI header: every tab shows its count.
fn tab_count(app: &CellarApp, tab: BottomPanelTabChoice) -> Option<usize> {
    match tab {
        BottomPanelTabChoice::Messages | BottomPanelTabChoice::Results => {
            let summary = app
                .active_tab_id()
                .and_then(|id| app.query_editor(id))
                .and_then(|editor| editor.result.summary.as_ref());
            Some(app.bottom.messages.len() + usize::from(summary.is_some()))
        }
        BottomPanelTabChoice::Notices => {
            let summary_notices = app
                .active_tab_id()
                .and_then(|id| app.query_editor(id))
                .and_then(|editor| editor.result.summary.as_ref())
                .map_or(0, |summary| summary.notices.len());
            Some(app.bottom.notices.len() + summary_notices)
        }
        BottomPanelTabChoice::History => Some(app.bottom.history.len()),
        BottomPanelTabChoice::Plan => app.bottom.active_plan.as_ref().map(|_| 1),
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

fn clear_action(tab: BottomPanelTabChoice) -> Option<BottomPanelTabChoice> {
    match tab {
        BottomPanelTabChoice::Messages
        | BottomPanelTabChoice::Notices
        | BottomPanelTabChoice::History => Some(tab),
        _ => None,
    }
}

/// How much Clear would remove, so an empty tab shows it disabled.
fn clear_count(app: &CellarApp, tab: BottomPanelTabChoice) -> usize {
    match tab {
        BottomPanelTabChoice::Messages => app.bottom.messages.len(),
        BottomPanelTabChoice::Notices => app.bottom.notices.len(),
        BottomPanelTabChoice::History => app.bottom.history.len(),
        _ => 0,
    }
}

fn clear(app: &mut CellarApp, tab: BottomPanelTabChoice) {
    match tab {
        BottomPanelTabChoice::Messages => app.bottom.messages.clear(),
        BottomPanelTabChoice::Notices => app.bottom.notices.clear(),
        BottomPanelTabChoice::History => app.bottom.history.clear(),
        _ => {}
    }
}
