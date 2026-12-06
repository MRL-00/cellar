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

use super::{dialect_label, open_sql_in_query, pill};
use crate::assets::{COPY, DATABASE, FILE_TEXT, INDEX, SEARCH, TABLE, TREE, TYPE_KEY, TYPE_LINK};
use crate::state::CellarApp;
use crate::theme::CellarPalette;
use cellar_app_core::model::TabKind;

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
            .w_full()
            .padding(p.px(12.))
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
        .padding(p.px(8.))
        .gap(p.px(6.))
        .child(
            row()
                .key("structure-header")
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .px(p.px(2.))
                .pb(p.px(4.))
                .border(1.0, p.border_divider)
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
        .child(indexes_list(&table, p))
        .child(foreign_keys_list(&table, p))
        .child(
            rune::col()
                .key("structure-ddl-card")
                .w_full()
                .radius(p.px(4.))
                .border(1.0, p.border)
                .child(
                    row()
                        .key("structure-ddl-header")
                        .w_full()
                        .h(p.px(26.))
                        .items_center()
                        .gap(p.px(6.))
                        .px(p.px(8.))
                        .fill(p.panel_raised)
                        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
                        .child(icon(&FILE_TEXT, p.px(11.)).color(p.fg_muted).a11y_hidden())
                        .child(
                            text("Generated DDL")
                                .font(TextStyle::new(p.px(11.), 600.))
                                .color(p.fg_secondary),
                        )
                        .child(pill("CREATE TABLE", p.fg_muted, p.panel_muted, p))
                        .child(el().grow(1.0))
                        .child(
                            text("cellar-schema-diff")
                                .font(TextStyle::new(p.px(9.5), 400.).mono())
                                .color(p.fg_muted),
                        )
                        .child(copy_ddl_button(ddl.clone(), p)),
                )
                .child(
                    rune::col()
                        .key("structure-ddl")
                        .w_full()
                        .padding(p.px(8.))
                        .fill(p.inset)
                        .child(text(ddl).font(k.ty.mono).color(p.fg).wrap()),
                ),
        );
    body = body.child(el().h(p.px(2.)));
    body
}

/// The `Copy DDL` button on the DDL card header.
fn copy_ddl_button(ddl: String, p: &CellarPalette) -> El {
    row()
        .key("structure-copy-ddl")
        .h(p.px(20.))
        .px(p.px(6.))
        .center()
        .gap(p.px(4.))
        .radius(p.px(4.))
        .border(1.0, p.border)
        .fill(p.panel)
        .hover_fill(p.menu_hover)
        .on_press_tx(move |_app: &mut CellarApp, tx| tx.copy(ddl.clone()))
        .child(icon(&COPY, p.px(10.)).color(p.fg_muted).a11y_hidden())
        .child(
            text("Copy DDL")
                .font(TextStyle::new(p.px(10.5), 500.))
                .color(p.fg_secondary),
        )
}

/// Columns: name, type badge, nullability, default, and key badges.
fn columns_table(table: &Table, p: &CellarPalette) -> El {
    let fk_columns = table
        .foreign_keys
        .iter()
        .flat_map(|foreign_key| foreign_key.columns.iter().cloned())
        .collect::<Vec<_>>();
    let widths = [220.0_f32, 170.0, 84.0, 190.0, 96.0];
    let mut header = row()
        .key("structure-columns-header")
        .w_full()
        .h(p.px(22.))
        .items_center()
        .fill(p.panel_muted)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border);
    for (label, width) in ["column", "type", "nullable", "default", "keys"]
        .into_iter()
        .zip(widths)
    {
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

    let mut rows = rune::col().w_full().child(header);
    for column in &table.columns {
        let pk = column.is_primary_key || table.primary_key.contains(&column.name);
        let fk = fk_columns.contains(&column.name);
        rows = rows.child(
            row()
                .key(format!("structure-column-{}", column.name))
                .w_full()
                .h(p.px(22.))
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
                .hover_fill(p.menu_hover)
                .child(
                    row()
                        .w(p.px(widths[0]))
                        .h_full()
                        .px(p.px(6.))
                        .items_center()
                        .gap(p.px(4.))
                        .children(
                            pk.then(|| icon(&TYPE_KEY, p.px(10.)).color(p.warn).a11y_hidden()),
                        )
                        .children(
                            fk.then(|| icon(&TYPE_LINK, p.px(10.)).color(p.accent).a11y_hidden()),
                        )
                        .child(
                            text(column.name.clone())
                                .font(TextStyle::new(p.px(11.5), 500.).mono())
                                .color(p.fg),
                        ),
                )
                .child(
                    row()
                        .w(p.px(widths[1]))
                        .h_full()
                        .px(p.px(6.))
                        .items_center()
                        .child(pill(
                            column.data_type.clone(),
                            p.fg_secondary,
                            p.panel_muted,
                            p,
                        )),
                )
                .child(
                    row()
                        .w(p.px(widths[2]))
                        .h_full()
                        .px(p.px(6.))
                        .items_center()
                        .children(
                            (!column.nullable).then(|| pill("not null", p.warn, p.warn_soft, p)),
                        )
                        .children(column.nullable.then(|| {
                            text("null")
                                .font(TextStyle::new(p.px(10.5), 400.))
                                .color(p.fg_muted)
                        })),
                )
                .child(
                    row()
                        .w(p.px(widths[3]))
                        .h_full()
                        .px(p.px(6.))
                        .items_center()
                        .child(
                            text(column.default.clone().unwrap_or_else(|| "—".into()))
                                .font(TextStyle::new(p.px(10.5), 400.).mono())
                                .color(if column.default.is_some() {
                                    p.fg_secondary
                                } else {
                                    p.fg_disabled
                                }),
                        ),
                )
                .child(
                    row()
                        .w(p.px(widths[4]))
                        .h_full()
                        .px(p.px(6.))
                        .items_center()
                        .gap(p.px(3.))
                        .children(pk.then(|| pill("PK", p.warn, p.warn_soft, p)))
                        .children(fk.then(|| pill("FK", p.accent, p.accent_soft, p))),
                ),
        );
    }
    if table.columns.is_empty() {
        rows = rows.child(
            row().h(p.px(24.)).px(p.px(6.)).items_center().child(
                text("No columns introspected")
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_muted),
            ),
        );
    }
    rune::col()
        .key("structure-columns")
        .w_full()
        .radius(p.px(4.))
        .border(1.0, p.border)
        .child(rows)
}

/// Indexes section: one bordered row per index with its column list and badges.
fn indexes_list(table: &Table, p: &CellarPalette) -> El {
    let mut section = rune::col()
        .key("structure-indexes")
        .w_full()
        .radius(p.px(4.))
        .border(1.0, p.border)
        .child(section_header("Indexes", table.indexes.len(), &INDEX, p));
    if table.indexes.is_empty() {
        return section.child(
            row().h(p.px(22.)).px(p.px(8.)).items_center().child(
                text("No indexes")
                    .font(TextStyle::new(p.px(10.5), 400.))
                    .color(p.fg_muted),
            ),
        );
    }
    for index in table.indexes.iter().take(24) {
        let mut line = row()
            .key(format!("structure-index-{}", index.name))
            .w_full()
            .h(p.px(22.))
            .items_center()
            .gap(p.px(6.))
            .px(p.px(8.))
            .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
            .hover_fill(p.menu_hover)
            .child(
                text(index.name.clone())
                    .font(TextStyle::new(p.px(11.), 400.).mono())
                    .color(p.fg_secondary),
            )
            .child(
                text(index.columns.join(", "))
                    .font(TextStyle::new(p.px(10.), 400.).mono())
                    .color(p.fg_muted),
            )
            .child(el().grow(1.0));
        if index.unique {
            line = line.child(pill("unique", p.insert, p.insert_soft, p));
        }
        if index.primary {
            line = line.child(pill("primary", p.warn, p.warn_soft, p));
        }
        section = section.child(line);
    }
    section
}

/// Foreign keys section: one bordered row per key with its reference arrow.
fn foreign_keys_list(table: &Table, p: &CellarPalette) -> El {
    let mut section = rune::col()
        .key("structure-foreign-keys")
        .w_full()
        .radius(p.px(4.))
        .border(1.0, p.border)
        .child(section_header(
            "Foreign keys",
            table.foreign_keys.len(),
            &TYPE_LINK,
            p,
        ));
    if table.foreign_keys.is_empty() {
        return section.child(
            row().h(p.px(22.)).px(p.px(8.)).items_center().child(
                text("No foreign keys")
                    .font(TextStyle::new(p.px(10.5), 400.))
                    .color(p.fg_muted),
            ),
        );
    }
    for foreign_key in table.foreign_keys.iter().take(24) {
        section = section.child(
            row()
                .key(format!("structure-fk-{}", foreign_key.name))
                .w_full()
                .h(p.px(22.))
                .items_center()
                .gap(p.px(6.))
                .px(p.px(8.))
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
                .hover_fill(p.menu_hover)
                .child(
                    text(foreign_key.name.clone())
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(p.fg_secondary),
                )
                .child(pill(
                    format!("({})", foreign_key.columns.join(", ")),
                    p.fg_secondary,
                    p.panel_muted,
                    p,
                ))
                .child(
                    text("→")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                )
                .child(
                    text(format!(
                        "{}.{}({})",
                        foreign_key.referenced_schema,
                        foreign_key.referenced_table,
                        foreign_key.referenced_columns.join(", ")
                    ))
                    .font(TextStyle::new(p.px(10.5), 400.).mono())
                    .color(p.accent),
                ),
        );
    }
    section
}

/// The shared section strip: icon, title, and a count pill.
fn section_header(
    title: &'static str,
    count: usize,
    glyph: &'static rune::Icon,
    p: &CellarPalette,
) -> El {
    row()
        .w_full()
        .h(p.px(24.))
        .items_center()
        .gap(p.px(6.))
        .px(p.px(8.))
        .fill(p.panel_raised)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(icon(glyph, p.px(11.)).color(p.fg_muted).a11y_hidden())
        .child(
            text(title)
                .font(TextStyle::new(p.px(11.), 600.))
                .color(p.fg_secondary),
        )
        .child(
            text(count.to_string())
                .font(TextStyle::new(p.px(10.), 400.).mono())
                .color(p.fg_muted),
        )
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
        return rune::col().key("usages-body").w_full().child(
            super::bottom_panel_views::empty_state(
                &SEARCH,
                "Find usages",
                "Run “Find usages” on a table or column to list the views, routines, \
                 triggers, and constraints that reference it.",
                p,
                k,
            ),
        );
    };
    let object = state
        .column_name
        .as_ref()
        .map(|column| format!("{}.{}", state.object_name, column))
        .unwrap_or_else(|| state.object_name.clone());
    let mut body = rune::col()
        .key("usages-body")
        .w_full()
        .padding(p.px(8.))
        .gap(p.px(4.))
        .child(
            row()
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
                })),
        );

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
