//! Review and commit: the summary, the highlighted transactional SQL, the
//! production guard, and the footer actions.

use super::*;
use crate::state::modals::{ConfirmAction, ConfirmDialogState, commit_filter_summary};
use crate::theme::CellarPalette;

/// Lines of SQL the preview paints before it stops highlighting.
const MAX_HIGHLIGHT_LINES: usize = 400;

pub(super) fn commit_review(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let review = app.modals.commit_review.as_ref()?;
    let k = &app.theme.kit;
    let (updates, inserts, deletes, columns) = commit_filter_summary(&review.request);
    let statement_count = review
        .preview
        .as_ref()
        .map_or(0, |preview| preview.statement_count);
    let expected_rows = review
        .preview
        .as_ref()
        .map_or(0, |preview| preview.expected_rows);
    let sql = review
        .preview
        .as_ref()
        .map(|preview| preview.sql.clone())
        .unwrap_or_default();
    let production = app.is_production(&review.connection_id);
    let committing = review.committing;
    let connection_name = app
        .connection(&review.connection_id)
        .map(|config| config.name.clone())
        .unwrap_or_else(|| review.connection_id.clone());
    let tab_id = review.tab_id;

    let summary = row()
        .w_full()
        .items_center()
        .gap(p.px(8.))
        .key("commit-summary")
        .child(ui::pill(
            format!("+{inserts} insert"),
            p.insert,
            p.insert_soft,
            p,
        ))
        .child(ui::pill(
            format!("~{updates} update"),
            p.warn,
            p.update_soft,
            p,
        ))
        .child(ui::pill(
            format!("-{deletes} delete"),
            p.prod,
            p.delete_soft,
            p,
        ))
        .child(ui::hint(
            format!(
                "{statement_count} statement(s) · {expected_rows} row(s) · {} column(s)",
                columns.len()
            ),
            p,
        ))
        .child(el().grow(1.0))
        .child(ui::hint(connection_name, p));

    let mut body = col()
        .w_full()
        .min_h(0.0)
        .padding(p.px(14.))
        .gap(p.px(8.))
        .child(summary);
    if production {
        body = body.child(
            row()
                .key("commit-prod-warning")
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(10.))
                .py(p.px(7.))
                .radius(p.px(5.))
                .border(1.0, p.prod.alpha(0.45))
                .fill(p.delete_soft)
                .child(
                    icon(&crate::assets::TRIANGLE_ALERT, p.px(13.))
                        .color(p.prod)
                        .a11y_hidden(),
                )
                .child(ui::status_line(
                    "This connection is tagged PROD. Executing asks for an explicit \
                     second confirmation before anything is sent.",
                    p.prod,
                    p,
                )),
        );
    }
    body = body.child(sql_preview(&sql, p, k));
    body = body.children(
        review
            .error
            .as_ref()
            .map(|error| ui::status_line(error.clone(), p.prod, p)),
    );

    let footer = ui::footer(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .child(ui::hint("Return commits · Esc cancels", p))
            .child(el().grow(1.0))
            .child(
                ui::button(
                    "commit-revert",
                    "Revert all",
                    ButtonKind::Secondary,
                    true,
                    p,
                )
                .on_press(move |app: &mut CellarApp| {
                    app.discard_pending_edits(tab_id);
                    app.modals.commit_review = None;
                }),
            )
            .child(
                ui::button("commit-cancel", "Cancel", ButtonKind::Secondary, true, p)
                    .on_press(|app: &mut CellarApp| dismiss(app, Dialog::CommitReview)),
            )
            .child(ui::press_if(
                !committing && review.preview.is_some(),
                ui::button(
                    "commit-accept",
                    if committing {
                        "Committing…"
                    } else if production {
                        "Execute on prod"
                    } else {
                        "Execute commit"
                    },
                    if production {
                        ButtonKind::Danger
                    } else {
                        ButtonKind::Primary
                    },
                    !committing && review.preview.is_some(),
                    p,
                ),
                execute_commit_action,
            )),
        p,
    );

    Some(ui::panel(
        "commit",
        p,
        vp,
        PanelSize::fixed(880.0, p.px(560.).min(vp.max_panel_height(p)) / p.ui_scale),
        ui::header(
            "commit",
            "Review changes",
            Some(&crate::assets::COMMIT),
            Some(ui::pill(
                if production { "PROD" } else { "STAGED" },
                if production { p.prod } else { p.fg_secondary },
                if production {
                    p.delete_soft
                } else {
                    p.panel_raised
                },
                p,
            )),
            p,
            |app: &mut CellarApp| dismiss(app, Dialog::CommitReview),
        ),
        body,
        footer,
    ))
}

/// The generated SQL, worst-case bounded: past [`MAX_HIGHLIGHT_LINES`] the rest
/// is summarised rather than tokenised every frame.
fn sql_preview(sql: &str, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    let mut block = col()
        .key("commit-sql")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(p.px(8.))
        .radius(p.px(4.))
        .border(1.0, p.border)
        .fill(p.inset)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    if sql.trim().is_empty() {
        return block.child(ui::hint("No statements were generated.", p));
    }
    let lines: Vec<&str> = sql.lines().collect();
    let shown = lines.len().min(MAX_HIGHLIGHT_LINES);
    for line in &lines[..shown] {
        block = block.child(highlighted_line(line, p, k));
    }
    if lines.len() > shown {
        block = block.child(ui::hint(
            format!(
                "… {} more line(s) are part of this commit",
                lines.len() - shown
            ),
            p,
        ));
    }
    block
}

fn highlighted_line(line: &str, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    let mut runs = row().w_full().items_center().gap(0.0);
    if line.trim().is_empty() {
        // Keep blank lines as visible height rather than collapsing them.
        return runs.child(text(" ").font(k.ty.mono));
    }
    for (value, colour) in tokens(line, p) {
        runs = runs.child(text(value).font(k.ty.mono).color(colour));
    }
    runs
}

/// A per-line SQL lexer: keywords, strings, quoted identifiers, numbers,
/// comments, and everything else in the default ink.
pub(super) fn tokens(line: &str, p: &CellarPalette) -> Vec<(String, rune::Color)> {
    let mut runs: Vec<(String, rune::Color)> = Vec::new();
    let bytes: Vec<char> = line.chars().collect();
    let mut index = 0;
    while index < bytes.len() {
        let ch = bytes[index];
        if ch == '-' && bytes.get(index + 1) == Some(&'-') {
            runs.push((bytes[index..].iter().collect(), p.fg_muted));
            break;
        }
        if ch == '\'' || ch == '"' || ch == '`' {
            let quote = ch;
            let start = index;
            index += 1;
            while index < bytes.len() {
                let current = bytes[index];
                index += 1;
                if current == quote {
                    if bytes.get(index) == Some(&quote) {
                        index += 1;
                        continue;
                    }
                    break;
                }
            }
            runs.push((
                bytes[start..index.min(bytes.len())].iter().collect(),
                p.insert,
            ));
            continue;
        }
        if ch.is_ascii_digit() {
            let start = index;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || bytes[index] == '.')
            {
                index += 1;
            }
            runs.push((bytes[start..index].iter().collect(), p.warn));
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let start = index;
            while index < bytes.len() && (bytes[index].is_alphanumeric() || bytes[index] == '_') {
                index += 1;
            }
            let word: String = bytes[start..index].iter().collect();
            let colour = if is_keyword(&word) {
                p.syntax_keyword
            } else if is_call(&bytes, index) {
                p.accent
            } else {
                p.fg
            };
            runs.push((word, colour));
            continue;
        }
        if ch.is_whitespace() {
            let start = index;
            while index < bytes.len() && bytes[index].is_whitespace() {
                index += 1;
            }
            runs.push((bytes[start..index].iter().collect(), p.fg));
            continue;
        }
        runs.push((ch.to_string(), p.fg_secondary));
        index += 1;
    }
    runs
}

fn is_call(bytes: &[char], index: usize) -> bool {
    let mut cursor = index;
    while cursor < bytes.len() && bytes[cursor].is_whitespace() {
        cursor += 1;
    }
    bytes.get(cursor) == Some(&'(')
}

fn is_keyword(word: &str) -> bool {
    const KEYWORDS: [&str; 44] = [
        "BEGIN",
        "COMMIT",
        "ROLLBACK",
        "UPDATE",
        "INSERT",
        "INTO",
        "VALUES",
        "DELETE",
        "FROM",
        "WHERE",
        "SET",
        "AND",
        "OR",
        "NOT",
        "NULL",
        "TRANSACTION",
        "TABLE",
        "RETURNING",
        "SELECT",
        "JOIN",
        "LEFT",
        "RIGHT",
        "INNER",
        "OUTER",
        "ON",
        "AS",
        "CASE",
        "WHEN",
        "THEN",
        "ELSE",
        "END",
        "DEFAULT",
        "CONFLICT",
        "DO",
        "NOTHING",
        "LIMIT",
        "OFFSET",
        "USING",
        "EXISTS",
        "IN",
        "IS",
        "TRUE",
        "FALSE",
        "CAST",
    ];
    let upper = word.to_ascii_uppercase();
    KEYWORDS.iter().any(|keyword| *keyword == upper)
}

/// Executing a production commit takes one more, explicit, red confirmation.
///
/// Every path that can start a commit goes through here — the footer button and
/// Return both call it — so the PROD guard cannot be bypassed from the keyboard.
pub fn execute_commit_action(app: &mut CellarApp) {
    let Some(review) = app.modals.commit_review.as_ref() else {
        return;
    };
    let connection_id = review.connection_id.clone();
    let statements = review
        .preview
        .as_ref()
        .map_or(0, |preview| preview.statement_count);
    let rows = review
        .preview
        .as_ref()
        .map_or(0, |preview| preview.expected_rows);
    if !app.is_production(&connection_id) {
        app.execute_commit();
        return;
    }
    let name = app
        .connection(&connection_id)
        .map(|config| config.name.clone())
        .unwrap_or(connection_id);
    let message = format!(
        "{name} is tagged PROD.\n\nExecuting this commit runs {statements} statement(s) against \
         production and is expected to affect {rows} row(s).\n\nTake a backup first, and check \
         that every row key points at the record you expect."
    );
    app.modals.confirm = Some(
        ConfirmDialogState::new(
            "Execute on production",
            message,
            "Execute on prod",
            ConfirmAction::ExecuteCommit,
        )
        .danger(true),
    );
}
