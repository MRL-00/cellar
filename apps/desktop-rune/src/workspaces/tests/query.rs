//! Query workspace and completion popover.

use super::*;

use cellar_app_core::domain::sql_completion::CompletionKind;
use cellar_core::query::QueryResultSummary;
use cellar_core::value::{CellValue, ColumnMeta};

use crate::state::workspace_ui::QueryParameterInput;

#[test]
fn query_workspace_renders_the_toolbar_editor_and_results() {
    let (app, _) = app_with_query("select * from users");
    let runtime = render(app);
    for key in [
        "query-workspace",
        "query-toolbar",
        "query-run",
        "query-run-all",
        "query-cancel-not-rendered",
        "query-format",
        "query-wrap",
        "query-explain",
        "query-save-template",
        "query-templates",
        "query-database",
        "query-editor-pane",
        "query-ai-strip",
        "query-results",
        "query-results-header",
    ] {
        if key == "query-cancel-not-rendered" {
            assert!(
                runtime.find(key).is_none(),
                "cancel only shows while running"
            );
            continue;
        }
        assert!(runtime.find(key).is_some(), "missing {key}");
    }
    assert!(has_text(&runtime, "PostgreSQL"));
    assert!(has_text(&runtime, "statement"));
}

#[test]
fn the_ai_strip_opens_the_drawer() {
    let (app, _) = app_with_query("select 1");
    let mut runtime = render(app);
    runtime.click("query-ai-strip");
    assert!(runtime.state.panels.ai_panel_open);
}

#[test]
fn a_query_without_a_connection_reports_why_it_cannot_run() {
    let mut app = CellarApp::headless(Vec::new());
    let tab_id = app.model.new_query(cellar_app_core::model::QueryTarget {
        connection_id: "missing".into(),
        database: "app".into(),
    });
    let mut editor = QueryEditorState::new("select 1");
    editor.sql.set_caret(8);
    app.query_editors.insert(tab_key(tab_id), editor);
    let mut runtime = render(app);
    runtime.click("query-run");
    let editor = runtime.state.query_editor(tab_id).expect("editor");
    assert!(editor.error_message.is_some(), "the run was refused");
    assert_eq!(editor.confirm_count, 0);
}

#[test]
fn destructive_sql_arms_the_confirmation_banner() {
    let (mut app, tab_id) = app_with_query("delete from users");
    let editor = app.query_editor_mut(tab_id);
    editor.confirm_sql = Some("delete from users".into());
    editor.confirm_count = 1;
    editor.confirm_required = 1;
    editor.confirm_reason = Some("DELETE without a WHERE clause".into());
    editor.error_line = None;
    editor.error_message = Some("Confirm DELETE without a WHERE clause before execution".into());
    let runtime = render(app);
    assert!(runtime.find("query-confirm").is_some());
    assert!(runtime.find("query-confirm-run").is_some());
    assert!(runtime.find("query-error").is_some());
    assert!(has_text(&runtime, "acknowledgement 1 of 1"));
    assert!(has_text(&runtime, "line 1, column 1"));
}

#[test]
fn the_parameter_strip_lists_placeholders_and_collapses() {
    crate::workspaces::view_state::reset();
    let (mut app, tab_id) = app_with_query("select * from users where id = $1");
    let editor = app.query_editor_mut(tab_id);
    editor.parameters = vec![QueryParameterInput {
        name: "1".into(),
        placeholder: "$1".into(),
        ordinal: 1,
        column_hint: Some("id".into()),
        kind: cellar_app_core::domain::query_params::ParamKind::Number,
        value: rune::TextEdit::new("7"),
    }];
    let mut runtime = render(app);
    assert!(runtime.find("query-parameters").is_some());
    assert!(runtime.find("query-parameters-header").is_some());
    assert!(has_text(&runtime, "1 placeholder"));
    assert!(has_text(&runtime, "Number"));
    runtime.click("query-parameters-header");
    assert!(!crate::workspaces::query::parameters_expanded());
    let runtime = render(runtime.state);
    assert!(runtime.find("query-parameters").is_some());
    assert!(!has_text(&runtime, "Value"));
    crate::workspaces::query::toggle_parameters();
}

#[test]
fn results_render_the_streaming_summary() {
    let (mut app, tab_id) = app_with_query("select id from users");
    let editor = app.query_editor_mut(tab_id);
    editor.result.columns = vec![ColumnMeta {
        name: "id".into(),
        data_type: "int8".into(),
        nullable: false,
    }];
    editor.result.rows = vec![vec![CellValue::Int(1)], vec![CellValue::Int(2)]];
    editor.result.summary = Some(QueryResultSummary {
        notices: Vec::new(),
        notice_capture: cellar_core::query::NoticeCapture::supported(),
        rows_affected: None,
        duration_ms: 12,
        truncated: true,
        total_rows: Some(2),
        row_count: 2,
    });
    let runtime = render(app);
    assert!(runtime.find("data-grid").is_some());
    assert!(has_text(&runtime, "2 rows"));
    assert!(has_text(&runtime, "12 ms"));
    assert!(has_text(&runtime, "truncated at row limit"));
}

#[test]
fn completion_refresh_offers_schema_items_and_enter_accepts() {
    crate::workspaces::view_state::reset();
    let (mut app, tab_id) = app_with_query("select * from us");
    app.query_editor_mut(tab_id).sql.set_caret(16);
    crate::workspaces::query_completion::refresh(&mut app, tab_id);
    let editor = app.query_editor(tab_id).expect("editor");
    assert!(editor.completion_open, "the menu opens on a typed word");
    assert!(
        editor
            .completions
            .iter()
            .any(|item| item.label == "users" && item.kind == Some(CompletionKind::Table)),
        "schema relations are offered: {:?}",
        editor
            .completions
            .iter()
            .map(|i| &i.label)
            .collect::<Vec<_>>()
    );
    assert_eq!(editor.completion_start, 14);
    crate::workspaces::query_completion::handle_key(&mut app, tab_id, &key(Key::Down));
    assert!(
        crate::workspaces::query_completion::handle_key(&mut app, tab_id, &key(Key::Enter)),
        "Enter accepts"
    );
    let editor = app.query_editor(tab_id).expect("editor");
    assert!(!editor.completion_open);
    assert!(editor.sql.text.contains("users"));
    assert!(!editor.sql.text.contains("us\n"));
}

#[test]
fn completion_menu_renders_anchored_and_escape_closes_it() {
    crate::workspaces::view_state::reset();
    let (mut app, tab_id) = app_with_query("select * from us");
    app.query_editor_mut(tab_id).sql.set_caret(16);
    crate::workspaces::query_completion::refresh(&mut app, tab_id);
    let runtime = render(app);
    assert!(runtime.find("completion-menu").is_some());
    assert!(runtime.find("completion-0").is_some());
    let mut app = runtime.state;
    assert!(crate::workspaces::query_completion::handle_key(
        &mut app,
        tab_id,
        &key(Key::Escape)
    ));
    assert!(!app.query_editor(tab_id).expect("editor").completion_open);
}
