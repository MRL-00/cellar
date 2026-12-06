//! Review and commit: the summary, the highlighted transactional SQL, the
//! production guard, and the footer actions.

use super::*;
use crate::state::modals::{ConfirmAction, ConfirmDialogState, commit_filter_summary};
use crate::theme::CellarPalette;

/// Lines of SQL the preview paints before it stops highlighting.
const MAX_HIGHLIGHT_LINES: usize = 400;
/// Row changes the left pane paints before it summarises the rest.
const MAX_CHANGE_ROWS: usize = 200;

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
    let connection = app.connection(&review.connection_id);
    let connection_name = connection
        .map(|config| config.name.clone())
        .unwrap_or_else(|| review.connection_id.clone());
    let env = connection
        .and_then(|config| config.env_tag)
        .map(|tag| format!(" ({})", crate::modals::connection_labels::env_label(tag)))
        .unwrap_or_default();
    let target = format!(
        "{}.{} · {connection_name}{env}",
        review.request.schema, review.request.table
    );
    let changes = review.request.changes.clone();
    let tab_id = review.tab_id;

    // The header carries the target, exactly as the GPUI review does.
    let header = ui::header(
        "commit",
        "Review & commit",
        Some(&crate::assets::COMMIT),
        Some(
            text(target)
                .font(TextStyle::new(p.px(12.), 400.).mono())
                .color(p.fg_tertiary),
        ),
        p,
        |app: &mut CellarApp| dismiss(app, Dialog::CommitReview),
    );

    // A band of change counts and the atomic-transaction badge.
    let summary = row()
        .w_full()
        .key("commit-summary")
        .items_center()
        .gap(p.px(16.))
        .px(p.px(16.))
        .py(p.px(10.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .fill(p.panel_muted)
        .child(summary_item(
            &crate::assets::PLUS,
            p.insert,
            inserts,
            "insert",
            p,
        ))
        .child(summary_item(
            &crate::assets::DIFF,
            p.accent,
            updates,
            "update",
            p,
        ))
        .child(summary_item(
            &crate::assets::CLOSE,
            p.prod,
            deletes,
            "delete",
            p,
        ))
        .child(el().grow(1.0))
        .child(
            row()
                .items_center()
                .gap(p.px(6.))
                .px(p.px(8.))
                .py(p.px(4.))
                .radius(p.px(4.))
                .fill(p.inset)
                .child(
                    icon(&crate::assets::BRACKET, p.px(10.))
                        .color(p.fg_tertiary)
                        .a11y_hidden(),
                )
                .child(
                    text("BEGIN … COMMIT · atomic".to_owned())
                        .font(TextStyle::new(p.px(11.5), 400.).mono())
                        .color(p.fg_tertiary),
                ),
        );

    // Changes on the left, the generated SQL on the right.
    let mut changes_pane = col()
        .key("commit-changes")
        .w(p.px(320.))
        .shrink_by(0.0)
        .h_full()
        .min_h(0.0)
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border)
        .child(section_header("Changes", Some(changes.len()), p));
    let mut change_list = col().w_full().py(p.px(6.)).scroll(rune::ScrollSpec {
        stick_bottom: false,
    });
    if changes.is_empty() {
        change_list = change_list.child(ui::empty_state("No row changes in this commit.", p));
    }
    for change in changes.iter().take(MAX_CHANGE_ROWS) {
        change_list = change_list.child(change_row(change, p));
    }
    if changes.len() > MAX_CHANGE_ROWS {
        change_list = change_list.child(ui::hint(
            format!(
                "… {} more row(s) are part of this commit",
                changes.len() - MAX_CHANGE_ROWS
            ),
            p,
        ));
    }
    changes_pane = changes_pane.child(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .child(change_list),
    );

    let copy_sql = sql.clone();
    let sql_pane = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(p.inset)
        .child(
            section_header("Generated SQL", None, p).child(
                ui::button("commit-copy", "Copy", ButtonKind::Secondary, true, p)
                    .shrink_by(0.0)
                    .on_press_tx(move |_: &mut CellarApp, tx: &mut rune::Tx| {
                        tx.copy(copy_sql.clone());
                    }),
            ),
        )
        .child(
            col()
                .key("commit-sql")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(p.px(12.))
                .py(p.px(8.))
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(sql_preview(&sql, p, k)),
        )
        .children(
            review
                .error
                .as_ref()
                .map(|error| ui::status_line(error.clone(), p.prod, p).px(p.px(12.))),
        );

    let mut body = col().w_full().min_h(0.0).grow(1.0).child(summary);
    if production {
        body = body.child(
            row()
                .key("commit-prod-warning")
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .px(p.px(16.))
                .py(p.px(7.))
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border_divider)
                .fill(p.delete_soft)
                .child(
                    icon(&crate::assets::TRIANGLE_ALERT, p.px(13.))
                        .color(p.prod)
                        .a11y_hidden(),
                )
                .child(ui::status_line(
                    "This connection is tagged PROD. Committing asks for a second, explicit \
                     confirmation before anything is sent.",
                    p.prod,
                    p,
                )),
        );
    }
    body = body.child(
        row()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(changes_pane)
            .child(sql_pane),
    );

    let note = review
        .error
        .clone()
        .unwrap_or_else(|| "commits roll back on error and require the expected row count".into());
    let footer = row()
        .w_full()
        .min_h(p.px(FOOTER_HEIGHT))
        .items_center()
        .gap(p.px(8.))
        .px(p.px(12.))
        .py(p.px(8.))
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .fill(p.panel_muted)
        .child(
            row()
                .min_w(0.0)
                .grow(1.0)
                .items_center()
                .gap(p.px(8.))
                .child(
                    icon(&crate::assets::TRIANGLE_ALERT, p.px(10.))
                        .color(if production { p.prod } else { p.fg_tertiary })
                        .a11y_hidden(),
                )
                .child(ui::hint(if production { "prod" } else { "transaction" }, p))
                .child(ui::hint(note, p).grow(1.0)),
        )
        .child(ui::hint(
            format!(
                "{statement_count} statement(s) · {expected_rows} row(s) · {} column(s)",
                columns.len()
            ),
            p,
        ))
        .child(
            ui::button("commit-revert", "Revert all", ButtonKind::Ghost, true, p).on_press(
                move |app: &mut CellarApp| {
                    app.discard_pending_edits(tab_id);
                    app.modals.commit_review = None;
                },
            ),
        )
        .child(
            ui::button("commit-cancel", "Cancel", ButtonKind::Secondary, true, p)
                .on_press(|app: &mut CellarApp| dismiss(app, Dialog::CommitReview)),
        )
        .child(ui::button(
            "commit-save-migration",
            "Save as migration",
            ButtonKind::Secondary,
            false,
            p,
        ))
        .child(ui::press_if(
            !committing && review.preview.is_some(),
            ui::button_icon(
                "commit-accept",
                &crate::assets::COMMIT,
                if committing {
                    "Committing…"
                } else {
                    "Commit transaction ⏎"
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
        ));

    Some(ui::panel(
        "commit",
        p,
        vp,
        PanelSize::fixed(880.0, p.px(560.).min(vp.max_panel_height(p)) / p.ui_scale),
        header,
        body,
        footer,
    ))
}

/// One count in the summary band: a tinted glyph tile, the number, the noun.
fn summary_item(
    glyph: &'static rune::Icon,
    colour: rune::Color,
    count: usize,
    noun: &'static str,
    p: &CellarPalette,
) -> El {
    let plural = if count == 1 { "" } else { "s" };
    row()
        .items_center()
        .gap(p.px(6.))
        .child(
            row()
                .size(p.px(22.), p.px(22.))
                .center()
                .shrink_by(0.0)
                .radius(p.px(4.))
                .fill(colour.alpha(0.12))
                .child(icon(glyph, p.px(11.)).color(colour).a11y_hidden()),
        )
        .child(
            text(count.to_string())
                .font(TextStyle::new(p.px(12.), 600.).mono())
                .color(colour),
        )
        .child(
            text(format!("{noun}{plural}"))
                .font(TextStyle::new(p.px(12.), 400.))
                .color(p.fg_secondary),
        )
}

/// A pane title with an optional count chip, mirroring the review sections.
fn section_header(title: &'static str, count: Option<usize>, p: &CellarPalette) -> El {
    let mut bar = row()
        .w_full()
        .h(p.px(26.))
        .shrink_by(0.0)
        .items_center()
        .gap(p.px(6.))
        .px(p.px(12.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .fill(p.panel)
        .child(ui::section_label(title, p));
    if let Some(count) = count {
        bar = bar.child(
            row()
                .px(p.px(6.))
                .radius(p.px(8.))
                .fill(p.panel_raised)
                .child(
                    text(count.to_string())
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(p.fg_tertiary),
                ),
        );
    }
    bar.child(el().grow(1.0))
}

/// One row change: the verb tag, the row id, and up to four assigned columns.
fn change_row(change: &cellar_diff::RowChange, p: &CellarPalette) -> El {
    use cellar_diff::RowChange;
    let (tag, row_id, assignments, colour) = match change {
        RowChange::Update { row_id, edits, .. } => ("UPDATE", row_id, edits, p.accent),
        RowChange::Insert { row_id, values } => ("INSERT", row_id, values, p.insert),
        RowChange::Delete { row_id, keys } => ("DELETE", row_id, keys, p.prod),
        RowChange::Upsert { row_id, values, .. } => ("UPSERT", row_id, values, p.insert),
    };
    let mut block = col()
        .w_full()
        .px(p.px(12.))
        .py(p.px(8.))
        .gap(p.px(4.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(8.))
                .child(
                    row()
                        .px(p.px(5.))
                        .py(p.px(1.))
                        .radius(p.px(3.))
                        .fill(colour.alpha(0.12))
                        .child(
                            text(tag)
                                .font(TextStyle::new(p.px(10.), 600.).mono())
                                .color(colour),
                        ),
                )
                .child(
                    text(row_id.clone())
                        .font(TextStyle::new(p.px(11.5), 500.).mono())
                        .color(p.fg)
                        .grow(1.0),
                ),
        );
    for assignment in assignments.iter().take(4) {
        block = block.child(
            row()
                .w_full()
                .min_w(0.0)
                .items_center()
                .gap(p.px(5.))
                .pl(p.px(4.))
                .child(
                    text(assignment.column.clone())
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(p.fg_tertiary)
                        .w(p.px(90.)),
                )
                .child(
                    row()
                        .min_w(0.0)
                        .grow(1.0)
                        .px(p.px(6.))
                        .radius(p.px(3.))
                        .fill(p.accent_soft)
                        .child(
                            text(
                                assignment
                                    .value
                                    .value
                                    .clone()
                                    .unwrap_or_else(|| "NULL".to_owned()),
                            )
                            .font(TextStyle::new(p.px(11.), 400.).mono())
                            .color(p.accent),
                        ),
                ),
        );
    }
    block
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
