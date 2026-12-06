//! The 22 point status bar: connection identity, engine and driver, SSL, query
//! metrics, and the pending-edits badge.

use cellar_app_core::domain::status_helpers as status;
use cellar_app_core::model::{QueryState, TabKind};
use rune::{El, TextStyle, el, icon, row, text};

use crate::STATUS_BAR_HEIGHT;
use crate::assets::{CHECK, LOCK};
use crate::state::CellarApp;
use crate::theme::CellarPalette;
use crate::widgets;

pub fn render(app: &CellarApp, p: &CellarPalette) -> El {
    let active_tab = app.model.active_tab();
    let config = status::active_connection(active_tab, app.model.connections());
    let connected = config
        .is_some_and(|config| status::is_connected(Some(app.model.connection_state(&config.id))));

    let mut left = row()
        .items_center()
        .gap(p.px(12.))
        .child(
            row()
                .size(p.px(10.), p.px(10.))
                .center()
                .radius(p.px(5.))
                .fill(if connected {
                    p.insert.alpha(0.18)
                } else {
                    rune::Color::TRANSPARENT
                })
                .child(
                    el().size(p.px(6.), p.px(6.))
                        .radius(p.px(3.))
                        .fill(if connected { p.insert } else { p.fg_disabled })
                        .label("connection state"),
                ),
        )
        .child(
            text(connection_label(
                active_tab.is_some(),
                config.map(|c| c.name.as_str()),
            ))
            .font(TextStyle::new(p.px(11.5), 400.))
            .color(p.fg_secondary),
        );

    if let Some(config) = config {
        let engine_color =
            rune::color::hex(cellar_app_core::theme_tokens::engine_color(config.engine))
                .unwrap_or(p.fg_secondary);
        left = left.child(muted_dot(p)).child(
            text(status::engine_label(config))
                .font(TextStyle::new(p.px(10.5), 600.))
                .color(engine_color),
        );
        if let Some(info) = app.driver_infos.get(&config.id) {
            left = left.child(muted_dot(p)).child(
                text(status::short_driver_version(&info.version))
                    .font(TextStyle::new(p.px(11.), 400.).mono())
                    .color(p.fg_muted),
            );
        }
        left = left.child(muted_dot(p)).child(
            text(status::session_label(config))
                .font(TextStyle::new(p.px(11.), 400.).mono())
                .color(p.fg_muted),
        );
        if let Some(badge) = status::ssl_badge(config) {
            left = left.child(
                row()
                    .items_center()
                    .gap(p.px(4.))
                    .child(icon(&LOCK, p.px(10.)).color(p.fg_muted).a11y_hidden())
                    .child(
                        text(badge)
                            .font(TextStyle::new(p.px(11.), 400.))
                            .color(p.fg_muted),
                    ),
            );
        }
        if config.env_tag == Some(cellar_core::driver::EnvTag::Prod) {
            left = left.child(widgets::prod_badge(p));
        }
    }

    let pending = pending_edits(app);

    let mut right = row()
        .items_center()
        .gap(p.px(12.))
        .child(metrics(app, active_tab, p))
        .child(
            text(status::encoding_label())
                .font(TextStyle::new(p.px(11.), 400.).mono())
                .color(p.fg_tertiary),
        );
    if pending > 0 {
        let label = format!("{pending} pending");
        right = right.child(
            row()
                .key("status-pending-edits")
                .h(p.px(18.))
                .px(p.px(6.))
                .center()
                .gap(p.px(4.))
                .radius(p.px(3.))
                .fill(p.update_soft)
                .border(1.0, p.warn.alpha(0.35))
                .cursor(rune::Cursor::Pointer)
                .help("Review and commit pending edits")
                .on_press(|app: &mut CellarApp| app.review_pending_changes())
                .child(
                    text(label)
                        .font(TextStyle::new(p.px(11.), 500.))
                        .color(p.warn),
                ),
        );
    }

    let tabs = app.model.tabs().len();
    if tabs > 0 {
        right = right.child(
            text(format!("{tabs} {}", if tabs == 1 { "tab" } else { "tabs" }))
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        );
    }
    row()
        .key("status-bar")
        .w_full()
        .h(STATUS_BAR_HEIGHT)
        .items_center()
        .justify_between()
        .px(p.px(10.))
        .fill(p.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(left)
        .child(right)
}

fn muted_dot(p: &CellarPalette) -> El {
    text("·")
        .font(TextStyle::new(p.px(11.), 400.))
        .color(p.fg_muted)
        .a11y_hidden()
}

fn connection_label(has_tab: bool, name: Option<&str>) -> String {
    match (has_tab, name) {
        (_, Some(name)) => name.to_owned(),
        (true, None) => "no connection".into(),
        (false, None) => "Disconnected".into(),
    }
}

fn metrics(
    app: &CellarApp,
    tab: Option<&cellar_app_core::model::WorkspaceTab>,
    p: &CellarPalette,
) -> El {
    let Some(tab) = tab else {
        return placeholder_metrics(p);
    };
    match &tab.kind {
        TabKind::Query { state, .. } => match state {
            QueryState::Complete {
                rows_received,
                duration_ms,
            } => metric_row(
                status::query_metrics_label(Some((*rows_received, false, *duration_ms))),
                p,
                true,
            ),
            QueryState::Running { rows_received } => {
                metric_row(format!("{rows_received} rows · running"), p, false)
            }
            QueryState::Error(_) => metric_row(status::query_metrics_label(None), p, false),
            QueryState::Editing => placeholder_metrics(p),
        },
        TabKind::Table { .. } => {
            let summary = app
                .table_grid(tab.id)
                .and_then(|grid| grid.summary.as_ref());
            match summary {
                Some(summary) => metric_row(
                    status::query_metrics_label(Some((
                        summary.row_count,
                        summary.truncated,
                        summary.duration_ms,
                    ))),
                    p,
                    true,
                ),
                None => match app.table_grid(tab.id) {
                    Some(grid) if !grid.rows.is_empty() => {
                        metric_row(format!("{} rows", grid.rows.len()), p, false)
                    }
                    _ => placeholder_metrics(p),
                },
            }
        }
        _ => placeholder_metrics(p),
    }
}

fn metric_row(label: String, p: &CellarPalette, done: bool) -> El {
    let mut item = row().h(p.px(18.)).items_center().gap(p.px(5.));
    if done {
        item = item.child(icon(&CHECK, p.px(10.)).color(p.accent).a11y_hidden());
    }
    item.child(
        text(label)
            .font(TextStyle::new(p.px(11.), 400.).mono())
            .color(if done { p.fg_secondary } else { p.fg_muted }),
    )
}

fn placeholder_metrics(p: &CellarPalette) -> El {
    text(status::query_metrics_label(None))
        .font(TextStyle::new(p.px(11.), 400.).mono())
        .color(p.fg_muted)
}

fn pending_edits(app: &CellarApp) -> usize {
    app.active_tab_id()
        .and_then(|id| app.table_grid(id))
        .and_then(|grid| grid.grid.as_ref())
        .map_or(0, |grid| grid.pending_count())
}

/// The SQL dialect an engine speaks, for generated statements.
pub fn dialect_for(engine: cellar_core::driver::Engine) -> cellar_sql::Dialect {
    match engine.family() {
        cellar_core::driver::Engine::MySql => cellar_sql::Dialect::MySql,
        cellar_core::driver::Engine::Sqlite => cellar_sql::Dialect::Sqlite,
        cellar_core::driver::Engine::Mssql => cellar_sql::Dialect::Mssql,
        _ => cellar_sql::Dialect::Postgres,
    }
}
