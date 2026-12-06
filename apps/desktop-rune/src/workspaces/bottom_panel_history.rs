//! The History tab: the scoped search strip and one bordered row per record.
//!
//! Provenance: `bottom_panel_views.rs`'s history panel — a search field and the
//! tab scope above rows that carry outcome, duration, row count, time, and the
//! statement, each with Copy and Reuse actions.

use cellar_app_core::domain::bottom_panel_helpers::{format_duration, format_history_time};
use rune::{El, TextStyle, el, icon, row, text};

use super::bottom_panel_views::empty_state;
use super::{action_tx, open_sql_in_query, pill};
use crate::assets::{COPY, EDIT, HISTORY, SEARCH};
use crate::state::CellarApp;
use crate::widgets;

// ---------------------------------------------------------------------------------------------
// History
// ---------------------------------------------------------------------------------------------

pub(super) fn history_body(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let scope = app.model.active_tab().map_or_else(
        || "no active tab".into(),
        |tab| match &tab.kind {
            cellar_app_core::model::TabKind::Table { target, .. } => {
                format!("{}.{}.{}", target.database, target.schema, target.table)
            }
            _ => tab.title.clone(),
        },
    );
    let strip = row()
        .key("history-strip")
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .px(p.px(8.))
        .py(p.px(5.))
        .fill(p.panel)
        .border(1.0, p.border_divider)
        .child(
            row()
                .h(p.px(22.))
                .w(p.px(240.))
                .items_center()
                .gap(p.px(4.))
                .px(p.px(6.))
                .radius(p.px(4.))
                .border(1.0, p.border)
                .fill(p.panel_raised)
                .child(icon(&SEARCH, p.px(11.)).color(p.fg_muted).a11y_hidden())
                .child(
                    widgets::compact_input(&app.bottom.history_filter, "Search history", p)
                        .on_edit(|app: &mut CellarApp| &mut app.bottom.history_filter)
                        .build(k)
                        .key("history-filter-input")
                        .grow(1.0),
                ),
        )
        .child(
            text(scope)
                .font(TextStyle::new(p.px(10.5), 400.).mono())
                .color(p.fg_muted),
        )
        .child(el().grow(1.0))
        .child(
            text(format!("{} entries", app.bottom.history.len()))
                .font(TextStyle::new(p.px(10.5), 400.).mono())
                .color(p.fg_muted),
        )
        .children(app.bottom.history_loading.then(|| {
            text("loading…")
                .font(TextStyle::new(p.px(10.), 400.))
                .color(p.accent)
        }));

    if let Some(error) = &app.bottom.history_error {
        return rune::col()
            .key("history-body")
            .w_full()
            .child(strip)
            .child(empty_state(&HISTORY, "History unavailable", error, p, k));
    }
    let search = app.bottom.history_filter.text.to_ascii_lowercase();
    let entries = app
        .bottom
        .history
        .iter()
        .take(200)
        .filter(|entry| {
            search.is_empty()
                || entry.sql.to_ascii_lowercase().contains(&search)
                || entry.connection.to_ascii_lowercase().contains(&search)
        })
        .collect::<Vec<_>>();
    if entries.is_empty() {
        return rune::col()
            .key("history-body")
            .w_full()
            .child(strip)
            .child(empty_state(
                &HISTORY,
                if search.is_empty() {
                    "No history yet"
                } else {
                    "No matching queries"
                },
                "Every executed statement lands here, with its duration and outcome.",
                p,
                k,
            ));
    }
    let mut list = rune::col().key("history-list").w_full();
    for entry in entries {
        let sql = entry.sql.clone();
        let reuse = entry.sql.clone();
        let reuse_sql = entry.sql.clone();
        let rows = entry
            .row_count
            .map_or_else(|| "no rows".to_owned(), |rows| format!("{rows} rows"));
        list = list.child(
            row()
                .key(format!("history-{}", entry.id))
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(8.))
                .py(p.px(4.))
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border_divider)
                .hover_fill(p.panel_muted)
                .on_press(move |app: &mut CellarApp| {
                    open_sql_in_query(app, sql.clone());
                })
                .child(row().w(p.px(52.)).items_center().child(pill(
                    if entry.success { "ok" } else { "error" },
                    if entry.success { p.insert } else { p.prod },
                    if entry.success {
                        p.insert_soft
                    } else {
                        p.delete_soft
                    },
                    p,
                )))
                .child(
                    row().w(p.px(64.)).items_center().child(
                        text(format_duration(entry.duration_ms))
                            .font(TextStyle::new(p.px(10.5), 400.).mono())
                            .color(p.fg_secondary),
                    ),
                )
                .child(
                    row().w(p.px(72.)).items_center().child(
                        text(rows)
                            .font(TextStyle::new(p.px(10.5), 400.).mono())
                            .color(p.fg_muted),
                    ),
                )
                .child(
                    row().w(p.px(84.)).items_center().child(
                        text(format_history_time(entry.created_at))
                            .font(TextStyle::new(p.px(10.5), 400.).mono())
                            .color(p.fg_muted),
                    ),
                )
                .child(
                    row().grow(1.0).min_w(0.0).items_center().child(
                        text(first_preview(&entry.sql))
                            .font(TextStyle::new(p.px(11.), 400.).mono())
                            .color(if entry.success {
                                p.fg_secondary
                            } else {
                                p.prod
                            }),
                    ),
                )
                .child(row().w(p.px(72.)).items_center().child(pill(
                    entry.connection.clone(),
                    p.fg_muted,
                    p.panel_muted,
                    p,
                )))
                .child(action_tx(
                    row()
                        .key("history-copy")
                        .size(p.px(20.), p.px(20.))
                        .center()
                        .radius(p.px(3.))
                        .hover_fill(p.panel_raised)
                        .child(icon(&COPY, p.px(10.)).color(p.fg_muted).a11y_hidden()),
                    true,
                    move |_app: &mut CellarApp, tx| tx.copy(reuse.clone()),
                ))
                .child(
                    row()
                        .key("history-reuse")
                        .size(p.px(20.), p.px(20.))
                        .center()
                        .radius(p.px(3.))
                        .hover_fill(p.panel_raised)
                        .on_press(move |app: &mut CellarApp| {
                            open_sql_in_query(app, reuse_sql.clone());
                        })
                        .child(icon(&EDIT, p.px(10.)).color(p.fg_muted).a11y_hidden()),
                ),
        );
    }
    rune::col()
        .key("history-body")
        .w_full()
        .child(strip)
        .child(list)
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
