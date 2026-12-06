//! The AI transcript: prose rendered as Markdown, fenced SQL as cards with
//! Copy / Insert / Run.
//!
//! Card actions are explicit and local: Copy writes the block, Insert puts it at
//! the active query editor's caret, and Run is limited to read-only statements
//! unless the user turned on writes for the assistant.

use cellar_app_core::domain::ai_message::AiRole;
use rune::{El, TextStyle, el, icon, row, text};
use rune_kit::{Kit, Markdown};

use super::{action, action_tx, open_sql_in_query};
use crate::assets::{BOT, COPY, EDIT, PLAY_SMALL, USER};
use crate::state::CellarApp;
use crate::theme::CellarPalette;

/// One rendered piece of an assistant reply.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Segment {
    Text(String),
    Code { language: String, code: String },
}

pub(super) fn message_bubble(
    app: &CellarApp,
    index: usize,
    message: &cellar_app_core::domain::ai_message::AiMessage,
    p: &CellarPalette,
    k: &Kit,
) -> El {
    let is_user = message.role == AiRole::User;
    if is_user {
        return row()
            .key(format!("ai-message-{index}"))
            .w_full()
            .justify_end()
            .child(
                rune::col()
                    .w_full()
                    .gap(p.px(3.))
                    .padding(p.px(10.))
                    .radius(p.px(10.))
                    .border(1.0, if message.error { p.prod } else { p.border })
                    .fill(p.panel_raised)
                    .child(
                        row()
                            .items_center()
                            .gap(p.px(4.))
                            .child(
                                icon(&USER, p.px(10.))
                                    .color(if message.error { p.prod } else { p.fg_muted })
                                    .a11y_hidden(),
                            )
                            .child(
                                text("You")
                                    .font(TextStyle::new(p.px(10.), 600.))
                                    .color(if message.error { p.prod } else { p.fg_muted }),
                            ),
                    )
                    .child(
                        text(message.content.clone())
                            .font(TextStyle::new(p.px(12.), 400.))
                            .color(if message.error { p.prod } else { p.fg })
                            .wrap(),
                    ),
            );
    }
    let bubble = rune::col()
        .key(format!("ai-message-{index}"))
        .w_full()
        .gap(p.px(6.))
        .child(
            row()
                .items_center()
                .gap(p.px(4.))
                .child(
                    icon(&BOT, p.px(10.))
                        .color(if message.error { p.prod } else { p.accent })
                        .a11y_hidden(),
                )
                .child(
                    text("Cellar")
                        .font(TextStyle::new(p.px(10.), 600.))
                        .color(if message.error { p.prod } else { p.fg_muted }),
                )
                .children(message.model.as_ref().map(|model| {
                    text(model.clone())
                        .font(TextStyle::new(p.px(9.5), 400.).mono())
                        .color(p.fg_disabled)
                }))
                .child(el().grow(1.0))
                .children(message.total_tokens.map(|tokens| {
                    text(format!("{tokens} tokens"))
                        .font(TextStyle::new(p.px(9.5), 400.).mono())
                        .color(p.fg_disabled)
                })),
        );
    if message.content.trim().is_empty() {
        return bubble;
    }
    if message.error {
        return bubble.child(
            row()
                .w_full()
                .padding(p.px(10.))
                .radius(p.px(6.))
                .border(1.0, p.prod)
                .fill(p.delete_soft)
                .child(
                    text(message.content.clone())
                        .font(TextStyle::new(p.px(11.5), 400.).mono())
                        .color(p.prod)
                        .wrap(),
                ),
        );
    }
    let mut segments = rune::col().w_full().gap(p.px(6.));
    for (segment_index, segment) in parse_segments(&message.content).into_iter().enumerate() {
        match segment {
            Segment::Text(body) => {
                segments = segments.child(Markdown::new(body).build(k));
            }
            Segment::Code { language, code } => {
                segments =
                    segments.child(sql_card(app, index, segment_index, &language, &code, p, k));
            }
        }
    }
    bubble.child(segments)
}

/// A fenced code block: language label plus Copy / Insert / Run.
fn sql_card(
    app: &CellarApp,
    message_index: usize,
    segment_index: usize,
    language: &str,
    code: &str,
    p: &CellarPalette,
    k: &Kit,
) -> El {
    let sql = is_sql_language(language);
    let runnable = sql && (app.ai.allow_writes || can_run_from_ai(code));
    let copy = code.to_owned();
    let insert = sql.then(|| code.to_owned());
    let run = (sql && runnable).then(|| code.to_owned());
    let action_key = |action: &str| format!("ai-{action}-{message_index}-{segment_index}");
    let mut actions = row().items_center().gap(p.px(2.)).child(action_tx(
        card_action(action_key("copy"), &COPY, "Copy", p),
        true,
        move |_app: &mut CellarApp, tx| tx.copy(copy.clone()),
    ));
    if let Some(insert) = insert {
        let insert = insert.clone();
        actions = actions.child(action(
            card_action(action_key("insert"), &EDIT, "Insert", p),
            true,
            move |app: &mut CellarApp| insert_into_editor(app, &insert),
        ));
    }
    if let Some(run) = run {
        actions = actions.child(action(
            card_action(action_key("run"), &PLAY_SMALL, "Run", p),
            runnable,
            move |app: &mut CellarApp| run_sql(app, &run),
        ));
    }
    rune::col()
        .key(format!("ai-code-{message_index}-{segment_index}"))
        .w_full()
        .radius(p.px(6.))
        .border(1.0, p.border)
        .fill(p.inset)
        .child(
            row()
                .w_full()
                .h(p.px(26.))
                .items_center()
                .pl(p.px(10.))
                .pr(p.px(4.))
                .fill(p.panel_raised)
                .child(
                    row()
                        .items_center()
                        .gap(p.px(6.))
                        .child(
                            icon(&crate::assets::BRACKET, p.px(11.))
                                .color(p.fg_secondary)
                                .a11y_hidden(),
                        )
                        .child(
                            text(if sql {
                                "SQL".to_owned()
                            } else if language.is_empty() {
                                "Code".to_owned()
                            } else {
                                language.to_owned()
                            })
                            .font(TextStyle::new(p.px(11.), 500.))
                            .color(p.fg_secondary),
                        ),
                )
                .child(el().grow(1.0))
                .child(actions),
        )
        .child(
            rune::col()
                .w_full()
                .padding(p.px(10.))
                .child(text(code.to_owned()).font(k.ty.mono).color(p.fg).wrap()),
        )
}

fn card_action(
    key: impl Into<String>,
    glyph: &'static rune::Icon,
    label: &'static str,
    p: &CellarPalette,
) -> El {
    row()
        .key(key)
        .h(p.px(20.))
        .px(p.px(6.))
        .center()
        .gap(p.px(4.))
        .radius(p.px(4.))
        .border(1.0, if label == "Run" { p.accent } else { p.border })
        .fill(p.panel)
        .hover_fill(p.menu_hover)
        .child(icon(glyph, p.px(10.)).color(p.fg_muted).a11y_hidden())
        .child(
            text(label)
                .font(TextStyle::new(p.px(10.5), 500.))
                .color(if label == "Run" { p.accent } else { p.fg_muted }),
        )
}

// ---------------------------------------------------------------------------------------------
// Reply parsing and SQL actions
// ---------------------------------------------------------------------------------------------

/// Split a reply into prose and fenced code blocks. An unterminated fence keeps
/// the remainder as prose so a half-streamed reply never loses text.
fn parse_segments(content: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut rest = content;
    while let Some(start) = rest.find("```") {
        let prose = rest[..start].trim();
        if !prose.is_empty() {
            segments.push(Segment::Text(prose.to_owned()));
        }
        let fenced = &rest[start + 3..];
        let Some(end) = fenced.find("```") else {
            segments.push(Segment::Text(rest[start..].to_owned()));
            rest = "";
            break;
        };
        let block = &fenced[..end];
        let (language, code) = block.split_once('\n').unwrap_or(("", block));
        segments.push(Segment::Code {
            language: language.trim().to_owned(),
            code: code.trim().to_owned(),
        });
        rest = &fenced[end + 3..];
    }
    if !rest.trim().is_empty() {
        segments.push(Segment::Text(rest.trim().to_owned()));
    }
    if segments.is_empty() {
        segments.push(Segment::Text(content.to_owned()));
    }
    segments
}

fn is_sql_language(language: &str) -> bool {
    matches!(
        language.trim().to_ascii_lowercase().as_str(),
        "sql" | "postgres" | "postgresql" | "pgsql" | "mysql" | "sqlite" | "tsql" | "mssql"
    )
}

/// Whether an AI-produced statement may run without the write opt-in.
fn can_run_from_ai(sql: &str) -> bool {
    let normalized = sql
        .lines()
        .filter(|line| !line.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let trimmed = normalized.trim_start();
    let read_only = ["select", "with", "show", "describe", "desc"]
        .iter()
        .any(|keyword| trimmed.starts_with(keyword));
    let write = [
        "insert", "update", "delete", "drop", "truncate", "alter", "create", "merge", "grant",
        "revoke", "vacuum", "analyze", "explain", "refresh",
    ]
    .iter()
    .any(|keyword| {
        normalized
            .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .any(|word| word == *keyword)
    });
    read_only && !write
}

/// Insert a card's SQL at the active query editor's caret, opening a tab first
/// when the active tab is not a query.
fn insert_into_editor(app: &mut CellarApp, sql: &str) {
    let active_query = app.model.active_tab().and_then(|tab| {
        matches!(tab.kind, cellar_app_core::model::TabKind::Query { .. }).then_some(tab.id)
    });
    match active_query {
        Some(id) => {
            let editor = app.query_editor_mut(id);
            editor.sql.insert(sql);
            editor.sql.set_caret(editor.sql.focus);
        }
        None => {
            open_sql_in_query(app, format!("{}\n", sql.trim()));
        }
    }
}

/// Run a card's SQL: land it in a query tab, then execute every statement.
fn run_sql(app: &mut CellarApp, sql: &str) {
    if !app.ai.allow_writes && !can_run_from_ai(sql) {
        return;
    }
    let active_query = app.model.active_tab().and_then(|tab| {
        matches!(tab.kind, cellar_app_core::model::TabKind::Query { .. }).then_some(tab.id)
    });
    let tab_id = match active_query {
        Some(id) => {
            let editor = app.query_editor_mut(id);
            editor.sql.replace_text(format!("{}\n", sql.trim()));
            editor.sql.set_caret(editor.sql.text.len());
            id
        }
        None => match open_sql_in_query(app, format!("{}\n", sql.trim())) {
            Some(id) => id,
            None => return,
        },
    };
    app.spawn_run_query_all(tab_id);
}

#[cfg(test)]
mod tests {
    use super::{Segment, can_run_from_ai, parse_segments};
    use crate::state::CellarApp;
    use crate::workspaces::ai_context_view::context_tables as context_of;

    #[test]
    fn replies_split_into_prose_and_fenced_code() {
        assert_eq!(
            parse_segments("Try:\n```sql\nselect * from users\n```"),
            vec![
                Segment::Text("Try:".into()),
                Segment::Code {
                    language: "sql".into(),
                    code: "select * from users".into(),
                }
            ]
        );
        assert_eq!(
            parse_segments("plain answer"),
            vec![Segment::Text("plain answer".into())]
        );
        assert_eq!(
            parse_segments("a ```\nselect 1"),
            vec![
                Segment::Text("a".into()),
                Segment::Text("```\nselect 1".into())
            ]
        );
    }

    #[test]
    fn only_read_only_sql_runs_without_the_write_opt_in() {
        assert!(can_run_from_ai(
            "-- safe\nWITH x AS (SELECT 1) SELECT * FROM x"
        ));
        assert!(can_run_from_ai("SELECT 1"));
        assert!(!can_run_from_ai("SELECT 1; DELETE FROM users"));
        assert!(!can_run_from_ai("DROP TABLE users"));
        assert!(!can_run_from_ai("EXPLAIN ANALYZE SELECT 1"));
    }

    #[test]
    fn context_tables_are_read_from_the_assembled_preview() {
        let mut app = CellarApp::headless(Vec::new());
        app.ai.context_preview = "Engine: postgres\nConnection: local\nDatabase: app\n\npublic.users (\n  id int8 [pk]\n)\n\npublic.orders (\n  id int8\n)"
            .into();
        assert_eq!(context_of(&app), vec!["public.users", "public.orders"]);
    }
}
