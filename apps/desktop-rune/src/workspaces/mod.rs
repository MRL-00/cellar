//! The non-table workspaces and the two side panels.
//!
//! Query editing lives here; the ER and compare canvases are in `diagrams.rs` and
//! the bottom/AI panels in `panels.rs`.

mod diagrams;
mod panels;

pub use diagrams::{render_er_diagram, render_schema_compare};
pub use panels::{render_ai_panel, render_bottom_panel};

use rune::{Align, Cx, El, TextStyle, col, el, icon, row, text};
use rune_kit::Kit;

use crate::assets::{BOT, COMMIT, DIFF, HISTORY, PANEL_BOTTOM, PLAY, SEND, STOP};
use crate::state::workspace_ui::tab_key;
use crate::state::{BottomPanelTabChoice, CellarApp};
use crate::theme::CellarPalette;
use crate::widgets;

/// A query tab: SQL editor, parameter strip, and result grid.
pub fn render_query_workspace(
    app: &CellarApp,
    tab_id: &str,
    _cx: &mut Cx<CellarApp>,
    layer: &mut Vec<El>,
) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let Some(editor) = app.query_editors.get(tab_id) else {
        return placeholder("Query", "This query tab has not initialised", p, k);
    };
    let numeric_id = tab_id.parse::<u64>().unwrap_or(0);
    let running = editor.running;
    let summary = editor
        .result
        .summary
        .as_ref()
        .map(|summary| {
            format!(
                "{} rows · {} ms{}",
                summary.row_count,
                summary.duration_ms,
                if summary.truncated {
                    " · truncated"
                } else {
                    ""
                }
            )
        })
        .unwrap_or_else(|| "Not run yet".into());

    let toolbar = row()
        .key("query-toolbar")
        .w_full()
        .h(p.row_height)
        .items_center()
        .px(p.px(8.))
        .gap(p.px(6.))
        .fill(p.panel)
        .child(icon(&PLAY, p.px(12.)).color(p.insert).a11y_hidden())
        .child(
            row()
                .key("query-run")
                .h(p.px(20.))
                .px(p.px(6.))
                .center()
                .gap(p.px(4.))
                .radius(p.px(4.))
                .fill(p.panel_raised)
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| app.spawn_run_query(numeric_id))
                .child(
                    text("Run")
                        .font(TextStyle::new(p.px(11.), 500.))
                        .color(p.fg),
                ),
        )
        .child(
            row()
                .key("query-run-all")
                .h(p.px(20.))
                .px(p.px(6.))
                .center()
                .radius(p.px(4.))
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| app.spawn_run_query_all(numeric_id))
                .child(
                    text("Run all")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_secondary),
                ),
        )
        .children(running.then(|| {
            row()
                .key("query-cancel")
                .h(p.px(20.))
                .px(p.px(6.))
                .center()
                .gap(p.px(4.))
                .radius(p.px(4.))
                .fill(p.delete_soft)
                .on_press(move |app: &mut CellarApp| app.spawn_cancel_query(numeric_id))
                .child(icon(&STOP, p.px(10.)).color(p.prod).a11y_hidden())
                .child(
                    text("Cancel")
                        .font(TextStyle::new(p.px(11.), 500.))
                        .color(p.prod),
                )
        }))
        .child(el().grow(1.0))
        .child(
            text(summary)
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        );

    let editor_pane = col()
        .key("query-editor-pane")
        .w_full()
        .h(p.px(200.))
        .padding(p.px(6.))
        .fill(p.inset)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    text(editor.sql.text.clone())
                        .font(k.ty.mono)
                        .color(p.fg)
                        .wrap(),
                ),
        );

    let mut result_area = col().key("query-results").grow(1.0).min_h(0.0);
    if editor.result.columns.is_empty() {
        result_area = result_area.center().child(
            text(if editor.running {
                "Running…"
            } else {
                "No results yet"
            })
            .font(k.ty.ui)
            .color(p.fg_muted),
        );
    } else {
        result_area = result_area.child(crate::grid::render_data_grid(app, &editor.result));
    }

    col()
        .key("query-workspace")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .fill(p.bg)
        .child(toolbar)
        .child(widgets::divider(p))
        .child(editor_pane)
        .child(widgets::divider(p))
        .child(result_area)
        .children(parameter_strip(app, editor, numeric_id, p))
        .children(editor.error_message.as_ref().map(|error| {
            row()
                .key("query-error")
                .w_full()
                .px(p.px(8.))
                .py(p.px(4.))
                .gap(p.px(6.))
                .fill(p.delete_soft)
                .child(text(error.clone()).font(k.ty.mono).color(p.prod))
                .child(el().grow(1.0))
                .child(
                    text(format!("line {}", editor.error_line.unwrap_or(1)))
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                )
        }))
        .children(completion_overlay(app, editor, p, layer, k))
}

fn parameter_strip(
    app: &CellarApp,
    editor: &crate::state::workspace_ui::QueryEditorState,
    tab_id: u64,
    p: &CellarPalette,
) -> Option<El> {
    if editor.parameters.is_empty() {
        return None;
    }
    let k = &app.theme.kit;
    let mut strip = row()
        .key("query-parameters")
        .w_full()
        .h(p.px(30.))
        .items_center()
        .px(p.px(8.))
        .gap(p.px(6.))
        .fill(p.panel);
    for index in 0..editor.parameters.len() {
        let parameter = editor.parameters.get(index)?;
        strip = strip
            .child(
                text(parameter.placeholder.clone())
                    .font(TextStyle::new(p.px(11.), 500.))
                    .color(p.fg_secondary),
            )
            .child(
                widgets::compact_input(&parameter.value, "Value", p)
                    .on_edit(move |app: &mut CellarApp| {
                        &mut app.query_editor_mut(tab_id).parameters[index].value
                    })
                    .build(k)
                    .w(p.px(140.)),
            );
    }
    Some(strip)
}

fn completion_overlay(
    app: &CellarApp,
    editor: &crate::state::workspace_ui::QueryEditorState,
    p: &CellarPalette,
    layer: &mut Vec<El>,
    k: &Kit,
) -> Option<El> {
    if !editor.completion_open || editor.completions.is_empty() {
        return None;
    }
    let mut menu = col()
        .key("completion-menu")
        .w(p.px(280.))
        .py(p.px(4.))
        .radius(p.px(6.))
        .border(1.0, p.border_strong)
        .fill(p.panel_raised)
        .shadow(4.0, 16.0, p.overlay);
    for (index, item) in editor.completions.iter().take(12).enumerate() {
        let label = item.label.clone();
        menu = menu.child(
            row()
                .key(format!("completion-{index}"))
                .h(p.row_height)
                .px(p.px(8.))
                .items_center()
                .fill(if index == editor.completion_index {
                    p.accent_soft
                } else {
                    p.panel_raised
                })
                .child(text(label).font(k.ty.mono).color(p.fg)),
        );
    }
    layer.push(menu.absolute(p.px(24.), p.px(220.)));
    let _ = app;
    None
}

fn placeholder(title: &str, message: &str, p: &CellarPalette, k: &Kit) -> El {
    col()
        .key("workspace-placeholder")
        .grow(1.0)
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

/// The history tab's filter, exposed for the bottom panel header.
pub fn history_filter(app: &CellarApp) -> &rune::TextEdit {
    &app.bottom.history_filter
}

/// Icon used by the notices tab header.
pub fn notices_icon() -> &'static rune::Icon {
    &HISTORY
}
