//! The AI drawer's schema context: the live chip count, the inspectable table
//! list, and the provider/model labels the header and composer share.
//!
//! The count is computed exactly as a send assembles it, from
//! [`cellar_app_core::domain::ai_context`] over [`CellarApp::model`], so the
//! chip shows the tables the next request would actually include.

use cellar_app_core::domain::ai_config::AiProvider;
use rune::{El, TextStyle, el, row, text};

use super::pill;
use crate::state::CellarApp;

/// One chip of the context strip: the kind (`schema`, `table`, `query`) and
/// the value the model would see.
pub(super) type AiContextChip = (String, String);

/// The chips the strip under the AI header shows, exactly as a send assembles
/// them, falling back to the preview kept from the last send.
pub(super) fn context_chips(app: &CellarApp) -> Vec<AiContextChip> {
    context_snapshot(app).chips
}

/// The inspectable schema context: the exact tables and columns sent.
pub(super) fn context_inspector(app: &CellarApp) -> Option<El> {
    if !app.ai.show_context_popover {
        return None;
    }
    let p = &app.theme.palette;
    let snapshot = context_snapshot(app);
    let mut panel = rune::col()
        .key("ai-context-panel")
        .w_full()
        .gap(p.px(3.))
        .px(p.px(10.))
        .py(p.px(6.))
        .max_h(p.px(260.))
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .fill(p.panel_muted)
        .border(1.0, p.border_divider);
    panel = panel.child(
        row()
            .items_center()
            .gap(p.px(4.))
            .pb(p.px(2.))
            .child(
                text("Schema context sent")
                    .font(TextStyle::new(p.px(10.5), 600.))
                    .color(p.fg_secondary),
            )
            .child(el().grow(1.0))
            .child(pill(
                format!("{} / 12 max", snapshot.tables.len()),
                p.fg_muted,
                p.panel_raised,
                p,
            )),
    );
    if snapshot.tables.is_empty() && snapshot.chips.is_empty() {
        panel = panel.child(
            text("No schema context yet — open a table or query tab first.")
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.fg_muted)
                .wrap(),
        );
    }
    for (kind, value) in &snapshot.chips {
        panel = panel.child(
            text(format!("{kind}: {value}"))
                .font(TextStyle::new(p.px(10.), 400.).mono())
                .color(p.fg_tertiary),
        );
    }
    for table in snapshot.tables.iter().take(12) {
        panel = panel.child(
            rune::col()
                .key(format!("ai-context-{}", table.name))
                .gap(p.px(1.))
                .child(
                    row()
                        .items_center()
                        .gap(p.px(4.))
                        .child(
                            row()
                                .size(p.px(4.), p.px(4.))
                                .radius(p.px(2.))
                                .fill(p.accent),
                        )
                        .child(
                            text(table.name.clone())
                                .font(TextStyle::new(p.px(10.5), 500.).mono())
                                .color(p.fg_secondary),
                        )
                        .child(
                            text(format!("{} cols", table.columns.len()))
                                .font(TextStyle::new(p.px(9.5), 400.))
                                .color(p.fg_muted),
                        ),
                ),
        );
        if table.columns.is_empty() {
            continue;
        }
        panel = panel.child(
            text(table.columns.join(", "))
                .font(TextStyle::new(p.px(9.5), 400.).mono())
                .color(p.fg_disabled)
                .wrap(),
        );
    }
    Some(panel)
}

// ---------------------------------------------------------------------------------------------
// Live schema context
// ---------------------------------------------------------------------------------------------

/// One table in the schema context the next request would send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AiTableContext {
    pub name: String,
    pub columns: Vec<String>,
}

/// The live context: which tables (and columns) and which chips.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct AiContextSnapshot {
    pub tables: Vec<AiTableContext>,
    pub chips: Vec<AiContextChip>,
}

/// The context for the active tab, computed exactly as a send would assemble it.
///
/// Falls back to the preview kept from the last send so the drawer still shows
/// what was sent when no table or connection is active any more.
pub(super) fn context_snapshot(app: &CellarApp) -> AiContextSnapshot {
    let sql = app
        .active_tab_id()
        .and_then(|id| app.query_editor(id))
        .map(|editor| editor.sql.text.clone());
    let (context, chips) =
        cellar_app_core::domain::ai_context::ai_context(&app.model, sql.as_deref());
    let mut tables = parse_context(&context);
    let mut chips = chips
        .iter()
        .map(|chip| (chip.kind.to_owned(), chip.value.clone()))
        .collect::<Vec<_>>();
    if tables.is_empty() {
        tables = parse_context(&app.ai.context_preview);
    }
    if chips.is_empty() {
        chips = app
            .ai
            .context_chips
            .iter()
            .map(|chip| split_chip(chip))
            .collect();
    }
    AiContextSnapshot {
        tables: tables.into_iter().take(12).collect(),
        chips,
    }
}

/// Split a persisted `kind: value` preview chip back into its two halves.
fn split_chip(chip: &str) -> AiContextChip {
    match chip.split_once(':') {
        Some((kind, value)) => (kind.trim().to_owned(), value.trim().to_owned()),
        None => ("context".to_owned(), chip.trim().to_owned()),
    }
}

/// The exact table names included in the context, in send order.
#[cfg(test)]
pub(super) fn context_tables(app: &CellarApp) -> Vec<String> {
    context_snapshot(app)
        .tables
        .into_iter()
        .map(|table| table.name)
        .collect()
}

/// Read `schema.table (columns)` blocks out of the assembled context text.
fn parse_context(context: &str) -> Vec<AiTableContext> {
    let mut tables = Vec::<AiTableContext>::new();
    let mut current: Option<AiTableContext> = None;
    for line in context.lines() {
        if let Some(single) = inline_table(line) {
            tables.push(single);
            continue;
        }
        if !line.starts_with(' ') && line.trim_end().ends_with(" (") {
            if let Some(done) = current.take() {
                tables.push(done);
            }
            current = Some(AiTableContext {
                name: line.trim_end_matches(" (").trim().to_owned(),
                columns: Vec::new(),
            });
            continue;
        }
        let Some(table) = current.as_mut() else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed == ")" {
            if let Some(done) = current.take() {
                tables.push(done);
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with("FK ") {
            continue;
        }
        table.columns.push(trimmed.trim_end_matches(',').to_owned());
    }
    if let Some(done) = current {
        tables.push(done);
    }
    tables
}

/// A one-line `schema.table(col type, col type)` entry, as scenes and past
/// fixture previews write them.
fn inline_table(line: &str) -> Option<AiTableContext> {
    if line.starts_with(' ') || !line.trim_end().ends_with(')') {
        return None;
    }
    let (name, rest) = line.split_once('(')?;
    let name = name.trim();
    if !name.contains('.') || name.contains(' ') {
        return None;
    }
    let inner = rest.trim_end().strip_suffix(')')?.trim();
    let columns = inner
        .split(", ")
        .map(str::trim)
        .filter(|column| !column.is_empty())
        .map(str::to_owned)
        .collect();
    Some(AiTableContext {
        name: name.to_owned(),
        columns,
    })
}

/// The provider's display name, as the header pill and composer show it.
pub(super) fn provider_label(provider: AiProvider) -> &'static str {
    match provider {
        AiProvider::Google => "Google",
        AiProvider::Openai => "OpenAI",
        AiProvider::Deepseek => "DeepSeek",
    }
}

/// The model the composer shows: the selected model's label, its id, or the
/// assistant's own `No model` until one is picked.
pub(super) fn model_label(app: &CellarApp) -> String {
    let selected = app
        .ai
        .config
        .model_id
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty());
    let Some(model) = selected else {
        return "No model".to_owned();
    };
    if let Some(listed) = app.ai.models.iter().find(|listed| listed.id == model) {
        return listed.label.clone();
    }
    model.to_owned()
}

#[cfg(test)]
mod tests {
    use super::{AiTableContext, inline_table, parse_context};

    #[test]
    fn assembled_context_blocks_yield_tables_and_columns() {
        let context = "Engine: postgres\nConnection: Local\nDatabase: app\nSchema: public\n\n\
public.users (\n  id int8 [pk],\n  email text [not null],\n  FK public.users(org_id) -> public.orgs(id)\n\
)\n\npublic.orgs (\n  id int8 [pk]\n)";
        assert_eq!(
            parse_context(context),
            vec![
                AiTableContext {
                    name: "public.users".into(),
                    columns: vec!["id int8 [pk]".into(), "email text [not null]".into()],
                },
                AiTableContext {
                    name: "public.orgs".into(),
                    columns: vec!["id int8 [pk]".into()],
                },
            ]
        );
    }

    #[test]
    fn one_line_previews_are_read_too() {
        assert_eq!(
            inline_table("public.orders(id uuid pk, total int4)"),
            Some(AiTableContext {
                name: "public.orders".into(),
                columns: vec!["id uuid pk".into(), "total int4".into()],
            })
        );
        assert_eq!(inline_table("Engine: postgres"), None);
    }
}
