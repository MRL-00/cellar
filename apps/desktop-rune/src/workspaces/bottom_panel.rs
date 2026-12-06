//! The bottom panel: tab header plus messages, notices, history, plan,
//! structure, and find-usages bodies.

use cellar_app_core::domain::bottom_panel_helpers::{
    MessageFilter, format_duration, format_history_time, format_notice_time, notice_counts,
    notice_filter, notice_severity_label, notice_text, panel_messages,
};
use cellar_core::query::NoticeSeverity;
use rune::{El, TextStyle, el, icon, row, text};

use super::{action_tx, hairline, open_sql_in_query, pill, plan, structure};
use crate::assets::{CHEVRONS_DOWN, COPY, HISTORY, INFO, SEARCH, TABLE, TREE, TRIANGLE_ALERT};
use crate::state::{BottomPanelTabChoice, CellarApp};
use crate::theme::CellarPalette;
use crate::widgets;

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
                .padding(p.px(8.))
                .fill(if active == BottomPanelTabChoice::Plan {
                    p.panel
                } else {
                    p.inset
                })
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

/// The 28pt tab header: tabs, count badges, meta, clear, and close.
fn header(app: &CellarApp, active: BottomPanelTabChoice) -> El {
    let p = &app.theme.palette;
    let mut tabs = row()
        .key("bottom-tabs")
        .grow(1.0)
        .min_w(0.0)
        .h(p.px(28.))
        .items_center()
        .gap(p.px(2.))
        .pl(p.px(6.));
    for tab in PANEL_TABS {
        let selected = tab == active;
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
                    .fill(p.panel_muted)
                    .child(
                        text(count.to_string())
                            .font(TextStyle::new(p.px(9.5), 500.).mono())
                            .color(if selected { p.fg } else { p.fg_tertiary }),
                    ),
            );
        }
        tabs = tabs.child(item);
    }
    tabs = tabs
        .child(el().w(1.).h(p.px(16.)).mx(p.px(6.)).fill(p.border_divider))
        .child(
            text(header_meta(app))
                .font(TextStyle::new(p.px(10.), 400.).mono())
                .color(p.fg_muted),
        );

    let mut controls = row()
        .key("bottom-controls")
        .h(p.px(28.))
        .items_center()
        .gap(p.px(2.))
        .pr(p.px(4.))
        .fill(p.panel);
    if let Some(clear_target) = clear_action(active) {
        controls = controls.child(action_tx(
            row()
                .key("bottom-clear")
                .h(p.px(22.))
                .px(p.px(6.))
                .center()
                .radius(p.px(4.))
                .hover_fill(p.panel_raised)
                .child(
                    text("Clear")
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.fg_muted),
                ),
            true,
            move |app: &mut CellarApp, _tx| clear(app, clear_target),
        ));
    }
    controls = controls.child(
        row()
            .key("bottom-close")
            .size(p.px(24.), p.px(22.))
            .center()
            .radius(p.px(4.))
            .hover_fill(p.panel_raised)
            .on_press(|app: &mut CellarApp| {
                app.panels.bottom_panel_open = false;
            })
            .child(
                icon(&CHEVRONS_DOWN, p.px(14.))
                    .color(p.fg_tertiary)
                    .a11y_hidden(),
            ),
    );

    row()
        .w_full()
        .items_center()
        .fill(p.panel)
        .child(tabs)
        .child(controls)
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

/// Badge counts, matching the GPUI header: only tabs with content show one.
fn tab_count(app: &CellarApp, tab: BottomPanelTabChoice) -> Option<usize> {
    match tab {
        BottomPanelTabChoice::Messages | BottomPanelTabChoice::Results => {
            let summary = app
                .active_tab_id()
                .and_then(|id| app.query_editor(id))
                .and_then(|editor| editor.result.summary.as_ref());
            Some(app.bottom.messages.len() + usize::from(summary.is_some()))
        }
        BottomPanelTabChoice::Notices => Some(app.bottom.notices.len()),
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

fn header_meta(app: &CellarApp) -> String {
    match app.model.active_tab() {
        None => "no active tab".into(),
        Some(tab) => match &tab.kind {
            cellar_app_core::model::TabKind::Query { .. } => format!("{} · query", tab.title),
            cellar_app_core::model::TabKind::Table { target, .. } => {
                format!("{}.{}.{}", target.database, target.schema, target.table)
            }
            cellar_app_core::model::TabKind::ErDiagram { target, .. } => {
                format!("{} · ER diagram", target.database)
            }
            cellar_app_core::model::TabKind::SchemaCompare { .. } => {
                format!("{} · schema compare", tab.title)
            }
        },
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

fn clear(app: &mut CellarApp, tab: BottomPanelTabChoice) {
    match tab {
        BottomPanelTabChoice::Messages => app.bottom.messages.clear(),
        BottomPanelTabChoice::Notices => app.bottom.notices.clear(),
        BottomPanelTabChoice::History => app.bottom.history.clear(),
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------------------------

fn messages_body(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let summary = app
        .active_tab_id()
        .and_then(|id| app.query_editor(id))
        .and_then(|editor| editor.result.summary.clone());
    let error = app
        .active_tab_id()
        .and_then(|id| app.query_editor(id))
        .and_then(|editor| editor.error_message.clone());
    let mut rows = rune::col().key("messages-list").w_full().gap(p.px(1.));

    if let Some(error) = error {
        rows = rows.child(message_row(
            "—",
            MessageFilter::Error,
            "execution",
            &error,
            "-",
            p,
        ));
    }
    if let Some(summary) = &summary {
        let query = app
            .active_tab_id()
            .and_then(|id| app.model.tabs().iter().find(|tab| tab.id == id))
            .is_some_and(|tab| matches!(tab.kind, cellar_app_core::model::TabKind::Query { .. }));
        for message in panel_messages(summary, query, 10_000u64) {
            rows = rows.child(message_row(
                &message.time,
                message.level,
                message.source,
                &message.text,
                &message.metrics,
                p,
            ));
        }
    }
    if app.bottom.messages.is_empty() && summary.is_none() {
        return empty_state(
            "No execution messages",
            "Run or refresh the active tab to populate status, warnings, and errors.",
            p,
            k,
        );
    }
    for message in app.bottom.messages.iter().rev().take(200) {
        rows = rows.child(message_row(
            "—",
            MessageFilter::Info,
            "client",
            message,
            "-",
            p,
        ));
    }
    rows
}

fn message_row(
    time: &str,
    level: MessageFilter,
    source: &str,
    text_value: &str,
    metrics: &str,
    p: &CellarPalette,
) -> El {
    row()
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .px(p.px(4.))
        .py(p.px(2.))
        .radius(p.px(3.))
        .hover_fill(p.panel_muted)
        .child(
            text(time.to_owned())
                .font(TextStyle::new(p.px(10.), 400.).mono())
                .color(p.fg_muted),
        )
        .child(
            row()
                .w(p.px(58.))
                .items_center()
                .gap(p.px(4.))
                .child(
                    icon(
                        match level {
                            MessageFilter::Success => &crate::assets::CHECK,
                            MessageFilter::Warning => &TRIANGLE_ALERT,
                            MessageFilter::Error => &TRIANGLE_ALERT,
                            MessageFilter::Info | MessageFilter::All => &INFO,
                        },
                        p.px(10.),
                    )
                    .color(level_color(level, p))
                    .a11y_hidden(),
                )
                .child(
                    text(level.label())
                        .font(TextStyle::new(p.px(9.5), 500.))
                        .color(level_color(level, p)),
                ),
        )
        .child(
            text(source.to_owned())
                .font(TextStyle::new(p.px(9.5), 400.).mono())
                .color(p.fg_muted),
        )
        .child(
            text(text_value.to_owned())
                .font(TextStyle::new(p.px(11.), 400.).mono())
                .color(if level == MessageFilter::Error {
                    p.prod
                } else {
                    p.fg_secondary
                }),
        )
        .child(el().grow(1.0))
        .child(
            text(metrics.to_owned())
                .font(TextStyle::new(p.px(10.), 400.).mono())
                .color(p.fg_muted),
        )
}

fn level_color(level: MessageFilter, p: &CellarPalette) -> rune::Color {
    match level {
        MessageFilter::Success => p.insert,
        MessageFilter::Warning => p.warn,
        MessageFilter::Error => p.prod,
        MessageFilter::Info | MessageFilter::All => p.accent,
    }
}

// ---------------------------------------------------------------------------------------------
// Notices
// ---------------------------------------------------------------------------------------------

fn notices_body(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let summary_notices = app
        .active_tab_id()
        .and_then(|id| app.query_editor(id))
        .and_then(|editor| editor.result.summary.as_ref())
        .map(|summary| summary.notices.clone())
        .unwrap_or_default();
    if app.bottom.notices.is_empty() && summary_notices.is_empty() {
        return empty_state(
            "No notices",
            "Database notices arrive with query results. Connect and run a statement.",
            p,
            k,
        );
    }
    let counts = if summary_notices.is_empty() {
        let severities = app
            .bottom
            .notices
            .iter()
            .map(|notice| notice.severity.clone())
            .collect::<Vec<_>>();
        notice_counts_from(&severities)
    } else {
        notice_counts(&summary_notices)
    };
    let total = app.bottom.notices.len() + summary_notices.len();
    let mut filters = row()
        .key("notice-filters")
        .w_full()
        .items_center()
        .gap(p.px(4.))
        .pb(p.px(4.));
    let all_active = app.bottom.severity_filter == MessageFilter::All;
    filters = filters.child(
        filter_chip("notices-all", "All", total, all_active, p).on_press(|app: &mut CellarApp| {
            app.bottom.severity_filter = MessageFilter::All;
        }),
    );
    for (severity, count) in counts {
        let filter = notice_filter(&severity);
        filters = filters.child(
            filter_chip(
                format!("notices-{}", notice_severity_label(&severity)),
                notice_severity_label(&severity),
                count,
                !all_active && app.bottom.severity_filter == filter,
                p,
            )
            .on_press(move |app: &mut CellarApp| {
                app.bottom.severity_filter = filter;
            }),
        );
    }
    let mut rows = rune::col()
        .key("notices-list")
        .w_full()
        .gap(p.px(1.))
        .child(filters);
    for notice in summary_notices.iter().rev().take(200) {
        if app.bottom.severity_filter != MessageFilter::All
            && notice_filter(&notice.severity) != app.bottom.severity_filter
        {
            continue;
        }
        rows = rows.child(notice_row(
            &notice.timestamp,
            &notice.severity,
            &notice_text(notice),
            true,
            p,
        ));
    }
    for notice in app.bottom.notices.iter().rev().take(200) {
        if app.bottom.severity_filter != MessageFilter::All
            && notice_filter(&notice.severity) != app.bottom.severity_filter
        {
            continue;
        }
        rows = rows.child(notice_row(
            &notice.timestamp,
            &notice.severity,
            &notice.message,
            notice.retained,
            p,
        ));
    }
    rows
}

/// One notice line: local time, severity pill, message, and retention note.
fn notice_row(
    timestamp: &str,
    severity: &NoticeSeverity,
    message: &str,
    retained: bool,
    p: &CellarPalette,
) -> El {
    row()
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .px(p.px(4.))
        .py(p.px(2.))
        .radius(p.px(3.))
        .hover_fill(p.panel_muted)
        .child(
            text(format_notice_time(timestamp))
                .font(TextStyle::new(p.px(10.), 400.).mono())
                .color(p.fg_muted),
        )
        .child(pill(
            notice_severity_label(severity),
            severity_color(severity, p),
            p.panel_muted,
            p,
        ))
        .child(
            text(message.to_owned())
                .font(TextStyle::new(p.px(11.), 400.).mono())
                .color(p.fg_secondary),
        )
        .children((!retained).then(|| {
            text("not retained")
                .font(TextStyle::new(p.px(9.5), 400.))
                .color(p.fg_disabled)
        }))
}

fn notice_counts_from(severities: &[NoticeSeverity]) -> Vec<(NoticeSeverity, usize)> {
    let mut out = Vec::new();
    for severity in [
        NoticeSeverity::Panic,
        NoticeSeverity::Fatal,
        NoticeSeverity::Error,
        NoticeSeverity::Warning,
        NoticeSeverity::Notice,
        NoticeSeverity::Info,
        NoticeSeverity::Log,
        NoticeSeverity::Debug,
        NoticeSeverity::Unknown,
    ] {
        let count = severities.iter().filter(|item| **item == severity).count();
        if count > 0 {
            out.push((severity, count));
        }
        if out.len() == 4 {
            break;
        }
    }
    out
}

fn filter_chip(
    key: impl Into<String>,
    label: impl Into<String>,
    count: usize,
    active: bool,
    p: &CellarPalette,
) -> El {
    row()
        .key(key)
        .h(p.px(20.))
        .px(p.px(7.))
        .center()
        .gap(p.px(4.))
        .radius(p.px(10.))
        .border(1.0, if active { p.accent } else { p.border })
        .fill(if active { p.accent_soft } else { p.panel })
        .hover_fill(p.panel_muted)
        .child(
            text(label)
                .font(TextStyle::new(p.px(10.5), 500.))
                .color(if active { p.fg } else { p.fg_tertiary }),
        )
        .child(
            text(count.to_string())
                .font(TextStyle::new(p.px(9.5), 500.).mono())
                .color(p.fg_muted),
        )
}

fn severity_color(severity: &NoticeSeverity, p: &CellarPalette) -> rune::Color {
    match notice_filter(severity) {
        MessageFilter::Error => p.prod,
        MessageFilter::Warning => p.warn,
        MessageFilter::Success => p.insert,
        MessageFilter::Info | MessageFilter::All => p.accent,
    }
}

// ---------------------------------------------------------------------------------------------
// History
// ---------------------------------------------------------------------------------------------

fn history_body(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    if let Some(error) = &app.bottom.history_error {
        return text(error.clone()).font(k.ty.mono).color(p.prod).wrap();
    }
    let search = app.bottom.history_filter.text.to_ascii_lowercase();
    let rows = row()
        .key("history-filter")
        .w_full()
        .items_center()
        .gap(p.px(6.))
        .pb(p.px(4.))
        .child(icon(&SEARCH, p.px(11.)).color(p.fg_muted).a11y_hidden())
        .child(
            widgets::compact_input(&app.bottom.history_filter, "Search history", p)
                .on_edit(|app: &mut CellarApp| &mut app.bottom.history_filter)
                .build(k)
                .key("history-filter-input")
                .w(p.px(260.)),
        )
        .child(
            text(format!("{} entries", app.bottom.history.len()))
                .font(TextStyle::new(p.px(10.), 400.))
                .color(p.fg_muted),
        )
        .children(app.bottom.history_loading.then(|| {
            text("loading…")
                .font(TextStyle::new(p.px(10.), 400.))
                .color(p.accent)
        }));
    if app.bottom.history.is_empty() {
        return rows.child(empty_state(
            "No history yet",
            "Every executed statement lands here, with its duration and outcome.",
            p,
            k,
        ));
    }
    let mut list = rune::col()
        .key("history-list")
        .w_full()
        .gap(p.px(1.))
        .child(rows);
    for entry in app.bottom.history.iter().take(200) {
        if !search.is_empty()
            && !entry.sql.to_ascii_lowercase().contains(&search)
            && !entry.connection.to_ascii_lowercase().contains(&search)
        {
            continue;
        }
        let sql = entry.sql.clone();
        list = list.child(
            row()
                .key(format!("history-{}", entry.id))
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(4.))
                .py(p.px(3.))
                .radius(p.px(3.))
                .hover_fill(p.panel_muted)
                .on_press(move |app: &mut CellarApp| {
                    open_sql_in_query(app, sql.clone());
                })
                .child(
                    text(format_history_time(entry.created_at))
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(p.fg_muted),
                )
                .child(
                    text(format_duration(entry.duration_ms))
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(if entry.success { p.insert } else { p.prod }),
                )
                .child(
                    text(entry.connection.clone())
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(p.fg_tertiary),
                )
                .child(
                    text(first_preview(&entry.sql))
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(if entry.success {
                            p.fg_secondary
                        } else {
                            p.prod
                        }),
                )
                .child(el().grow(1.0))
                .children(entry.row_count.map(|rows| {
                    text(format!("{rows} rows"))
                        .font(TextStyle::new(p.px(9.5), 400.).mono())
                        .color(p.fg_muted)
                }))
                .child(action_tx(
                    row()
                        .size(p.px(18.), p.px(18.))
                        .center()
                        .radius(p.px(3.))
                        .hover_fill(p.panel_raised)
                        .child(icon(&COPY, p.px(10.)).color(p.fg_muted).a11y_hidden()),
                    true,
                    {
                        let sql = entry.sql.clone();
                        move |_app: &mut CellarApp, tx| tx.copy(sql.clone())
                    },
                )),
        );
    }
    list
}

fn first_preview(sql: &str) -> String {
    let line = sql
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("—");
    if line.chars().count() > 96 {
        format!("{}…", line.chars().take(95).collect::<String>())
    } else {
        line.to_owned()
    }
}

fn empty_state(
    title: &'static str,
    detail: &'static str,
    p: &CellarPalette,
    k: &rune_kit::Kit,
) -> El {
    rune::col()
        .key("bottom-empty")
        .w_full()
        .items_center()
        .py(p.px(16.))
        .gap(p.px(4.))
        .child(
            text(title)
                .font(TextStyle::new(p.px(12.), 500.))
                .color(p.fg_secondary),
        )
        .child(
            text(detail)
                .w(p.px(420.))
                .font(k.ty.ui)
                .color(p.fg_muted)
                .align(rune::Align::Center)
                .wrap(),
        )
}
