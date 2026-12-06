//! The non-table workspaces and the side panels.
//!
//! Module map:
//!
//! - [`query`] — the SQL editor workspace, its results pane, and its banners.
//! - [`query_completion`] — the caret-anchored SQL completion popover.
//! - [`query_format`] — the keyword-preserving SQL formatter.
//! - [`bottom_panel`] — the six-tab bottom panel and its list views.
//! - [`plan`] — the interactive execution-plan tree.
//! - [`structure`] — table structure, DDL preview, and find usages.
//! - [`ai_panel`] — the assistant drawer, markdown transcript, and SQL cards.
//! - [`er_diagram`] — the pan/zoom ER canvas with Bézier foreign keys.
//! - [`schema_compare`] — the split diff tree and migration preview.
//!
//! Every workspace here is a pure function of [`CellarApp`]; retained widget
//! state (carets, table state, text edits) lives in `crate::state`.

mod ai_context_view;
mod ai_panel;
mod ai_transcript;
mod bottom_panel;
mod bottom_panel_history;
mod bottom_panel_views;
mod er_diagram;
mod plan;
mod query;
mod query_completion;
mod query_format;
mod query_toolbar;
mod schema_compare;
mod structure;
mod view_state;

#[cfg(test)]
mod tests;

use rune::{Align, Color, Cx, El, Icon, TextStyle, col, el, icon, row, text};
use rune_kit::Kit;

use crate::state::workspace_ui::tab_key;
use crate::state::{CellarApp, workspace_ui::QueryEditorState};
use crate::theme::CellarPalette;

/// A query tab: SQL editor, parameters, and results.
pub fn render_query_workspace(
    app: &CellarApp,
    tab_id: &str,
    cx: &mut Cx<CellarApp>,
    layer: &mut Vec<El>,
) -> El {
    query::query_workspace(app, tab_id, cx, layer)
}

/// An ER diagram tab: pan/zoom canvas with draggable table cards.
pub fn render_er_diagram(app: &CellarApp, tab_id: &str) -> El {
    er_diagram::er_diagram(app, tab_id)
}

/// A schema comparison tab: diff tree beside the generated migration.
pub fn render_schema_compare(app: &CellarApp, tab_id: &str) -> El {
    schema_compare::schema_compare(app, tab_id)
}

/// The bottom panel: messages, notices, history, plan, structure, usages.
pub fn render_bottom_panel(app: &CellarApp) -> El {
    bottom_panel::bottom_panel(app)
}

/// The right-hand AI chat drawer.
pub fn render_ai_panel(app: &CellarApp) -> El {
    ai_panel::ai_panel(app)
}

// ---------------------------------------------------------------------------------------------
// Shared workspace furniture
// ---------------------------------------------------------------------------------------------

/// A centred title/message card, used before a workspace has data.
fn placeholder(title: &str, message: &str, p: &CellarPalette, k: &Kit) -> El {
    col()
        .key("workspace-placeholder")
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(p.px(6.))
        .fill(p.bg)
        .child(
            text(title.to_owned())
                .font(TextStyle::new(p.px(13.), 600.))
                .color(p.fg_secondary)
                .align(Align::Center),
        )
        .child(
            text(message.to_owned())
                .font(k.ty.ui)
                .color(p.fg_muted)
                .align(Align::Center)
                .wrap(),
        )
}

/// A shortcut hint chip, as the query toolbar and AI strip show them.
fn keycap(label: impl Into<String>, primary: bool, p: &CellarPalette) -> El {
    row()
        .h(p.px(16.))
        .min_w(p.px(16.))
        .px(p.px(4.))
        .center()
        .radius(p.px(3.))
        .fill(if primary {
            Color::BLACK.alpha(0.18)
        } else {
            p.panel_raised
        })
        .child(
            text(label)
                .font(TextStyle::new(p.px(10.5), 400.).mono())
                .color(p.fg_secondary),
        )
}

/// A compact text button: the shape Run/Run all/Cancel share.
fn text_button(key: impl Into<String>, label: impl Into<String>, p: &CellarPalette) -> El {
    row()
        .key(key)
        .h(p.px(22.))
        .px(p.px(7.))
        .center()
        .gap(p.px(5.))
        .radius(p.px(4.))
        .hover_fill(p.menu_hover)
        .child(
            text(label)
                .font(TextStyle::new(p.px(11.5), 400.))
                .color(p.fg_secondary),
        )
}

/// A 22pt square icon button; callers attach `.on_press`/`.on_press_tx`.
fn icon_action(key: impl Into<String>, glyph: &'static Icon, p: &CellarPalette) -> El {
    row()
        .key(key)
        .size(p.px(22.), p.px(22.))
        .center()
        .radius(p.px(4.))
        .hover_fill(p.panel_raised)
        .child(icon(glyph, p.px(12.)).color(p.fg_muted).a11y_hidden())
}

/// Attach a press handler only when the action is available.
fn action(element: El, enabled: bool, run: impl Fn(&mut CellarApp) + 'static) -> El {
    if enabled {
        element.on_press(run)
    } else {
        element.opacity(0.45)
    }
}

/// [`action`] for handlers that need the transaction (clipboard, focus).
fn action_tx(
    element: El,
    enabled: bool,
    run: impl Fn(&mut CellarApp, &mut rune::Tx) + 'static,
) -> El {
    if enabled {
        element.on_press_tx(run)
    } else {
        element.opacity(0.45)
    }
}

/// A bordered status pill used for toolbars and headers.
fn pill(label: impl Into<String>, fg: Color, bg: Color, p: &CellarPalette) -> El {
    row()
        .h(p.px(18.))
        .px(p.px(6.))
        .center()
        .radius(p.px(4.))
        .fill(bg)
        .child(text(label).font(TextStyle::new(p.px(10.5), 500.)).color(fg))
}

/// The first non-blank line of `sql`, trimmed to a toolbar-sized preview.
fn first_line(sql: &str) -> String {
    let line = sql
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("—")
        .trim();
    if line.chars().count() > 80 {
        format!("{}…", line.chars().take(79).collect::<String>())
    } else {
        line.to_owned()
    }
}

/// The SQL dialect name a connection's engine speaks.
fn dialect_label(engine: cellar_core::driver::Engine) -> &'static str {
    match engine {
        cellar_core::driver::Engine::Postgres => "PostgreSQL",
        cellar_core::driver::Engine::MySql => "MySQL",
        cellar_core::driver::Engine::Sqlite => "SQLite",
        cellar_core::driver::Engine::Mssql => "SQL Server",
        cellar_core::driver::Engine::Azure => "Azure SQL",
        cellar_core::driver::Engine::Firestore => "Firestore",
        cellar_core::driver::Engine::Convex => "Convex",
        cellar_core::driver::Engine::Cosmos => "Cosmos DB",
        cellar_core::driver::Engine::Supabase => "Supabase",
        cellar_core::driver::Engine::Neon => "Neon",
        cellar_core::driver::Engine::PlanetScale => "PlanetScale",
    }
}

/// The engine's brand dot colour, matching the sidebar and status bar.
fn engine_color(engine: cellar_core::driver::Engine) -> Option<Color> {
    let hex = match engine {
        cellar_core::driver::Engine::Postgres => "#4f8ff7",
        cellar_core::driver::Engine::MySql => "#f6a44a",
        cellar_core::driver::Engine::Mssql => "#d97a5a",
        cellar_core::driver::Engine::Azure => "#5bb8e0",
        cellar_core::driver::Engine::Sqlite => "#a78bfa",
        cellar_core::driver::Engine::Firestore => "#f4c542",
        cellar_core::driver::Engine::Convex => "#f25c4d",
        cellar_core::driver::Engine::Cosmos => "#6b5ce7",
        cellar_core::driver::Engine::Supabase => "#3ecf8e",
        cellar_core::driver::Engine::Neon => "#00e599",
        cellar_core::driver::Engine::PlanetScale => "#c8ccd4",
    };
    rune::color::hex(hex)
}

/// The query target a workspace tab would open SQL against.
fn query_target(app: &CellarApp) -> Option<cellar_app_core::model::QueryTarget> {
    use cellar_app_core::model::{QueryTarget, TabKind};
    let tab = app.model.active_tab()?;
    match &tab.kind {
        TabKind::Query { target, .. } => Some(target.clone()),
        TabKind::Table { target, .. } => Some(QueryTarget {
            connection_id: target.connection_id.clone(),
            database: target.database.clone(),
        }),
        TabKind::ErDiagram { target, .. } => Some(QueryTarget {
            connection_id: target.connection_id.clone(),
            database: target.database.clone(),
        }),
        TabKind::SchemaCompare { config, .. } => {
            let (connection_id, database) = match &config.source {
                cellar_app_core::model::SchemaCompareSource::Live {
                    connection_id,
                    database,
                    ..
                } => (connection_id.clone(), database.clone()),
                cellar_app_core::model::SchemaCompareSource::Snapshot { .. } => {
                    match &config.target {
                        cellar_app_core::model::SchemaCompareSource::Live {
                            connection_id,
                            database,
                            ..
                        } => (connection_id.clone(), database.clone()),
                        cellar_app_core::model::SchemaCompareSource::Snapshot { .. } => {
                            return None;
                        }
                    }
                }
            };
            Some(QueryTarget {
                connection_id,
                database,
            })
        }
    }
}

/// Open `sql` in the active query tab when there is one, else in a new tab.
///
/// Used by "Open in Query" actions across the AI drawer, find usages, and the
/// schema comparison preview. Returns the tab the SQL landed in.
fn open_sql_in_query(app: &mut CellarApp, sql: impl Into<String>) -> Option<u64> {
    let sql = sql.into();
    let active_query = app.model.active_tab().and_then(|tab| {
        matches!(tab.kind, cellar_app_core::model::TabKind::Query { .. }).then_some(tab.id)
    });
    let tab_id = match active_query {
        Some(id) => id,
        None => {
            let target = query_target(app).or_else(|| {
                app.model
                    .connections()
                    .iter()
                    .find(|config| app.model.connection_state(&config.id).is_ready())
                    .or_else(|| app.model.connections().first())
                    .map(|config| cellar_app_core::model::QueryTarget {
                        connection_id: config.id.clone(),
                        database: config.database.clone(),
                    })
            })?;
            app.model.new_query(target)
        }
    };
    let editor = app
        .query_editors
        .entry(tab_key(tab_id))
        .or_insert_with(|| QueryEditorState::new(""));
    editor.sql.replace_text(sql.trim_end().to_owned() + "\n");
    editor.sql.set_caret(editor.sql.text.len());
    app.model.select_tab(tab_id);
    Some(tab_id)
}

/// Replace the SQL of one query tab, without touching other tabs.
fn set_query_sql(app: &mut CellarApp, tab_id: u64, sql: impl Into<String>) {
    let editor = app.query_editor_mut(tab_id);
    editor.sql.replace_text(sql.into());
    editor.sql.set_caret(editor.sql.text.len());
    editor.clear_diagnostics();
    editor.completions.clear();
    editor.completion_open = false;
}

/// A tiny horizontal rule used inside panels that have no divider helper.
fn hairline(p: &CellarPalette) -> El {
    el().w_full().h(1.).fill(p.border_divider).a11y_hidden()
}
