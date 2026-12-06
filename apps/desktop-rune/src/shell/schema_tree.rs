//! The schema tree under an expanded connection: databases, schemas, tables and
//! views, plus a table's columns, indexes, and foreign keys. Rows are keyboard
//! navigable and right-clickable.

use std::rc::Rc;

use cellar_app_core::model::{ConnectionState, SchemaNode, TabKind, TableTarget};
use cellar_core::driver::ConnectionConfig;
use cellar_core::schema::{Table, View};
use rune::{Color, El, TextStyle, col, icon, row, text};

use crate::assets::{
    CHEVRON_DOWN, CHEVRON_RIGHT, DATABASE, EYE, FOLDER, FOLDER_OPEN, INDEX, SCHEMA, TABLE, TREE,
    TYPE_LINK, TYPE_TEXT,
};
use crate::state::CellarApp;
use crate::state::modals;
use crate::theme::CellarPalette;

use super::commands;

/// One rendered tree row.
enum Kind {
    Database {
        node: SchemaNode,
        visible: usize,
        total: usize,
        expanded: bool,
        connection_id: String,
        database: String,
    },
    Schema {
        node: SchemaNode,
        tables: usize,
        views: usize,
        expanded: bool,
        connection_id: String,
        database: String,
        schema: String,
    },
    Group {
        node: SchemaNode,
        label: &'static str,
        count: usize,
        expanded: bool,
    },
    Relation {
        target: TableTarget,
        node: SchemaNode,
        expanded: bool,
        active: bool,
        row_count: Option<u64>,
        foreign_keys: usize,
        view: bool,
    },
    Info {
        icon: &'static rune::Icon,
        tint: Color,
        label: String,
        meta: String,
        primary: bool,
    },
}

struct Row {
    key: Option<String>,
    depth: f32,
    kind: Kind,
}

pub fn render(app: &CellarApp, config: &ConnectionConfig, p: &CellarPalette) -> El {
    let connection_id = config.id.as_str();
    let databases = app.model.databases(connection_id);
    let mut tree = col()
        .key(format!("schema-tree-{connection_id}"))
        .w_full()
        .pl(p.px(4.))
        .pb(p.px(2.));

    if databases.is_empty() {
        let (message, tint) = match app.model.connection_state(connection_id) {
            ConnectionState::Connecting | ConnectionState::Disconnecting => {
                ("loading schemas…", p.fg_muted)
            }
            ConnectionState::Error(_) => ("Connection failed", p.warn),
            ConnectionState::Connected => ("No schemas", p.fg_muted),
            ConnectionState::Disconnected => ("Connect to browse schemas", p.fg_muted),
        };
        return tree.child(
            text(message)
                .font(TextStyle::new(p.px(11.), 400.))
                .color(tint)
                .pl(p.px(26.))
                .py(p.px(3.)),
        );
    }

    let rows = collect(app, config, p);
    let keys: Rc<Vec<String>> = Rc::new(
        rows.iter()
            .filter_map(|row| row.key.clone())
            .collect::<Vec<_>>(),
    );
    for (index, row) in rows.iter().enumerate() {
        tree = tree.child(render_row(app, p, row, keys.clone(), index));
    }
    tree
}

fn collect(app: &CellarApp, config: &ConnectionConfig, p: &CellarPalette) -> Vec<Row> {
    let connection_id = config.id.as_str();
    let mut rows = Vec::new();
    for database in app.model.databases(connection_id) {
        let visible = commands::visible_schemas(app, connection_id, database);
        let node = SchemaNode::Database {
            connection_id: connection_id.to_owned(),
            database: database.name.clone(),
        };
        let expanded = app.model.node_expanded(&node);
        rows.push(Row {
            key: Some(format!("tree-db-{connection_id}-{}", database.name)),
            depth: 0.0,
            kind: Kind::Database {
                node,
                visible: visible.len(),
                total: database.schemas.len(),
                expanded,
                connection_id: connection_id.to_owned(),
                database: database.name.clone(),
            },
        });
        if !expanded {
            continue;
        }
        for schema in visible {
            let schema_node = SchemaNode::Schema {
                connection_id: connection_id.to_owned(),
                database: database.name.clone(),
                schema: schema.name.clone(),
            };
            let schema_expanded = app.model.node_expanded(&schema_node);
            rows.push(Row {
                key: Some(format!(
                    "tree-schema-{connection_id}-{}-{}",
                    database.name, schema.name
                )),
                depth: 1.0,
                kind: Kind::Schema {
                    node: schema_node,
                    tables: schema.tables.len(),
                    views: schema.views.len(),
                    expanded: schema_expanded,
                    connection_id: connection_id.to_owned(),
                    database: database.name.clone(),
                    schema: schema.name.clone(),
                },
            });
            if !schema_expanded {
                continue;
            }
            for (kind, label, count) in [
                ("tables", "tables", schema.tables.len()),
                ("views", "views", schema.views.len()),
            ] {
                if count == 0 {
                    continue;
                }
                let node = SchemaNode::Group {
                    connection_id: connection_id.to_owned(),
                    database: database.name.clone(),
                    schema: schema.name.clone(),
                    kind,
                };
                let group_expanded = app.model.node_expanded(&node);
                rows.push(Row {
                    key: Some(format!(
                        "tree-group-{connection_id}-{}-{}-{kind}",
                        database.name, schema.name
                    )),
                    depth: 2.0,
                    kind: Kind::Group {
                        node,
                        label,
                        count,
                        expanded: group_expanded,
                    },
                });
                if !group_expanded {
                    continue;
                }
                if kind == "tables" {
                    for table in &schema.tables {
                        push_table(
                            app,
                            &mut rows,
                            connection_id,
                            database.name.as_str(),
                            &schema.name,
                            table,
                            p,
                        );
                    }
                } else {
                    for view in &schema.views {
                        push_view(
                            app,
                            &mut rows,
                            connection_id,
                            database.name.as_str(),
                            &schema.name,
                            view,
                            p,
                        );
                    }
                }
            }
        }
    }
    rows
}

#[allow(clippy::too_many_arguments)]
fn push_table(
    app: &CellarApp,
    rows: &mut Vec<Row>,
    connection_id: &str,
    database: &str,
    schema: &str,
    table: &Table,
    p: &CellarPalette,
) {
    let target = TableTarget {
        connection_id: connection_id.to_owned(),
        database: database.to_owned(),
        schema: schema.to_owned(),
        table: table.name.clone(),
    };
    let node = SchemaNode::relation(&target);
    let expanded = app.model.node_expanded(&node);
    rows.push(Row {
        key: Some(format!(
            "tree-table-{connection_id}-{database}-{schema}-{}",
            table.name
        )),
        depth: 3.0,
        kind: Kind::Relation {
            target,
            node: node.clone(),
            expanded,
            active: relation_is_active(app, connection_id, database, schema, &table.name),
            row_count: table.row_count,
            foreign_keys: table.foreign_keys.len(),
            view: false,
        },
    });
    if !expanded {
        return;
    }
    let foreign_columns: Vec<&str> = table
        .foreign_keys
        .iter()
        .flat_map(|foreign_key| foreign_key.columns.iter().map(String::as_str))
        .collect();
    for column in &table.columns {
        let (path, token) = cellar_app_core::grid::row_format::column_type_icon(
            &column.data_type,
            column.is_primary_key,
            foreign_columns.contains(&column.name.as_str()),
        );
        rows.push(Row {
            key: None,
            depth: 4.0,
            kind: Kind::Info {
                icon: crate::assets::icon(path).unwrap_or(&TYPE_TEXT),
                tint: token_color(token, p),
                label: column.name.clone(),
                meta: column.data_type.to_lowercase(),
                primary: column.is_primary_key,
            },
        });
    }
    for index in &table.indexes {
        rows.push(Row {
            key: None,
            depth: 4.0,
            kind: Kind::Info {
                icon: &INDEX,
                tint: if index.primary {
                    p.warn
                } else if index.unique {
                    p.accent
                } else {
                    p.fg_muted
                },
                label: index.name.clone(),
                meta: if index.primary {
                    "primary key".into()
                } else if index.unique {
                    "unique".into()
                } else {
                    "index".into()
                },
                primary: index.primary,
            },
        });
    }
    for foreign_key in &table.foreign_keys {
        rows.push(Row {
            key: None,
            depth: 4.0,
            kind: Kind::Info {
                icon: &TYPE_LINK,
                tint: p.accent,
                label: foreign_key.name.clone(),
                meta: format!(
                    "→ {}.{}({})",
                    foreign_key.referenced_schema,
                    foreign_key.referenced_table,
                    foreign_key.referenced_columns.join(", ")
                ),
                primary: false,
            },
        });
    }
}

fn push_view(
    app: &CellarApp,
    rows: &mut Vec<Row>,
    connection_id: &str,
    database: &str,
    schema: &str,
    view: &View,
    _p: &CellarPalette,
) {
    let target = TableTarget {
        connection_id: connection_id.to_owned(),
        database: database.to_owned(),
        schema: schema.to_owned(),
        table: view.name.clone(),
    };
    let node = SchemaNode::relation(&target);
    rows.push(Row {
        key: Some(format!(
            "tree-view-{connection_id}-{database}-{schema}-{}",
            view.name
        )),
        depth: 3.0,
        kind: Kind::Relation {
            target,
            node,
            expanded: false,
            active: relation_is_active(app, connection_id, database, schema, &view.name),
            row_count: None,
            foreign_keys: 0,
            view: true,
        },
    });
}

fn relation_is_active(
    app: &CellarApp,
    connection_id: &str,
    database: &str,
    schema: &str,
    table: &str,
) -> bool {
    app.model.active_tab().is_some_and(|tab| {
        matches!(
            &tab.kind,
            TabKind::Table { target, .. }
                if target.connection_id == connection_id
                    && target.database == database
                    && target.schema == schema
                    && target.table == table
        )
    })
}

fn render_row(
    app: &CellarApp,
    p: &CellarPalette,
    node_row: &Row,
    keys: Rc<Vec<String>>,
    index: usize,
) -> El {
    let indent = p.px(18. + node_row.depth * 12.);

    match &node_row.kind {
        Kind::Info {
            icon: glyph,
            tint,
            label,
            meta,
            primary,
        } => row()
            .w_full()
            .h(p.px(22.))
            .pl(indent + p.px(12.))
            .pr(p.px(6.))
            .items_center()
            .gap(p.px(4.))
            .a11y_hidden()
            .child(
                row()
                    .size(p.px(12.), p.px(12.))
                    .shrink_by(0.0)
                    .center()
                    .child(icon(glyph, p.px(10.)).color(*tint).a11y_hidden()),
            )
            .child(
                text(label.clone())
                    .font(TextStyle::new(p.px(10.5), 400.).mono())
                    .color(if *primary {
                        p.fg_secondary
                    } else {
                        p.fg_tertiary
                    })
                    .truncate()
                    .min_w(0.0)
                    .grow(1.0),
            )
            .child(
                text(meta.clone())
                    .font(TextStyle::new(p.px(10.), 400.).mono())
                    .color(p.fg_muted)
                    .shrink_by(0.0),
            ),
        Kind::Database {
            node,
            visible,
            total,
            expanded,
            connection_id,
            database,
        } => {
            let meta_label = if *total == 0 {
                "—".to_owned()
            } else if visible == total {
                format!("{total} schemas")
            } else {
                format!("{visible}/{total} schemas")
            };
            let mut element = tree_row(p, indent, node_row, index)
                .hover_group()
                .child(twisty(app, *expanded, true))
                .child(
                    icon(&DATABASE, p.px(12.))
                        .color(p.fg_tertiary)
                        .a11y_hidden(),
                )
                .child(
                    text(database.clone())
                        .font(TextStyle::new(p.px(11.5), 500.))
                        .color(p.fg_secondary)
                        .truncate()
                        .min_w(0.0)
                        .grow(1.0),
                )
                .child(meta(p, meta_label));
            if *total > 0 {
                element = element.child(
                    row()
                        .key(format!("schema-visibility-{connection_id}-{database}"))
                        .size(p.px(18.), p.px(18.))
                        .center()
                        .radius(p.px(3.))
                        .group_opacity(0.0, 1.0)
                        .hover_fill(p.panel_raised)
                        .cursor(rune::Cursor::Pointer)
                        .help("Choose visible schemas")
                        .on_press({
                            let connection_id = connection_id.clone();
                            let database = database.clone();
                            move |app: &mut CellarApp| {
                                commands::open_schema_visibility(app, &connection_id, &database);
                            }
                        })
                        .child(icon(&EYE, p.px(11.)).color(p.fg_tertiary).a11y_hidden()),
                );
            }
            wire(element, node.clone(), None, *expanded, keys, index).on_secondary_press({
                let connection_id = connection_id.clone();
                let database = database.clone();
                move |app: &mut CellarApp, point, _tx| {
                    app.modals.menus.schema = Some(modals::SchemaMenuState {
                        connection_id: connection_id.clone(),
                        database: database.clone(),
                        schema: None,
                        x: point.x,
                        y: point.y,
                    });
                }
            })
        }
        Kind::Schema {
            node,
            tables,
            views,
            expanded,
            connection_id,
            database,
            schema,
        } => {
            let element = tree_row(p, indent, node_row, index)
                .child(twisty(app, *expanded, true))
                .child(icon(&SCHEMA, p.px(12.)).color(p.fg_tertiary).a11y_hidden())
                .child(
                    text(schema.clone())
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_secondary)
                        .truncate()
                        .min_w(0.0)
                        .grow(1.0),
                )
                .child(meta(p, format!("{tables} tables · {views} views")));
            wire(element, node.clone(), None, *expanded, keys, index).on_secondary_press({
                let connection_id = connection_id.clone();
                let database = database.clone();
                let schema = schema.clone();
                move |app: &mut CellarApp, point, _tx| {
                    app.modals.menus.schema = Some(modals::SchemaMenuState {
                        connection_id: connection_id.clone(),
                        database: database.clone(),
                        schema: Some(schema.clone()),
                        x: point.x,
                        y: point.y,
                    });
                }
            })
        }
        Kind::Group {
            node,
            label,
            count,
            expanded,
        } => {
            let element = tree_row(p, indent, node_row, index)
                .child(twisty(app, *expanded, true))
                .child(
                    icon(if *expanded { &FOLDER_OPEN } else { &FOLDER }, p.px(12.))
                        .color(p.fg_tertiary)
                        .a11y_hidden(),
                )
                .child(
                    text(*label)
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_tertiary)
                        .truncate()
                        .min_w(0.0)
                        .grow(1.0),
                )
                .child(meta(p, count.to_string()));
            wire(element, node.clone(), None, *expanded, keys, index)
        }
        Kind::Relation {
            target,
            node,
            expanded,
            active,
            row_count,
            foreign_keys,
            view,
        } => {
            let mut element = tree_row(p, indent, node_row, index)
                .child(twisty(app, *expanded, false))
                .child(
                    icon(if *view { &TREE } else { &TABLE }, p.px(11.))
                        .color(if *active { p.accent } else { p.fg_secondary })
                        .a11y_hidden(),
                )
                .child(
                    text(target.table.clone())
                        .font(TextStyle::new(p.px(11.5), 400.).mono())
                        .color(if *active { p.accent } else { p.fg_secondary })
                        .truncate()
                        .min_w(0.0)
                        .grow(1.0),
                );
            if let Some(count) = row_count {
                element = element.child(meta(p, format_row_count(*count)));
            }
            if *foreign_keys > 0 {
                element = element.child(pill(p, format!("fk·{foreign_keys}")));
            }
            if *active {
                element = element.fill(p.accent_soft).hover_fill(p.accent_soft);
            }
            let wire_node = node.clone();
            wire(
                element,
                wire_node,
                Some(target.clone()),
                *expanded,
                keys,
                index,
            )
            .on_secondary_press({
                let target = target.clone();
                move |app: &mut CellarApp, point, _tx| {
                    app.modals.menus.table = Some(modals::TableMenuState {
                        target: target.clone(),
                        x: point.x,
                        y: point.y,
                    });
                }
            })
        }
    }
}

/// A focusable, keyed tree row.
fn tree_row(p: &CellarPalette, indent: f32, node_row: &Row, index: usize) -> El {
    row()
        .key(
            node_row
                .key
                .clone()
                .unwrap_or_else(|| format!("tree-row-{index}")),
        )
        .w_full()
        .h(p.px(22.))
        .min_w(0.0)
        .pl(indent)
        .pr(p.px(6.))
        .items_center()
        .gap(p.px(4.))
        .radius(p.px(3.))
        .cursor(rune::Cursor::Pointer)
        .focusable(true)
        .tab_index(0)
        .hover_fill(p.panel_muted)
}

/// Metadata or a count on a tree row: never shrinks, so the label beside it
/// truncates instead.
fn meta(p: &CellarPalette, label: impl Into<String>) -> El {
    text(label.into())
        .font(TextStyle::new(p.px(10.5), 500.))
        .color(p.fg_muted)
        .pr(p.px(4.))
        .shrink_by(0.0)
}

fn pill(p: &CellarPalette, label: impl Into<String>) -> El {
    row()
        .h(p.px(14.))
        .px(p.px(4.))
        .center()
        .radius(p.px(3.))
        .fill(p.panel_muted)
        .shrink_by(0.0)
        .child(
            text(label.into())
                .font(TextStyle::new(p.px(10.), 400.))
                .color(p.fg_muted),
        )
}

/// Maps the shared grid colour tokens onto the shell palette so a column's
/// glyph in the tree matches its header in the grid.
fn token_color(token: cellar_app_core::grid::ColorToken, p: &CellarPalette) -> Color {
    use cellar_app_core::grid::ColorToken as T;
    match token {
        T::Panel => p.panel,
        T::PanelMuted => p.panel_muted,
        T::PanelRaised => p.panel_raised,
        T::Fg => p.fg,
        T::FgSecondary => p.fg_secondary,
        T::FgMuted => p.fg_muted,
        T::Accent => p.accent,
        T::AccentSoft => p.accent_soft,
        T::AccentFg => p.accent_fg,
        T::Insert => p.insert,
        T::InsertSoft => p.insert_soft,
        T::UpdateSoft => p.update_soft,
        T::DeleteSoft => p.delete_soft,
        T::Prod => p.prod,
        T::Warn => p.warn,
        T::WarnSoft => p.warn_soft,
        T::GridLine => p.grid_line,
        T::BorderDivider => p.border_divider,
    }
}

/// Click-to-toggle and the arrow/activate keys for one tree node.
fn wire(
    element: El,
    node: SchemaNode,
    open: Option<TableTarget>,
    _expanded: bool,
    keys: Rc<Vec<String>>,
    index: usize,
) -> El {
    let click_node = node.clone();
    let right_node = node.clone();
    let left_node = node.clone();
    let enter_node = node.clone();
    let focus_keys = keys;
    let key_open = open.clone();
    element
        .on_press(move |app: &mut CellarApp| match &open {
            Some(target) => commands::open_table(app, target.clone()),
            None => app.model.toggle_node(click_node.clone()),
        })
        .on_key(
            move |app: &mut CellarApp, event: &rune::KeyEvent, tx: &mut rune::Tx| {
                use rune::Key;
                match &event.key {
                    Key::Down => {
                        if let Some(next) = focus_keys.get(index + 1) {
                            tx.focus(next.clone(), true);
                            app.sidebar.focused_node = Some(next.clone());
                        }
                        true
                    }
                    Key::Up => {
                        if index > 0
                            && let Some(previous) = focus_keys.get(index - 1)
                        {
                            tx.focus(previous.clone(), true);
                            app.sidebar.focused_node = Some(previous.clone());
                        }
                        true
                    }
                    Key::Right => {
                        if !app.model.node_expanded(&right_node) {
                            app.model.toggle_node(right_node.clone());
                        }
                        true
                    }
                    Key::Left => {
                        if app.model.node_expanded(&left_node) {
                            app.model.toggle_node(left_node.clone());
                        }
                        true
                    }
                    Key::Enter => {
                        match &key_open {
                            Some(target) => commands::open_table(app, target.clone()),
                            None => app.model.toggle_node(enter_node.clone()),
                        }
                        true
                    }
                    Key::Text(text) if text == " " => {
                        match &key_open {
                            Some(target) => commands::open_table(app, target.clone()),
                            None => app.model.toggle_node(enter_node.clone()),
                        }
                        true
                    }
                    _ => false,
                }
            },
        )
}

fn format_row_count(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f64 / 1_000.)
    } else {
        count.to_string()
    }
}

/// The chevron a tree row shows when it can expand.
fn twisty(app: &CellarApp, expanded: bool, has_children: bool) -> El {
    let p = &app.theme.palette;
    row()
        .size(p.px(12.), p.px(12.))
        .shrink_by(0.0)
        .center()
        .children(has_children.then(|| {
            icon(
                if expanded {
                    &CHEVRON_DOWN
                } else {
                    &CHEVRON_RIGHT
                },
                p.px(9.),
            )
            .color(p.fg_muted)
            .a11y_hidden()
        }))
}

/// The schema row key for one table, shared with tests.
pub fn table_key(connection_id: &str, database: &str, schema: &str, table: &str) -> String {
    format!("tree-table-{connection_id}-{database}-{schema}-{table}")
}
