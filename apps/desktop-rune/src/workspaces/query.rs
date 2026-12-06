//! The SQL query workspace.
//!
//! Toolbar, multi-line Rune code editor with live completion, the destructive /
//! PROD acknowledgement banner, the parameter bar, and the results pane.

use cellar_app_core::domain::query_control::required_confirmations;
use cellar_core::driver::Engine;
use rune::{El, Key, TextStyle, el, icon, row, text};
use rune_kit::{CodeEditor, Kit};

use super::{
    dialect_label, hairline, keycap, pill, placeholder, query_completion, query_toolbar, view_state,
};
use crate::assets::{BOT, CHEVRON_DOWN, CHEVRON_RIGHT, TABLE, TRIANGLE_ALERT};
use crate::state::CellarApp;
use crate::state::workspace_ui::{QueryEditorState, tab_key};
use crate::theme::CellarPalette;
use crate::widgets;
use cellar_app_core::model::TabKind;

/// Set while the parameter strip is collapsed, so it opens by default.
const PARAMETERS_FLAG: &str = "query-parameters-collapsed";

/// Whether the parameter strip is expanded, for the header chevron.
pub fn parameters_expanded() -> bool {
    !view_state::flag(PARAMETERS_FLAG)
}

/// Toggle the parameter strip.
pub fn toggle_parameters() {
    view_state::toggle_flag(PARAMETERS_FLAG);
}

/// Whether the Templates dropdown is showing.
pub fn templates_open() -> bool {
    query_toolbar::templates_open()
}

/// Close the Templates dropdown after a pick or an Escape.
pub fn close_templates() {
    query_toolbar::close_templates();
}

/// The workspace root: toolbar, editor, banners, parameters, and results.
pub(super) fn query_workspace(
    app: &CellarApp,
    tab_id: &str,
    cx: &mut rune::Cx<CellarApp>,
    layer: &mut Vec<El>,
) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let Some(editor) = app.query_editors.get(tab_id) else {
        return placeholder("Query", "This query tab has not initialised", p, k);
    };
    let numeric_id = tab_id.parse::<u64>().unwrap_or(0);
    let view = QueryView {
        app,
        tab_id: numeric_id,
        editor,
        p,
    };

    query_completion::popover(app, numeric_id, cx, p, k, layer);

    rune::col()
        .key("query-workspace")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .fill(p.bg)
        .on_key_preview(move |app: &mut CellarApp, ev: &rune::KeyEvent, _tx| {
            if query_completion::handle_key(app, numeric_id, ev) {
                return true;
            }
            if ev.key == Key::Escape && templates_open() {
                close_templates();
                return true;
            }
            false
        })
        .child(query_toolbar::toolbar(&view, k))
        .children(query_toolbar::database_menu(&view, k))
        .child(hairline(p))
        .children(view.diagnostic_banner(k))
        .children(view.confirm_banner())
        .children(view.parameter_bar(k))
        .child(view.editor_pane(k))
        .child(hairline(p))
        .child(view.results_header())
        .child(view.results_pane())
}

/// Read-only view over one query tab, so each section helper takes one argument.
pub(super) struct QueryView<'a> {
    pub(super) app: &'a CellarApp,
    pub(super) tab_id: u64,
    pub(super) editor: &'a QueryEditorState,
    pub(super) p: &'a CellarPalette,
}

impl QueryView<'_> {
    pub(super) fn target(&self) -> Option<&cellar_app_core::model::QueryTarget> {
        let tab = self
            .app
            .model
            .tabs()
            .iter()
            .find(|tab| tab.id == self.tab_id)?;
        match &tab.kind {
            TabKind::Query { target, .. } => Some(target),
            _ => None,
        }
    }

    pub(super) fn engine(&self) -> Engine {
        self.target()
            .and_then(|target| self.app.connection(&target.connection_id))
            .map_or(Engine::Postgres, |config| config.engine)
    }

    pub(super) fn production(&self) -> bool {
        self.target()
            .is_some_and(|target| self.app.is_production(&target.connection_id))
    }

    pub(super) fn running(&self) -> bool {
        self.editor.running
    }

    pub(super) fn sql(&self) -> &str {
        &self.editor.sql.text
    }

    /// The statement the caret sits in, which Run executes.
    pub(super) fn current_statement(&self) -> String {
        cellar_sql::statement_at_offset(self.sql(), self.editor.sql.focus)
            .map(|statement| statement.text.to_owned())
            .unwrap_or_else(|| self.sql().to_owned())
    }

    pub(super) fn destructive(&self) -> Option<&'static str> {
        cellar_sql::destructive_reason(&self.current_statement(), self.engine())
    }

    pub(super) fn confirm_required(&self) -> u8 {
        required_confirmations(self.production(), self.destructive().is_some())
    }

    pub(super) fn run_label(&self) -> &'static str {
        if self.running() {
            "Running…"
        } else if self.editor.confirm_count > 0 {
            if self.production() && self.confirm_required() > 1 && self.editor.confirm_count > 1 {
                "Confirm on PROD"
            } else {
                "Confirm run"
            }
        } else {
            "Run"
        }
    }

    pub(super) fn summary_text(&self) -> String {
        match &self.editor.result.summary {
            Some(summary) => format!(
                "{} rows · {} ms{}",
                summary.row_count,
                summary.duration_ms,
                if summary.truncated {
                    " · truncated"
                } else {
                    ""
                }
            ),
            None if self.running() => "Running…".into(),
            None => "Not run yet".into(),
        }
    }

    fn diagnostic_banner(&self, k: &Kit) -> Option<El> {
        let message = self.editor.error_message.as_ref()?;
        let p = self.p;
        let id = self.tab_id;
        let fallback_line = self.editor.error_line.unwrap_or(1);
        let (line, column) = error_position(message).unwrap_or((fallback_line, 1));
        Some(
            row()
                .key("query-error")
                .w_full()
                .px(p.px(8.))
                .py(p.px(4.))
                .gap(p.px(6.))
                .items_center()
                .fill(p.delete_soft)
                .child(icon(&TRIANGLE_ALERT, p.px(12.)).color(p.prod).a11y_hidden())
                .child(text(message.clone()).font(k.ty.mono).color(p.prod).wrap())
                .child(el().grow(1.0))
                .child(
                    text(format!("line {line}, column {column}"))
                        .font(TextStyle::new(p.px(10.5), 500.).mono())
                        .color(p.prod),
                )
                .child(
                    row()
                        .key("query-error-dismiss")
                        .h(p.px(18.))
                        .px(p.px(5.))
                        .center()
                        .radius(p.px(3.))
                        .hover_fill(p.menu_hover)
                        .on_press(move |app: &mut CellarApp| {
                            app.query_editor_mut(id).clear_diagnostics();
                        })
                        .child(
                            text("Dismiss")
                                .font(TextStyle::new(p.px(10.5), 500.))
                                .color(p.fg_secondary),
                        ),
                ),
        )
    }

    fn confirm_banner(&self) -> Option<El> {
        let required = self.editor.confirm_required.max(self.confirm_required());
        if self.editor.confirm_count == 0 || required == 0 {
            return None;
        }
        let p = self.p;
        let id = self.tab_id;
        let reason = self
            .editor
            .confirm_reason
            .clone()
            .or_else(|| self.destructive().map(str::to_owned))
            .unwrap_or_else(|| "execution on the PROD connection".into());
        let done = self.editor.confirm_count.min(required);
        Some(
            row()
                .key("query-confirm")
                .w_full()
                .px(p.px(8.))
                .py(p.px(4.))
                .gap(p.px(6.))
                .items_center()
                .fill(p.warn_soft)
                .border(1.0, p.warn)
                .child(icon(&TRIANGLE_ALERT, p.px(12.)).color(p.warn).a11y_hidden())
                .child(
                    text(format!(
                        "Confirm {reason} before execution — acknowledgement {done} of {required}"
                    ))
                    .font(TextStyle::new(p.px(11.5), 500.))
                    .color(p.fg)
                    .wrap(),
                )
                .child(el().grow(1.0))
                .child(
                    row()
                        .key("query-confirm-run")
                        .h(p.px(20.))
                        .px(p.px(7.))
                        .center()
                        .radius(p.px(4.))
                        .fill(p.prod)
                        .on_press(move |app: &mut CellarApp| app.spawn_run_query(id))
                        .child(
                            text(if done + 1 >= required {
                                "Confirm & run"
                            } else {
                                "Acknowledge"
                            })
                            .font(TextStyle::new(p.px(11.), 500.))
                            .color(p.accent_fg),
                        ),
                )
                .child(
                    row()
                        .key("query-confirm-cancel")
                        .h(p.px(20.))
                        .px(p.px(6.))
                        .center()
                        .radius(p.px(4.))
                        .hover_fill(p.menu_hover)
                        .on_press(move |app: &mut CellarApp| {
                            let editor = app.query_editor_mut(id);
                            editor.confirm_sql = None;
                            editor.confirm_count = 0;
                            editor.confirm_required = 0;
                            editor.confirm_reason = None;
                            editor.clear_diagnostics();
                        })
                        .child(
                            text("Cancel")
                                .font(TextStyle::new(p.px(11.), 400.))
                                .color(p.fg_secondary),
                        ),
                ),
        )
    }

    fn parameter_bar(&self, k: &Kit) -> Option<El> {
        if self.editor.parameters.is_empty() {
            return None;
        }
        let p = self.p;
        let id = self.tab_id;
        let open = parameters_expanded();
        let count = self.editor.parameters.len();
        let mut header = row()
            .key("query-parameters-header")
            .h(p.px(24.))
            .items_center()
            .gap(p.px(6.))
            .px(p.px(8.))
            .fill(p.panel_muted)
            .border(1.0, p.border_divider)
            .hover_fill(p.menu_hover)
            .on_press(|_app: &mut CellarApp| toggle_parameters())
            .child(
                icon(if open { &CHEVRON_DOWN } else { &CHEVRON_RIGHT }, p.px(10.))
                    .color(p.fg_muted)
                    .a11y_hidden(),
            )
            .child(
                text(format!(
                    "Parameters · {count} placeholder{}",
                    if count == 1 { "" } else { "s" }
                ))
                .font(TextStyle::new(p.px(11.), 500.))
                .color(p.fg_secondary),
            )
            .child(el().grow(1.0))
            .children(self.editor.parameter_error.as_ref().map(|error| {
                text(error.clone())
                    .font(TextStyle::new(p.px(10.5), 400.))
                    .color(p.prod)
            }));
        if let Some(target) = self.target() {
            header = header.child(
                text(format!(
                    "{} · {}",
                    target.database,
                    dialect_label(self.engine())
                ))
                .font(TextStyle::new(p.px(10.5), 400.).mono())
                .color(p.fg_muted),
            );
        }
        let mut strip = rune::col()
            .key("query-parameters")
            .w_full()
            .fill(p.panel)
            .border(1.0, p.border_divider)
            .child(header);
        if open {
            let mut inputs = row()
                .w_full()
                .items_center()
                .flex_wrap()
                .gap(p.px(8.))
                .px(p.px(8.))
                .py(p.px(4.));
            for index in 0..self.editor.parameters.len() {
                let Some(parameter) = self.editor.parameters.get(index) else {
                    continue;
                };
                inputs = inputs.child(
                    rune::col()
                        .gap(p.px(2.))
                        .child(
                            row()
                                .gap(p.px(4.))
                                .items_center()
                                .child(
                                    text(parameter.placeholder.clone())
                                        .font(TextStyle::new(p.px(11.), 600.).mono())
                                        .color(p.fg),
                                )
                                .child(pill(parameter.kind.label(), p.fg_muted, p.panel_muted, p))
                                .children(parameter.column_hint.as_ref().map(|hint| {
                                    text(hint.clone())
                                        .font(TextStyle::new(p.px(10.), 400.).mono())
                                        .color(p.fg_muted)
                                })),
                        )
                        .child(
                            widgets::compact_input(&parameter.value, "Value", p)
                                .on_edit(move |app: &mut CellarApp| {
                                    &mut app.query_editor_mut(id).parameters[index].value
                                })
                                .build(k)
                                .w(p.px(150.)),
                        ),
                );
            }
            strip = strip.child(inputs);
        }
        Some(strip)
    }

    fn editor_pane(&self, k: &Kit) -> El {
        let p = self.p;
        let id = self.tab_id;
        let editor_key = query_completion::editor_key(&tab_key(id));
        let editor = CodeEditor::new(&self.editor.sql)
            .language("sql")
            .style(k.ty.mono)
            .selection_color(p.selection)
            .line_numbers(self.editor.line_numbers)
            .wrap(self.editor.wrap)
            .scroll_bar(true)
            .placeholder("SELECT * FROM …")
            .on_edit(move |app: &mut CellarApp| &mut app.query_editor_mut(id).sql)
            .on_change(move |app: &mut CellarApp, _tx| {
                query_completion::refresh(app, id);
            })
            .on_input_selection(move |app: &mut CellarApp, _tx| {
                query_completion::refresh(app, id);
            })
            .on_submit(move |app: &mut CellarApp, _tx| app.spawn_run_query(id))
            .on_key(move |app: &mut CellarApp, ev: &rune::KeyEvent, _tx| {
                if query_completion::handle_key(app, id, ev) {
                    return true;
                }
                if ev.mods.cmd && ev.key == Key::Enter {
                    if ev.mods.shift {
                        app.spawn_run_query_all(id);
                    } else {
                        app.spawn_run_query(id);
                    }
                    return true;
                }
                if ev.key == Key::Command('.') {
                    app.spawn_cancel_query(id);
                    return true;
                }
                false
            })
            .build(k)
            .key(editor_key);

        rune::col()
            .key("query-editor-pane")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .padding(p.px(6.))
            .fill(p.bg)
            .child(
                rune::col()
                    .key("query-editor-box")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .radius(p.px(4.))
                    .border(1.0, p.border_strong)
                    .fill(p.inset)
                    .child(rune::col().w_full().grow(1.0).min_h(0.0).child(editor))
                    .child(
                        row()
                            .key("query-ai-strip")
                            .w_full()
                            .h(p.px(26.))
                            .items_center()
                            .gap(p.px(6.))
                            .px(p.px(10.))
                            .fill(p.panel_muted)
                            .border(1.0, p.border)
                            .border_dash(3.0, 3.0)
                            .hover_fill(p.menu_hover)
                            .on_press_tx(|app: &mut CellarApp, tx| {
                                app.panels.ai_panel_open = true;
                                tx.focus_when_shown("ai-composer-input", false);
                            })
                            .child(icon(&BOT, p.px(11.)).color(p.accent).a11y_hidden())
                            .child(
                                text("Ask AI to edit or extend this query…")
                                    .font(TextStyle::new(p.px(11.5), 400.))
                                    .color(p.fg_muted),
                            )
                            .child(el().grow(1.0))
                            .child(keycap("⌘", false, p))
                            .child(keycap("J", false, p)),
                    ),
            )
    }

    fn results_header(&self) -> El {
        let p = self.p;
        let summary = self.editor.result.summary.clone();
        let mut header = row()
            .key("query-results-header")
            .w_full()
            .h(p.px(26.))
            .items_center()
            .gap(p.px(8.))
            .px(p.px(8.))
            .fill(p.panel)
            .border(1.0, p.border_divider)
            .child(
                text("Results")
                    .font(TextStyle::new(p.px(11.), 600.))
                    .color(p.fg_secondary),
            );
        if let Some(summary) = &summary {
            header = header
                .child(
                    text(format!(
                        "{} rows",
                        cellar_app_core::domain::bottom_panel_helpers::format_number(
                            summary.row_count
                        )
                    ))
                    .font(TextStyle::new(p.px(11.5), 500.).mono())
                    .color(p.fg),
                )
                .child(
                    text(
                        cellar_app_core::domain::bottom_panel_helpers::format_duration(
                            summary.duration_ms as i64,
                        ),
                    )
                    .font(TextStyle::new(p.px(11.), 400.).mono())
                    .color(p.fg_secondary),
                )
                .child(
                    text(format!(
                        "{} columns · {} streamed",
                        self.editor.result.columns.len(),
                        summary.total_rows.unwrap_or(summary.row_count)
                    ))
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_muted),
                )
                .children(
                    summary
                        .truncated
                        .then(|| pill("truncated at row limit", p.warn, p.warn_soft, p)),
                )
                .children(summary.rows_affected.map(|affected| {
                    text(format!("{affected} affected"))
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_secondary)
                }));
        } else {
            header = header.child(
                text(if self.running() {
                    "Streaming rows…"
                } else {
                    "No results yet"
                })
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
            );
        }
        header
    }

    fn results_pane(&self) -> El {
        let p = self.p;
        if self.editor.result.columns.is_empty() && self.editor.result.rows.is_empty() {
            return rune::col()
                .key("query-results")
                .grow(1.0)
                .min_h(0.0)
                .center()
                .gap(p.px(6.))
                .fill(p.bg)
                .child(icon(&TABLE, p.px(20.)).color(p.fg_muted).a11y_hidden())
                .child(
                    text(if self.running() {
                        "Running…"
                    } else {
                        "Run a statement to see its rows"
                    })
                    .font(TextStyle::new(p.px(12.), 500.))
                    .color(p.fg_secondary),
                )
                .child(
                    text("⌘⏎ runs the statement under the caret")
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.fg_muted),
                );
        }
        rune::col()
            .key("query-results")
            .grow(1.0)
            .min_h(0.0)
            .min_w(0.0)
            .child(crate::grid::render_data_grid(self.app, &self.editor.result))
    }
}

/// `line N` / `column M` when the driver reported a position.
fn error_position(message: &str) -> Option<(usize, usize)> {
    let lower = message.to_ascii_lowercase();
    let capture = |needle: &str| -> Option<usize> {
        let index = lower.find(needle)?;
        lower[index + needle.len()..]
            .chars()
            .skip_while(|ch| *ch == ':' || ch.is_whitespace())
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse::<usize>()
            .ok()
    };
    let line = capture("line ")?;
    let column = capture("column ").unwrap_or(1);
    Some((line, column))
}

#[cfg(test)]
mod tests {
    use super::error_position;

    #[test]
    fn driver_positions_are_read_from_the_message() {
        assert_eq!(
            error_position("syntax error at or near \"FROM\" (line 3, column 7)"),
            Some((3, 7))
        );
        assert_eq!(error_position("line 12: boom"), Some((12, 1)));
        assert_eq!(error_position("no position here"), None);
    }
}
