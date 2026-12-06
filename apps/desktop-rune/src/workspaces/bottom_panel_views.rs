//! The Messages, Notices, and History tab bodies.
//!
//! Provenance: `bottom_panel_views.rs` — each tab keeps a compact header strip
//! of filters or search beside the scope, then bordered rows on the inset
//! background, with a centred empty state when there is nothing to show.

use cellar_app_core::domain::bottom_panel_helpers::{
    MessageFilter, format_notice_time, notice_counts, notice_filter, notice_severity_label,
    notice_text, panel_messages,
};
use cellar_core::query::NoticeSeverity;
use rune::{Color, El, TextStyle, el, icon, row, text};
use rune_kit::Kit;

use super::pill;
use super::view_state;
use crate::assets::{CHECK, INFO, TRIANGLE_ALERT};
use crate::state::CellarApp;
use crate::theme::CellarPalette;

// ---------------------------------------------------------------------------------------------
// Results
// ---------------------------------------------------------------------------------------------

/// The GPUI Results tab: the query's rows when the active tab produced a result
/// set, and a centred explanation for every other kind of tab.
pub(super) fn results_body(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let Some(tab) = app.model.active_tab() else {
        return bottom_empty(
            "No active tab",
            "Open a table from the sidebar to load rows, or open a SQL editor with + in the \
             tab bar and run a query to populate this panel.",
            p,
        );
    };
    match &tab.kind {
        cellar_app_core::model::TabKind::Table { target, .. } => bottom_empty(
            "Table rows are already shown",
            format!(
                "{}.{}.{} is a table-browsing tab. The Results grid is reserved for SQL query \
                 output — open a query tab and run a statement to use it.",
                target.database, target.schema, target.table
            ),
            p,
        ),
        cellar_app_core::model::TabKind::Query { .. } => query_results(app, tab.id, &tab.title, p),
        cellar_app_core::model::TabKind::SchemaCompare { .. } => bottom_empty(
            "Schema comparison",
            format!(
                "{} is a schema-compare tab. Its diff and generated migration are shown in the \
                 main pane above.",
                tab.title
            ),
            p,
        ),
        cellar_app_core::model::TabKind::ErDiagram { .. } => bottom_empty(
            "ER diagram",
            format!(
                "{} renders the foreign-key graph above. The Results grid is reserved for SQL \
                 query output.",
                tab.title
            ),
            p,
        ),
    }
}

/// A query tab's rows, or the note that explains why there are none yet.
fn query_results(app: &CellarApp, tab_id: u64, title: &str, p: &CellarPalette) -> El {
    let Some(editor) = app.query_editor(tab_id) else {
        return bottom_empty(
            "Run a query to see results",
            format!("{title} has not produced a result set yet."),
            p,
        );
    };
    let has_rows = !editor.result.columns.is_empty() || !editor.result.rows.is_empty();
    if has_rows {
        return rune::col()
            .key("results-grid")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(crate::grid::render_data_grid(app, &editor.result));
    }
    match editor
        .result
        .summary
        .as_ref()
        .and_then(|summary| summary.rows_affected)
    {
        Some(rows) => bottom_empty(
            format!(
                "Query OK — {} {} affected",
                cellar_app_core::domain::bottom_panel_helpers::format_number(rows),
                if rows == 1 { "row" } else { "rows" }
            ),
            String::new(),
            p,
        ),
        None => bottom_empty(
            "Run a query to see results",
            format!("{title} has not produced a result set yet."),
            p,
        ),
    }
}

/// GPUI's `bottom_empty`: a centred title over a quiet, width-bounded detail.
pub(super) fn bottom_empty(
    title: impl Into<String>,
    detail: impl Into<String>,
    p: &CellarPalette,
) -> El {
    let detail = detail.into();
    let mut empty = rune::col()
        .key("bottom-empty")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .justify_center()
        .gap(p.px(4.))
        .fill(p.inset)
        .child(
            text(title.into())
                .font(TextStyle::new(p.px(13.), 400.))
                .color(p.fg_secondary)
                .align(rune::Align::Center),
        );
    if !detail.is_empty() {
        empty = empty.child(
            text(detail)
                .w(p.px(360.))
                .font(TextStyle::new(p.px(11.5), 400.))
                .color(p.fg_muted)
                .align(rune::Align::Center)
                .wrap(),
        );
    }
    empty
}

/// Filter flags for the Messages tab, one per severity.
const FILTER_SUCCESS: &str = "bottom-messages-success";
const FILTER_WARNING: &str = "bottom-messages-warning";
const FILTER_ERROR: &str = "bottom-messages-error";
const FILTER_INFO: &str = "bottom-messages-info";

/// The severity the Messages tab is filtered to; `All` when nothing is set.
fn messages_filter() -> MessageFilter {
    for (flag, level) in [
        (FILTER_SUCCESS, MessageFilter::Success),
        (FILTER_WARNING, MessageFilter::Warning),
        (FILTER_ERROR, MessageFilter::Error),
        (FILTER_INFO, MessageFilter::Info),
    ] {
        if view_state::flag(flag) {
            return level;
        }
    }
    MessageFilter::All
}

fn set_messages_filter(level: MessageFilter) {
    for flag in [FILTER_SUCCESS, FILTER_WARNING, FILTER_ERROR, FILTER_INFO] {
        view_state::set_flag(flag, false);
    }
    let flag = match level {
        MessageFilter::Success => Some(FILTER_SUCCESS),
        MessageFilter::Warning => Some(FILTER_WARNING),
        MessageFilter::Error => Some(FILTER_ERROR),
        MessageFilter::Info => Some(FILTER_INFO),
        MessageFilter::All => None,
    };
    if let Some(flag) = flag {
        view_state::set_flag(flag, true);
    }
}

/// One message line, assembled before filtering.
struct MessageLine {
    time: String,
    level: MessageFilter,
    source: String,
    body: String,
    metrics: String,
}

// ---------------------------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------------------------

pub(super) fn messages_body(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let summary = app
        .active_tab_id()
        .and_then(|id| app.query_editor(id))
        .and_then(|editor| editor.result.summary.clone());
    let error = app
        .active_tab_id()
        .and_then(|id| app.query_editor(id))
        .and_then(|editor| editor.error_message.clone());
    let mut lines = Vec::<MessageLine>::new();

    if let Some(error) = error {
        lines.push(MessageLine {
            time: "—".into(),
            level: MessageFilter::Error,
            source: "execution".into(),
            body: error,
            metrics: "-".into(),
        });
    }
    if let Some(summary) = &summary {
        let query = app
            .active_tab_id()
            .and_then(|id| app.model.tabs().iter().find(|tab| tab.id == id))
            .is_some_and(|tab| matches!(tab.kind, cellar_app_core::model::TabKind::Query { .. }));
        for message in panel_messages(summary, query, 10_000u64) {
            lines.push(MessageLine {
                time: message.time,
                level: message.level,
                source: message.source.to_owned(),
                body: message.text,
                metrics: message.metrics,
            });
        }
    }
    for message in app.bottom.messages.iter().rev().take(200) {
        lines.push(MessageLine {
            time: "—".into(),
            level: MessageFilter::Info,
            source: "client".into(),
            body: message.clone(),
            metrics: "-".into(),
        });
    }
    if lines.is_empty() {
        return bottom_empty(
            "No execution messages",
            "Run or refresh the active tab to populate status, warnings, and errors.",
            p,
        );
    }

    let selected = messages_filter();
    let count = |level: MessageFilter| {
        lines
            .iter()
            .filter(|line| level == MessageFilter::All || line.level == level)
            .count()
    };
    let mut filters = row()
        .key("messages-filters")
        .w_full()
        .items_center()
        .gap(p.px(4.))
        .px(p.px(8.))
        .py(p.px(5.))
        .fill(p.panel)
        .border(1.0, p.border_divider);
    for level in [
        MessageFilter::All,
        MessageFilter::Success,
        MessageFilter::Warning,
        MessageFilter::Error,
        MessageFilter::Info,
    ] {
        filters = filters.child(
            filter_chip(
                format!("messages-filter-{}", level.label()),
                level.label(),
                count(level),
                selected == level,
                p,
            )
            .on_press(move |_app: &mut CellarApp| set_messages_filter(level)),
        );
    }
    filters = filters.child(el().grow(1.0)).child(
        text(format!("{} total", lines.len()))
            .font(TextStyle::new(p.px(10.5), 400.).mono())
            .color(p.fg_muted),
    );

    let visible = lines
        .into_iter()
        .filter(|line| selected == MessageFilter::All || line.level == selected)
        .collect::<Vec<_>>();
    if visible.is_empty() {
        return rune::col()
            .key("messages-body")
            .w_full()
            .child(filters)
            .child(bottom_empty(
                "No matching messages",
                "Adjust the severity filter to inspect the current execution feedback.",
                p,
            ));
    }

    let mut list = rune::col()
        .key("messages-list")
        .w_full()
        .child(message_header(p));
    for line in visible {
        list = list.child(message_row(&line, p));
    }
    rune::col()
        .key("messages-body")
        .w_full()
        .child(filters)
        .child(list)
}

fn message_header(p: &CellarPalette) -> El {
    let mut header = row()
        .key("messages-header")
        .w_full()
        .h(p.px(20.))
        .items_center()
        .gap(p.px(8.))
        .px(p.px(8.))
        .fill(p.panel_muted)
        .border(1.0, p.border_divider);
    for (label, width) in [
        ("time", Some(58.0)),
        ("severity", Some(84.0)),
        ("source", Some(84.0)),
        ("message", None),
        ("metrics", Some(96.0)),
    ] {
        let label = text(label)
            .font(TextStyle::new(p.px(10.), 600.))
            .color(p.fg_muted);
        let cell = match width {
            Some(width) => row().w(p.px(width)).items_center().child(label),
            None => row().grow(1.0).min_w(0.0).items_center().child(label),
        };
        header = header.child(cell);
    }
    header
}

fn message_row(line: &MessageLine, p: &CellarPalette) -> El {
    row()
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .px(p.px(8.))
        .py(p.px(3.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_divider)
        .hover_fill(p.panel_muted)
        .child(
            row().w(p.px(58.)).items_center().child(
                text(line.time.clone())
                    .font(TextStyle::new(p.px(10.5), 400.).mono())
                    .color(p.fg_muted),
            ),
        )
        .child(
            row()
                .w(p.px(84.))
                .items_center()
                .gap(p.px(4.))
                .child(
                    icon(level_icon(line.level), p.px(10.))
                        .color(level_color(line.level, p))
                        .a11y_hidden(),
                )
                .child(
                    text(line.level.label())
                        .font(TextStyle::new(p.px(10.), 500.))
                        .color(level_color(line.level, p)),
                ),
        )
        .child(
            row().w(p.px(84.)).items_center().child(
                text(line.source.clone())
                    .font(TextStyle::new(p.px(10.), 400.).mono())
                    .color(p.fg_muted),
            ),
        )
        .child(
            row().grow(1.0).min_w(0.0).items_center().child(
                text(line.body.clone())
                    .font(TextStyle::new(p.px(11.), 400.).mono())
                    .color(if line.level == MessageFilter::Error {
                        p.prod
                    } else {
                        p.fg_secondary
                    }),
            ),
        )
        .child(
            row().w(p.px(96.)).items_center().child(
                text(line.metrics.clone())
                    .font(TextStyle::new(p.px(10.), 400.).mono())
                    .color(p.fg_muted),
            ),
        )
}

fn level_icon(level: MessageFilter) -> &'static rune::Icon {
    match level {
        MessageFilter::Success => &CHECK,
        MessageFilter::Warning | MessageFilter::Error => &TRIANGLE_ALERT,
        MessageFilter::Info | MessageFilter::All => &INFO,
    }
}

fn level_color(level: MessageFilter, p: &CellarPalette) -> Color {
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

pub(super) fn notices_body(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let summary_notices = app
        .active_tab_id()
        .and_then(|id| app.query_editor(id))
        .and_then(|editor| editor.result.summary.as_ref())
        .map(|summary| summary.notices.clone())
        .unwrap_or_default();
    let engine = app
        .active_tab_id()
        .and_then(|id| app.query_context(id))
        .map(|(_, _, engine, _)| engine);

    if app.bottom.notices.is_empty() && summary_notices.is_empty() {
        let mut body = rune::col()
            .key("notices-body")
            .w_full()
            .child(notices_header(app, engine, 0, p));
        body = body.child(bottom_empty(
            "No database notices",
            "Postgres NOTICE/RAISE output and engine-equivalent messages land here after a run.",
            p,
        ));
        return body;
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
        .px(p.px(8.))
        .py(p.px(5.))
        .fill(p.panel)
        .border(1.0, p.border_divider);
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

    let mut rows = rune::col();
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

    rune::col()
        .key("notices-body")
        .w_full()
        .child(notices_header(app, engine, total, p))
        .child(filters)
        .child(rows)
}

/// The notices strip: what scope these notices belong to, and the engine.
fn notices_header(
    app: &CellarApp,
    engine: Option<cellar_core::driver::Engine>,
    total: usize,
    p: &CellarPalette,
) -> El {
    let scope = app.model.active_tab().map_or_else(
        || "no active query tab".to_owned(),
        |tab| {
            let connection = app
                .model
                .active_connection()
                .map_or_else(String::new, |config| format!("{} / ", config.name));
            format!("{connection}{}", tab.title)
        },
    );
    let mut header = row()
        .key("notices-header")
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .px(p.px(8.))
        .py(p.px(5.))
        .fill(p.panel)
        .border(1.0, p.border_divider)
        .child(
            text("Database notices")
                .font(TextStyle::new(p.px(11.), 500.))
                .color(p.fg_secondary),
        )
        .child(
            text(scope)
                .font(TextStyle::new(p.px(10.5), 400.).mono())
                .color(p.fg_muted),
        );
    if let Some(engine) = engine {
        header = header.child(pill(
            super::dialect_label(engine),
            p.fg_muted,
            p.panel_muted,
            p,
        ));
    }
    header.child(el().grow(1.0)).child(
        text(format!("{total} retained"))
            .font(TextStyle::new(p.px(10.), 400.).mono())
            .color(p.fg_muted),
    )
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
        .px(p.px(8.))
        .py(p.px(3.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_divider)
        .hover_fill(p.panel_muted)
        .child(
            text(format_notice_time(timestamp))
                .font(TextStyle::new(p.px(10.5), 400.).mono())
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
        .child(el().grow(1.0))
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

fn severity_color(severity: &NoticeSeverity, p: &CellarPalette) -> Color {
    match notice_filter(severity) {
        MessageFilter::Error => p.prod,
        MessageFilter::Warning => p.warn,
        MessageFilter::Success => p.insert,
        MessageFilter::Info | MessageFilter::All => p.accent,
    }
}

/// A filter pill with a count, as both the Messages and Notices strips use.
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
        .fill(if active {
            p.accent_soft
        } else {
            p.panel_raised
        })
        .hover_fill(p.panel_muted)
        .child(
            text(label)
                .font(TextStyle::new(p.px(10.5), 500.))
                .color(if active { p.fg } else { p.fg_tertiary }),
        )
        .child(
            text(count.to_string())
                .font(TextStyle::new(p.px(10.), 500.).mono())
                .color(if active { p.accent } else { p.fg_muted }),
        )
}

// ---------------------------------------------------------------------------------------------
// Shared empty state
// ---------------------------------------------------------------------------------------------

/// A centred icon, title, and detail, as every empty tab shows.
pub(super) fn empty_state(
    glyph: &'static rune::Icon,
    title: impl Into<String>,
    detail: impl Into<String>,
    p: &CellarPalette,
    k: &Kit,
) -> El {
    rune::col()
        .key("bottom-empty")
        .w_full()
        .items_center()
        .justify_center()
        .grow(1.0)
        .py(p.px(20.))
        .gap(p.px(4.))
        .child(icon(glyph, p.px(18.)).color(p.fg_muted).a11y_hidden())
        .child(
            text(title.into())
                .font(TextStyle::new(p.px(12.), 500.))
                .color(p.fg_secondary)
                .align(rune::Align::Center),
        )
        .child(
            text(detail.into())
                .w(p.px(420.))
                .font(k.ty.ui)
                .color(p.fg_muted)
                .align(rune::Align::Center)
                .wrap(),
        )
}
