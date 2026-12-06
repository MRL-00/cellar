//! The Structure and Find Usages tabs.
//!
//! Structure reads the active table's introspected metadata straight from
//! [`cellar_app_core::model::AppModel`] and renders columns, indexes, foreign
//! keys, and a generated `CREATE TABLE` preview. The DDL comes from
//! `cellar-schema-diff`'s typed migration builder (an empty schema diffed
//! against the live table), so the preview quotes identifiers for the tab's
//! dialect exactly like a real migration would.

use cellar_app_core::domain::schema_compare_helpers::dialect_for;
use cellar_core::driver::Engine;
use cellar_core::schema::{Schema, Table, UsageKind};
use rune::{Color, El, TextStyle, el, icon, row, text};

use super::{dialect_label, hairline, icon_action, open_sql_in_query, pill, placeholder};
use crate::assets::{COPY, DATABASE, FILE_TEXT, INDEX, SEARCH, TABLE, TREE, TYPE_KEY, TYPE_LINK};
use crate::state::CellarApp;
use crate::theme::CellarPalette;
use cellar_app_core::model::TabKind;

/// Row height for the column table.
fn row_h(p: &CellarPalette) -> f32 {
    p.px(20.)
}

/// The table the Structure tab describes: its connection, database, schema,
/// and introspected metadata.
pub(super) fn active_table(app: &CellarApp) -> Option<(String, String, Table, Engine)> {
    let target = match &app.model.active_tab()?.kind {
        TabKind::Table { target, .. } => target.clone(),
        _ => return None,
    };
    let engine = app
        .connection(&target.connection_id)
        .map_or(Engine::Postgres, |config| config.engine);
    let table = app
        .model
        .databases(&target.connection_id)
        .iter()
        .find(|database| database.name == target.database)
        .and_then(|database| {
            database
                .schemas
                .iter()
                .find(|schema| schema.name == target.schema)
        })
        .and_then(|schema| {
            schema
                .tables
                .iter()
                .find(|table| table.name == target.table)
        })
        .cloned()?;
    Some((target.connection_id, target.database, table, engine))
}

/// The Structure tab body.
pub(super) fn structure_panel(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let Some((connection_id, database, table, engine)) = active_table(app) else {
        return rune::col()
            .key("structure-empty")
            .gap(p.px(4.))
            .child(
                text("No table selected")
                    .font(TextStyle::new(p.px(12.), 500.))
                    .color(p.fg_secondary),
            )
            .child(
                text("Open a table tab to inspect its columns, indexes, and foreign keys.")
                    .font(k.ty.ui)
                    .color(p.fg_muted)
                    .wrap(),
            );
    };
    let _ = connection_id;
    let schema = table.schema.clone();
    let ddl = table_ddl(&table, &schema, engine);

    let mut body = rune::col()
        .key("structure-panel")
        .w_full()
        .gap(p.px(6.))
        .child(
            row()
                .key("structure-header")
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .child(icon(&TABLE, p.px(12.)).color(p.accent).a11y_hidden())
                .child(
                    text(format!("{database}.{}.{}", schema, table.name))
                        .font(TextStyle::new(p.px(12.), 600.).mono())
                        .color(p.fg),
                )
                .child(pill(
                    dialect_label(engine),
                    p.fg_secondary,
                    p.panel_muted,
                    p,
                ))
                .children(table.row_count.map(|count| {
                    text(format!(
                        "{} rows",
                        cellar_app_core::domain::bottom_panel_helpers::format_number(count)
                    ))
                    .font(TextStyle::new(p.px(10.5), 400.).mono())
                    .color(p.fg_muted)
                }))
                .child(el().grow(1.0))
                .child(
                    text(format!("{} columns", table.columns.len()))
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.fg_muted),
                ),
        )
        .child(columns_table(&table, p))
        .child(hairline(p))
        .child(indexes_list(&table, p))
        .child(hairline(p))
        .child(foreign_keys_list(&table, p))
        .child(hairline(p))
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .child(
                    text("Generated DDL")
                        .font(TextStyle::new(p.px(11.), 600.))
                        .color(p.fg_secondary),
                )
                .child(el().grow(1.0))
                .child(
                    text("cellar-schema-diff")
                        .font(TextStyle::new(p.px(9.5), 400.).mono())
                        .color(p.fg_muted),
                )
                .child(
                    icon_action("structure-copy-ddl", &COPY, p)
                        .children(std::iter::empty::<El>())
                        .on_press_tx({
                            let ddl = ddl.clone();
                            move |_app: &mut CellarApp, tx| tx.copy(ddl.clone())
                        }),
                ),
        )
        .child(
            rune::col()
                .key("structure-ddl")
                .w_full()
                .padding(p.px(8.))
                .radius(p.px(4.))
                .border(1.0, p.border)
                .fill(p.inset)
                .child(text(ddl).font(k.ty.mono).color(p.fg).wrap()),
        );
    body = body.child(el().h(p.px(2.)));
    body
}

/// Columns: name, type, nullability, default, and key badges.
fn columns_table(table: &Table, p: &CellarPalette) -> El {
    let fk_columns = table
        .foreign_keys
        .iter()
        .flat_map(|foreign_key| foreign_key.columns.iter().cloned())
        .collect::<Vec<_>>();
    let mut header = row()
        .key("structure-columns-header")
        .w_full()
        .h(row_h(p))
        .items_center()
        .fill(p.panel_muted);
    for (label, width) in [
        ("column", 200.0),
        ("type", 150.0),
        ("nullable", 80.0),
        ("default", 160.0),
        ("keys", 90.0),
    ] {
        header = header.child(
            row()
                .w(p.px(width))
                .h_full()
                .px(p.px(6.))
                .items_center()
                .child(
                    text(label)
                        .font(TextStyle::new(p.px(10.), 600.))
                        .color(p.fg_muted),
                ),
        );
    }
    let mut rows = rune::col().key("structure-columns").w_full().child(header);
    for column in &table.columns {
        let pk = column.is_primary_key || table.primary_key.contains(&column.name);
        let fk = fk_columns.contains(&column.name);
        let mut line = row()
            .key(format!("structure-column-{}", column.name))
            .w_full()
            .h(row_h(p))
            .items_center()
            .hover_fill(p.menu_hover)
            .child(
                row()
                    .w(p.px(200.))
                    .h_full()
                    .px(p.px(6.))
                    .items_center()
                    .gap(p.px(4.))
                    .children(pk.then(|| icon(&TYPE_KEY, p.px(10.)).color(p.accent).a11y_hidden()))
                    .children(fk.then(|| icon(&TYPE_LINK, p.px(10.)).color(p.insert).a11y_hidden()))
                    .child(
                        text(column.name.clone())
                            .font(TextStyle::new(p.px(11.5), 500.).mono())
                            .color(p.fg),
                    ),
            )
            .child(
                row()
                    .w(p.px(150.))
                    .h_full()
                    .px(p.px(6.))
                    .items_center()
                    .child(
                        text(column.data_type.clone())
                            .font(TextStyle::new(p.px(11.), 400.).mono())
                            .color(p.fg_secondary),
                    ),
            )
            .child(
                row()
                    .w(p.px(80.))
                    .h_full()
                    .px(p.px(6.))
                    .items_center()
                    .child(
                        text(if column.nullable { "null" } else { "not null" })
                            .font(TextStyle::new(p.px(10.5), 400.))
                            .color(if column.nullable {
                                p.fg_muted
                            } else {
                                p.fg_secondary
                            }),
                    ),
            )
            .child(
                row()
                    .w(p.px(160.))
                    .h_full()
                    .px(p.px(6.))
                    .items_center()
                    .child(
                        text(column.default.clone().unwrap_or_else(|| "—".into()))
                            .font(TextStyle::new(p.px(10.5), 400.).mono())
                            .color(p.fg_muted),
                    ),
            )
            .child(
                row()
                    .w(p.px(90.))
                    .h_full()
                    .px(p.px(6.))
                    .items_center()
                    .gap(p.px(3.))
                    .children(pk.then(|| pill("PK", p.accent, p.accent_soft, p)))
                    .children(fk.then(|| pill("FK", p.insert, p.insert_soft, p))),
            );
        line = line.on_press(|_app: &mut CellarApp| {});
        rows = rows.child(line);
    }
    rows
}

fn indexes_list(table: &Table, p: &CellarPalette) -> El {
    let mut list = row()
        .w_full()
        .items_center()
        .gap(p.px(6.))
        .child(icon(&INDEX, p.px(11.)).color(p.fg_muted).a11y_hidden())
        .child(
            text("Indexes")
                .font(TextStyle::new(p.px(11.), 600.))
                .color(p.fg_secondary),
        )
        .child(
            text(format!("{}", table.indexes.len()))
                .font(TextStyle::new(p.px(10.), 400.).mono())
                .color(p.fg_muted),
        );
    if table.indexes.is_empty() {
        return list.child(
            text("none")
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.fg_muted),
        );
    }
    for index in table.indexes.iter().take(24) {
        let mut badge = row()
            .h(p.px(18.))
            .px(p.px(5.))
            .center()
            .gap(p.px(4.))
            .radius(p.px(3.))
            .border(1.0, p.border)
            .fill(p.panel_muted)
            .child(
                text(index.name.clone())
                    .font(TextStyle::new(p.px(10.), 400.).mono())
                    .color(p.fg_secondary),
            )
            .child(
                text(index.columns.join(", "))
                    .font(TextStyle::new(p.px(9.5), 400.).mono())
                    .color(p.fg_muted),
            );
        if index.unique {
            badge = badge.child(pill("unique", p.fg_muted, p.panel_raised, p));
        }
        if index.primary {
            badge = badge.child(pill("pk", p.accent, p.accent_soft, p));
        }
        list = list.child(badge);
    }
    list
}

fn foreign_keys_list(table: &Table, p: &CellarPalette) -> El {
    let mut list = rune::col().w_full().gap(p.px(2.)).child(
        row()
            .items_center()
            .gap(p.px(6.))
            .child(icon(&TYPE_LINK, p.px(11.)).color(p.fg_muted).a11y_hidden())
            .child(
                text("Foreign keys")
                    .font(TextStyle::new(p.px(11.), 600.))
                    .color(p.fg_secondary),
            )
            .child(
                text(format!("{}", table.foreign_keys.len()))
                    .font(TextStyle::new(p.px(10.), 400.).mono())
                    .color(p.fg_muted),
            ),
    );
    if table.foreign_keys.is_empty() {
        return list.child(
            text("none")
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.fg_muted),
        );
    }
    for foreign_key in table.foreign_keys.iter().take(24) {
        list = list.child(
            row()
                .key(format!("structure-fk-{}", foreign_key.name))
                .items_center()
                .gap(p.px(6.))
                .child(
                    text(foreign_key.name.clone())
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(p.fg_muted),
                )
                .child(
                    text(format!(
                        "({}) → {}.{}({})",
                        foreign_key.columns.join(", "),
                        foreign_key.referenced_schema,
                        foreign_key.referenced_table,
                        foreign_key.referenced_columns.join(", ")
                    ))
                    .font(TextStyle::new(p.px(10.5), 400.).mono())
                    .color(p.fg_secondary),
                ),
        );
    }
    list
}

/// `CREATE TABLE` DDL for one table, built by the typed migration builder.
fn table_ddl(table: &Table, schema: &str, engine: Engine) -> String {
    let dialect = dialect_for(Some(engine));
    let empty = Schema {
        name: schema.to_owned(),
        tables: Vec::new(),
        views: Vec::new(),
    };
    let current = Schema {
        name: schema.to_owned(),
        tables: vec![table.clone()],
        views: Vec::new(),
    };
    let diff = cellar_schema_diff::diff_schemas(&empty, &current, "empty", "current");
    let statements = cellar_schema_diff::build_migration(&diff, schema, dialect);
    let script = cellar_schema_diff::assemble_script(&statements, dialect, false);
    script
        .lines()
        .filter(|line| !line.starts_with("-- Cellar schema migration"))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// The Find Usages tab body.
pub(super) fn find_usages_panel(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let Some(state) = app.bottom.find_usages.as_ref() else {
        return placeholder(
            "Find usages",
            "Run “Find usages” on a table or column to list the views, routines, triggers, \
             and constraints that reference it.",
            p,
            k,
        );
    };
    let object = state
        .column_name
        .as_ref()
        .map(|column| format!("{}.{}", state.object_name, column))
        .unwrap_or_else(|| state.object_name.clone());
    let mut body = row()
        .key("usages-header")
        .w_full()
        .items_center()
        .gap(p.px(6.))
        .pb(p.px(4.))
        .child(icon(&SEARCH, p.px(12.)).color(p.accent).a11y_hidden())
        .child(
            text(format!("References to {object}"))
                .font(TextStyle::new(p.px(11.5), 600.))
                .color(p.fg),
        )
        .child(pill(
            format!("{} found", state.results.len()),
            p.fg_muted,
            p.panel_muted,
            p,
        ))
        .child(el().grow(1.0))
        .children(state.loading.then(|| {
            text("searching…")
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.accent)
        }));

    if let Some(error) = &state.error {
        body = body.child(text(error.clone()).font(k.ty.mono).color(p.prod).wrap());
        return body;
    }
    if state.results.is_empty() && !state.loading {
        body = body.child(
            text("No references found in this database.")
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        );
        return body;
    }

    let mut list = rune::col().key("usages-list").w_full().gap(p.px(1.));
    for (index, usage) in state.results.iter().take(120).enumerate() {
        let definition = usage.definition.clone();
        let target = usage.name.clone();
        list = list.child(
            row()
                .key(format!("usage-{index}"))
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .px(p.px(4.))
                .py(p.px(2.))
                .radius(p.px(3.))
                .hover_fill(p.menu_hover)
                .child(
                    icon(usage_icon(usage.kind), p.px(11.))
                        .color(usage_color(usage.kind, p))
                        .a11y_hidden(),
                )
                .child(pill(
                    usage_kind(usage.kind),
                    usage_color(usage.kind, p),
                    p.panel_muted,
                    p,
                ))
                .child(
                    text(format!("{}.{}", usage.schema, target))
                        .font(TextStyle::new(p.px(11.), 500.).mono())
                        .color(p.fg),
                )
                .children(usage.on_table.as_ref().map(|table| {
                    text(format!("on {table}"))
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(p.fg_muted)
                }))
                .child(
                    text(format!("line {}", usage.line))
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(p.fg_muted),
                )
                .child(el().grow(1.0))
                .child(
                    text(usage.snippet.clone())
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(p.fg_secondary),
                )
                .on_press(move |app: &mut CellarApp| {
                    open_sql_in_query(app, format!("-- {target}\n{definition}"));
                }),
        );
    }
    body.child(list)
}

fn usage_icon(kind: UsageKind) -> &'static rune::Icon {
    match kind {
        UsageKind::View | UsageKind::MaterializedView => &TREE,
        UsageKind::Function | UsageKind::Procedure => &FILE_TEXT,
        UsageKind::Trigger | UsageKind::Constraint => &DATABASE,
    }
}

fn usage_color(kind: UsageKind, p: &CellarPalette) -> Color {
    match kind {
        UsageKind::View | UsageKind::MaterializedView => p.accent,
        UsageKind::Function | UsageKind::Procedure => p.fg_secondary,
        UsageKind::Trigger | UsageKind::Constraint => p.insert,
    }
}

fn usage_kind(kind: UsageKind) -> &'static str {
    match kind {
        UsageKind::View => "view",
        UsageKind::MaterializedView => "matview",
        UsageKind::Function => "fn",
        UsageKind::Procedure => "proc",
        UsageKind::Trigger => "trigger",
        UsageKind::Constraint => "constraint",
    }
}
