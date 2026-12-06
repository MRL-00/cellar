//! The schema comparison workspace: an interactive diff tree beside the
//! generated migration script.

use cellar_app_core::domain::bottom_panel_helpers::format_number;
use cellar_app_core::domain::schema_compare_helpers::{column_text, status_label, visible_columns};
use cellar_schema_diff::{ChangeStatus, SchemaComparison, TableDiff};
use rune::{El, TextStyle, el, icon, row, text};
use rune_kit::{CodeEditor, Kit};

use super::{action, action_tx, hairline, open_sql_in_query, pill, placeholder, view_state};
use crate::assets::{CHEVRON_DOWN, CHEVRON_RIGHT, COMMIT, COPY, DIFF, EDIT, PLAY, REFRESH};
use crate::state::CellarApp;
use crate::state::workspace_ui::tab_key;
use crate::theme::CellarPalette;
use cellar_app_core::model::TabKind;

/// Change-filter flags for the diff tree.
pub(super) const FILTER_ADDED: &str = "compare-filter-added";
pub(super) const FILTER_REMOVED: &str = "compare-filter-removed";
pub(super) const FILTER_CHANGED: &str = "compare-filter-changed";

/// A schema comparison tab.
pub(super) fn schema_compare(app: &CellarApp, tab_id: &str) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let Some(view) = app.compare_views.get(tab_id) else {
        return placeholder("Schema compare", "Comparing…", p, k);
    };
    let Some(comparison) = view.comparison.as_ref() else {
        let message = view
            .message
            .as_ref()
            .map(|message| match message {
                Ok(text) => text.clone(),
                Err(error) => error.clone(),
            })
            .unwrap_or_else(|| "Comparing schemas…".into());
        return placeholder("Schema compare", &message, p, k);
    };
    let numeric_id = tab_id.parse::<u64>().unwrap_or(0);
    let config = compare_config(app, numeric_id);

    let header = header(app, comparison, config.clone(), numeric_id, p);
    let filters = filters(app, comparison, p);
    let tree = diff_tree(app, comparison, numeric_id, tab_id, p);
    let preview = preview(app, numeric_id, tab_id, k, p);

    rune::col()
        .key("compare-workspace")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .fill(p.bg)
        .child(header)
        .child(filters)
        .child(hairline(p))
        .child(
            row()
                .key("compare-split")
                .w_full()
                .grow(1.0)
                .min_w(0.0)
                .min_h(0.0)
                .child(
                    rune::col()
                        .key("compare-tree")
                        .w(p.px(380.))
                        .min_w(p.px(320.))
                        .max_w(p.px(460.))
                        .min_h(0.0)
                        .padding(p.px(6.))
                        .scroll(rune::ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(tree),
                )
                .child(el().w(1.).h_full().fill(p.border_divider))
                .child(preview),
        )
}

fn compare_config(
    app: &CellarApp,
    tab_id: u64,
) -> Option<cellar_app_core::model::SchemaCompareConfig> {
    app.model.tabs().iter().find_map(|tab| {
        if tab.id != tab_id {
            return None;
        }
        match &tab.kind {
            TabKind::SchemaCompare { config, .. } => Some(config.clone()),
            _ => None,
        }
    })
}

fn header(
    app: &CellarApp,
    comparison: &SchemaComparison,
    config: Option<cellar_app_core::model::SchemaCompareConfig>,
    tab_id: u64,
    p: &CellarPalette,
) -> El {
    let summary = &comparison.diff.summary;
    let run_config = config.clone();
    let swap_config = config.clone();
    let mut actions = row().items_center().gap(p.px(4.));
    actions = actions.child(action(
        row()
            .key("compare-run")
            .h(p.px(22.))
            .px(p.px(7.))
            .center()
            .gap(p.px(4.))
            .radius(p.px(4.))
            .border(1.0, p.border)
            .fill(p.panel_raised)
            .hover_fill(p.menu_hover)
            .child(icon(&REFRESH, p.px(11.)).color(p.fg_muted).a11y_hidden())
            .child(
                text("Run")
                    .font(TextStyle::new(p.px(11.), 500.))
                    .color(p.fg_secondary),
            ),
        run_config.is_some(),
        move |app: &mut CellarApp| {
            if let Some(config) = run_config.clone() {
                app.spawn_schema_compare(tab_id, config);
            }
        },
    ));
    actions = actions.child(action(
        row()
            .key("compare-swap")
            .h(p.px(22.))
            .px(p.px(7.))
            .center()
            .gap(p.px(4.))
            .radius(p.px(4.))
            .border(1.0, p.border)
            .hover_fill(p.menu_hover)
            .child(icon(&DIFF, p.px(11.)).color(p.fg_muted).a11y_hidden())
            .child(
                text("Swap")
                    .font(TextStyle::new(p.px(11.), 500.))
                    .color(p.fg_secondary),
            ),
        swap_config.is_some(),
        move |app: &mut CellarApp| {
            let Some(config) = swap_config.clone() else {
                return;
            };
            let swapped = cellar_app_core::model::SchemaCompareConfig {
                source: config.target.clone(),
                target: config.source.clone(),
            };
            let (new_tab, _) = app.model.open_schema_compare(swapped.clone());
            app.spawn_schema_compare(new_tab, swapped);
        },
    ));
    actions = actions.child(action(
        row()
            .key("compare-open-dialog")
            .h(p.px(22.))
            .px(p.px(7.))
            .center()
            .gap(p.px(4.))
            .radius(p.px(4.))
            .border(1.0, p.border)
            .hover_fill(p.menu_hover)
            .child(
                text("Open dialog")
                    .font(TextStyle::new(p.px(11.), 500.))
                    .color(p.fg_secondary),
            ),
        true,
        |app: &mut CellarApp| {
            app.modals.schema_compare = Some(crate::state::modals::SchemaCompareDialogState::new());
        },
    ));
    let statements = comparison.statements.len();
    let source = comparison.diff.source_label.clone();
    actions = actions.child(action(
        row()
            .key("compare-apply")
            .h(p.px(22.))
            .px(p.px(7.))
            .center()
            .gap(p.px(4.))
            .radius(p.px(4.))
            .fill(p.panel_raised)
            .hover_fill(p.menu_hover)
            .child(icon(&COMMIT, p.px(11.)).color(p.fg_muted).a11y_hidden())
            .child(
                text("Apply to source")
                    .font(TextStyle::new(p.px(11.), 500.))
                    .color(p.fg),
            ),
        !comparison.statements.is_empty(),
        move |app: &mut CellarApp| {
            let mut dialog = crate::state::modals::ConfirmDialogState::new(
                "Apply migration to the source",
                format!(
                    "{statements} statement(s) run against {source}. This changes the live schema."
                ),
                "Apply migration",
                crate::state::modals::ConfirmAction::ApplyMigration(tab_id),
            );
            dialog.cancel_label = "Cancel".into();
            app.modals.confirm = Some(dialog);
            let _ = app;
        },
    ));
    let _ = app;

    rune::col()
        .key("compare-header")
        .w_full()
        .child(
            row()
                .key("compare-strip")
                .w_full()
                .h(p.px(30.))
                .items_center()
                .gap(p.px(6.))
                .px(p.px(8.))
                .fill(p.panel)
                .border(1.0, p.border_divider)
                .child(icon(&DIFF, p.px(13.)).color(p.accent).a11y_hidden())
                .child(
                    text("Schema compare")
                        .font(TextStyle::new(p.px(11.5), 600.))
                        .color(p.fg),
                )
                .child(
                    text(comparison.diff.source_label.clone())
                        .font(TextStyle::new(p.px(10.5), 400.).mono())
                        .color(p.fg_secondary),
                )
                .child(
                    text("→")
                        .font(TextStyle::new(p.px(10.5), 400.))
                        .color(p.fg_muted),
                )
                .child(
                    text(comparison.diff.target_label.clone())
                        .font(TextStyle::new(p.px(10.5), 400.).mono())
                        .color(p.accent),
                )
                .child(el().grow(1.0))
                .child(pill(
                    format!("{:?}", comparison.dialect).to_lowercase(),
                    p.fg_secondary,
                    p.panel_muted,
                    p,
                ))
                .child(actions),
        )
        .child(
            row()
                .key("compare-summary")
                .w_full()
                .h(p.px(26.))
                .items_center()
                .gap(p.px(6.))
                .px(p.px(8.))
                .fill(p.panel)
                .border(1.0, p.border_divider)
                .child(pill(
                    format!("+{} added", summary.tables_added + summary.views_added),
                    p.insert,
                    p.insert_soft,
                    p,
                ))
                .child(pill(
                    format!(
                        "~{} changed",
                        summary.tables_modified + summary.views_modified
                    ),
                    p.warn,
                    p.update_soft,
                    p,
                ))
                .child(pill(
                    format!(
                        "-{} removed",
                        summary.tables_removed + summary.views_removed
                    ),
                    p.prod,
                    p.delete_soft,
                    p,
                ))
                .child(
                    text(format!(
                        "{} unchanged tables · {} statements",
                        format_number(u64::from(summary.tables_unchanged)),
                        comparison.statements.len()
                    ))
                    .font(TextStyle::new(p.px(10.5), 400.))
                    .color(p.fg_muted),
                )
                .child(el().grow(1.0)),
        )
}

/// The change-filter pills: All, Added, Removed, Changed.
fn filters(app: &CellarApp, comparison: &SchemaComparison, p: &CellarPalette) -> El {
    let summary = &comparison.diff.summary;
    let added = usize::try_from(summary.tables_added + summary.views_added).unwrap_or(0);
    let removed = usize::try_from(summary.tables_removed + summary.views_removed).unwrap_or(0);
    let changed = usize::try_from(summary.tables_modified + summary.views_modified).unwrap_or(0);
    let any = view_state::flag(FILTER_ADDED)
        || view_state::flag(FILTER_REMOVED)
        || view_state::flag(FILTER_CHANGED);
    let mut row = row()
        .key("compare-filters")
        .w_full()
        .items_center()
        .gap(p.px(4.))
        .px(p.px(8.))
        .py(p.px(4.))
        .fill(p.panel);
    row = row.child(filter_pill(
        "compare-filter-all",
        "All",
        usize::MAX,
        !any,
        p,
        || {
            view_state::set_flag(FILTER_ADDED, false);
            view_state::set_flag(FILTER_REMOVED, false);
            view_state::set_flag(FILTER_CHANGED, false);
        },
    ));
    row = row.child(filter_pill(
        "compare-filter-added",
        "Added",
        added,
        view_state::flag(FILTER_ADDED),
        p,
        || view_state::toggle_flag(FILTER_ADDED),
    ));
    row = row.child(filter_pill(
        "compare-filter-removed",
        "Removed",
        removed,
        view_state::flag(FILTER_REMOVED),
        p,
        || view_state::toggle_flag(FILTER_REMOVED),
    ));
    row = row.child(filter_pill(
        "compare-filter-changed",
        "Changed",
        changed,
        view_state::flag(FILTER_CHANGED),
        p,
        || view_state::toggle_flag(FILTER_CHANGED),
    ));
    let _ = app;
    row
}

fn filter_pill(
    key: &'static str,
    label: &'static str,
    count: usize,
    active: bool,
    p: &CellarPalette,
    toggle: impl Fn() + 'static,
) -> El {
    row()
        .key(key)
        .h(p.px(20.))
        .px(p.px(7.))
        .center()
        .gap(p.px(4.))
        .radius(p.px(10.))
        .border(1.0, if active { p.accent } else { p.border })
        .fill(if active { p.accent_soft } else { p.panel_muted })
        .hover_fill(p.menu_hover)
        .on_press(move |_app: &mut CellarApp| toggle())
        .child(
            text(label)
                .font(TextStyle::new(p.px(10.5), 500.))
                .color(if active { p.fg } else { p.fg_tertiary }),
        )
        .child(
            text(if count == usize::MAX {
                String::new()
            } else {
                count.to_string()
            })
            .font(TextStyle::new(p.px(9.5), 500.).mono())
            .color(p.fg_muted),
        )
}

/// The left-hand diff tree: tables and views, expandable to changed columns,
/// indexes, and foreign keys.
fn diff_tree(
    app: &CellarApp,
    comparison: &SchemaComparison,
    tab_id: u64,
    tab_key_string: &str,
    p: &CellarPalette,
) -> El {
    let mut tree = rune::col()
        .key("compare-tree-list")
        .w_full()
        .gap(p.px(1.))
        .child(
            row()
                .items_center()
                .gap(p.px(6.))
                .pb(p.px(4.))
                .child(icon(&DIFF, p.px(11.)).color(p.fg_muted).a11y_hidden())
                .child(
                    text("Differences")
                        .font(TextStyle::new(p.px(11.), 600.))
                        .color(p.fg_secondary),
                )
                .child(
                    text(format!(
                        "{} tables · {} views",
                        comparison.diff.tables.len(),
                        comparison.diff.views.len()
                    ))
                    .font(TextStyle::new(p.px(10.), 400.))
                    .color(p.fg_muted),
                ),
        );
    let mut shown = 0usize;
    for table in &comparison.diff.tables {
        if !passes_filter(table.status) {
            continue;
        }
        shown += 1;
        tree = tree.child(table_row(app, table, tab_id, tab_key_string, p));
    }
    for view in &comparison.diff.views {
        if view.status == ChangeStatus::Unchanged || !passes_filter(view.status) {
            continue;
        }
        shown += 1;
        tree = tree.child(
            row()
                .key(format!("compare-view-{}", view.name))
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .px(p.px(4.))
                .py(p.px(3.))
                .radius(p.px(3.))
                .hover_fill(p.menu_hover)
                .child(status_badge(view.status, p))
                .child(
                    text(view.name.clone())
                        .font(TextStyle::new(p.px(11.), 500.).mono())
                        .color(p.fg),
                )
                .child(
                    text("view")
                        .font(TextStyle::new(p.px(9.5), 400.))
                        .color(p.fg_muted),
                ),
        );
    }
    if shown == 0 {
        tree = tree.child(
            text("No differences match this filter.")
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        );
    }
    tree
}

fn passes_filter(status: ChangeStatus) -> bool {
    let any = view_state::flag(FILTER_ADDED)
        || view_state::flag(FILTER_REMOVED)
        || view_state::flag(FILTER_CHANGED);
    if !any {
        return status != ChangeStatus::Unchanged;
    }
    (view_state::flag(FILTER_ADDED) && status == ChangeStatus::Added)
        || (view_state::flag(FILTER_REMOVED) && status == ChangeStatus::Removed)
        || (view_state::flag(FILTER_CHANGED) && status == ChangeStatus::Modified)
}

fn status_badge(status: ChangeStatus, p: &CellarPalette) -> El {
    let (fg, bg) = match status {
        ChangeStatus::Added => (p.insert, p.insert_soft),
        ChangeStatus::Removed => (p.prod, p.delete_soft),
        ChangeStatus::Modified => (p.warn, p.update_soft),
        ChangeStatus::Unchanged => (p.fg_muted, p.panel_muted),
    };
    row()
        .w(p.px(38.))
        .h(p.px(16.))
        .center()
        .radius(p.px(3.))
        .fill(bg)
        .child(
            text(status_label(status))
                .font(TextStyle::new(p.px(9.5), 600.).mono())
                .color(fg),
        )
}

fn table_row(
    app: &CellarApp,
    table: &TableDiff,
    tab_id: u64,
    tab_key_string: &str,
    p: &CellarPalette,
) -> El {
    let expanded = app
        .compare_views
        .get(tab_key_string)
        .is_some_and(|view| view.expanded.contains(&table.name));
    let name = table.name.clone();
    let toggle_name = table.name.clone();
    let key = tab_key_string.to_owned();
    let line = row()
        .key(format!("compare-table-{}", table.name))
        .w_full()
        .items_center()
        .gap(p.px(6.))
        .px(p.px(4.))
        .py(p.px(3.))
        .radius(p.px(3.))
        .hover_fill(p.menu_hover)
        .on_press(move |app: &mut CellarApp| {
            if let Some(view) = app.compare_views.get_mut(&key)
                && !view.expanded.remove(&toggle_name)
            {
                view.expanded.insert(toggle_name.clone());
            }
        })
        .child(
            icon(
                if expanded {
                    &CHEVRON_DOWN
                } else {
                    &CHEVRON_RIGHT
                },
                p.px(10.),
            )
            .color(p.fg_muted)
            .a11y_hidden(),
        )
        .child(status_badge(table.status, p))
        .child(
            text(table.name.clone())
                .font(TextStyle::new(p.px(11.5), 500.).mono())
                .color(p.fg),
        )
        .child(el().grow(1.0))
        .child(
            text(format!(
                "{} col · {} idx · {} fk",
                table.columns.len(),
                table.indexes.len(),
                table.foreign_keys.len()
            ))
            .font(TextStyle::new(p.px(9.5), 400.).mono())
            .color(p.fg_muted),
        )
        .child(
            row()
                .key(format!("compare-open-{}", table.name))
                .h(p.px(18.))
                .px(p.px(5.))
                .center()
                .radius(p.px(3.))
                .hover_fill(p.panel_raised)
                .on_press({
                    let name = name.clone();
                    move |app: &mut CellarApp| {
                        if let Some(config) = compare_config(app, tab_id) {
                            let _ = config;
                        }
                        let _ = &name;
                    }
                })
                .child(icon(&EDIT, p.px(10.)).color(p.fg_muted).a11y_hidden()),
        );
    if !expanded {
        return line;
    }
    let mut children = rune::col().w_full().gap(p.px(1.)).pl(p.px(24.));
    for column in visible_columns(table) {
        let text_value = column
            .target
            .as_ref()
            .or(column.source.as_ref())
            .map(column_text)
            .unwrap_or_else(|| column.name.clone());
        let detail = column.changes.join(", ");
        children = children.child(
            row()
                .key(format!("compare-column-{}-{}", table.name, column.name))
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .child(status_badge(column.status, p))
                .child(
                    text(text_value)
                        .font(TextStyle::new(p.px(10.5), 400.).mono())
                        .color(p.fg_secondary),
                )
                .children((!detail.is_empty()).then(|| {
                    text(detail)
                        .font(TextStyle::new(p.px(9.5), 400.))
                        .color(p.fg_muted)
                })),
        );
    }
    for index in table
        .indexes
        .iter()
        .filter(|index| index.status.is_change())
    {
        children = children.child(tree_leaf(
            format!("compare-index-{}-{}", table.name, index.name),
            index.status,
            format!("index {}", index.name),
            p,
        ));
    }
    for foreign_key in table
        .foreign_keys
        .iter()
        .filter(|foreign_key| foreign_key.status.is_change())
    {
        children = children.child(tree_leaf(
            format!("compare-fk-{}-{}", table.name, foreign_key.name),
            foreign_key.status,
            format!("fk {}", foreign_key.name),
            p,
        ));
    }
    line.child(children)
}

fn tree_leaf(key: String, status: ChangeStatus, label: String, p: &CellarPalette) -> El {
    row()
        .key(key)
        .w_full()
        .items_center()
        .gap(p.px(6.))
        .child(status_badge(status, p))
        .child(
            text(label)
                .font(TextStyle::new(p.px(10.5), 400.).mono())
                .color(p.fg_secondary),
        )
}

/// The right-hand migration preview with Copy SQL and Open in Query.
fn preview(app: &CellarApp, tab_id: u64, tab_key_string: &str, k: &Kit, p: &CellarPalette) -> El {
    let Some(view) = app.compare_views.get(tab_key_string) else {
        return rune::col().grow(1.0).fill(p.inset);
    };
    let sql = view.migration_sql.text.clone();
    let key = tab_key_string.to_owned();
    let copy_sql = sql.clone();
    rune::col()
        .key("compare-preview")
        .grow(1.0)
        .min_h(0.0)
        .min_w(p.px(240.))
        .fill(p.inset)
        .child(
            row()
                .key("compare-preview-header")
                .h(p.px(26.))
                .items_center()
                .gap(p.px(6.))
                .px(p.px(8.))
                .fill(p.panel)
                .border(1.0, p.border_divider)
                .child(icon(&DIFF, p.px(11.)).color(p.fg_muted).a11y_hidden())
                .child(
                    text("Migration SQL")
                        .font(TextStyle::new(p.px(11.), 600.))
                        .color(p.fg_secondary),
                )
                .child(
                    text(format!("{} statements", view.selected_statements.len()))
                        .font(TextStyle::new(p.px(10.), 400.).mono())
                        .color(p.fg_muted),
                )
                .child(el().grow(1.0))
                .child(action_tx(
                    row()
                        .key("compare-copy-sql")
                        .h(p.px(20.))
                        .px(p.px(6.))
                        .center()
                        .gap(p.px(4.))
                        .radius(p.px(4.))
                        .hover_fill(p.panel_raised)
                        .child(icon(&COPY, p.px(10.)).color(p.fg_muted).a11y_hidden())
                        .child(
                            text("Copy SQL")
                                .font(TextStyle::new(p.px(10.5), 500.))
                                .color(p.fg_secondary),
                        ),
                    !sql.is_empty(),
                    move |_app: &mut CellarApp, tx| tx.copy(copy_sql.clone()),
                ))
                .child(action(
                    row()
                        .key("compare-open-query")
                        .h(p.px(20.))
                        .px(p.px(6.))
                        .center()
                        .gap(p.px(4.))
                        .radius(p.px(4.))
                        .hover_fill(p.panel_raised)
                        .child(icon(&PLAY, p.px(10.)).color(p.fg_muted).a11y_hidden())
                        .child(
                            text("Open in Query")
                                .font(TextStyle::new(p.px(10.5), 500.))
                                .color(p.fg_secondary),
                        ),
                    !sql.is_empty(),
                    move |app: &mut CellarApp| {
                        let sql = app
                            .compare_views
                            .get(&key)
                            .map(|view| view.migration_sql.text.clone())
                            .unwrap_or_default();
                        open_sql_in_query(app, sql);
                    },
                )),
        )
        .child(
            rune::col()
                .key("compare-preview-body")
                .grow(1.0)
                .min_h(0.0)
                .radius(p.px(4.))
                .border(1.0, p.border)
                .fill(p.inset)
                .padding(p.px(6.))
                .child(
                    CodeEditor::new(&view.migration_sql)
                        .language("sql")
                        .style(k.ty.mono)
                        .selection_color(p.selection)
                        .line_numbers(true)
                        .scroll_bar(true)
                        .read_only(true)
                        .on_edit(move |app: &mut CellarApp| {
                            &mut app
                                .compare_views
                                .entry(tab_key(tab_id))
                                .or_default()
                                .migration_sql
                        })
                        .build(k)
                        .key("compare-sql-editor"),
                ),
        )
}
