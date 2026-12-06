//! ER diagram canvas and the schema comparison workspace.

use super::*;

/// An ER diagram tab.
pub fn render_er_diagram(app: &CellarApp, tab_id: &str) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let Some(view) = app.er_views.get(tab_id) else {
        return placeholder("Diagram", "Loading the schema graph…", p, k);
    };
    if let Some(error) = &view.error {
        return placeholder("Diagram", error, p, k);
    }
    let mut canvas = col()
        .key("er-canvas")
        .grow(1.0)
        .min_h(0.0)
        .padding(p.px(12.))
        .gap(p.px(8.))
        .fill(p.inset);
    if view.nodes.is_empty() {
        canvas = canvas.center().child(
            text("No tables in this diagram")
                .font(k.ty.ui)
                .color(p.fg_muted),
        );
    }
    for node in view.nodes.iter().take(200) {
        canvas = canvas.child(
            col()
                .key(format!("er-node-{}", node.id))
                .w(p.px(220.))
                .radius(p.px(6.))
                .border(1.0, p.border_strong)
                .fill(p.panel)
                .child(
                    row()
                        .h(p.px(22.))
                        .px(p.px(8.))
                        .items_center()
                        .fill(p.panel_muted)
                        .child(
                            text(format!("{}.{}", node.schema, node.name))
                                .font(TextStyle::new(p.px(11.5), 500.))
                                .color(p.fg),
                        ),
                )
                .children(node.columns.iter().take(24).map(|column| {
                    row().h(p.px(18.)).px(p.px(8.)).items_center().child(
                        text(column.clone()).font(k.ty.mono).color(
                            if node.primary_key.contains(column) {
                                p.accent
                            } else {
                                p.fg_secondary
                            },
                        ),
                    )
                })),
        );
    }
    col()
        .key("er-workspace")
        .grow(1.0)
        .min_h(0.0)
        .fill(p.bg)
        .child(
            row()
                .h(p.row_height)
                .px(p.px(8.))
                .items_center()
                .gap(p.px(8.))
                .fill(p.panel)
                .child(icon(&DIFF, p.px(12.)).color(p.fg_muted).a11y_hidden())
                .child(
                    text(format!(
                        "{} tables · {} edges",
                        view.nodes.len(),
                        view.edges.len()
                    ))
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_secondary),
                ),
        )
        .child(canvas)
}

/// A schema comparison tab: statement list plus the generated migration script.
pub fn render_schema_compare(app: &CellarApp, tab_id: &str) -> El {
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
            .unwrap_or_else(|| "Comparing…".into());
        return placeholder("Schema compare", &message, p, k);
    };
    let numeric_id = tab_id.parse::<u64>().unwrap_or(0);
    let summary = &comparison.diff.summary;
    let mut statements = col().key("compare-statements").w(p.px(360.)).gap(p.px(2.));
    for statement in comparison.statements.iter().take(200) {
        let id = statement.id.clone();
        statements = statements.child(
            row()
                .key(format!("statement-{id}"))
                .h(p.px(22.))
                .px(p.px(6.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(3.))
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    if let Some(view) = app.compare_views.get_mut(&tab_key(numeric_id)) {
                        if view.selected_statements.contains(&id) {
                            view.selected_statements.remove(&id);
                        } else {
                            view.selected_statements.insert(id.clone());
                        }
                    }
                })
                .child(icon(&COMMIT, p.px(10.)).color(p.fg_muted).a11y_hidden())
                .child(
                    text(format!("{} — {}", statement.object, statement.description))
                        .font(k.ty.mono)
                        .color(p.fg_secondary),
                ),
        );
    }

    col()
        .key("compare-workspace")
        .grow(1.0)
        .min_h(0.0)
        .fill(p.bg)
        .child(
            row()
                .h(p.row_height)
                .px(p.px(8.))
                .items_center()
                .gap(p.px(10.))
                .fill(p.panel)
                .child(
                    text(format!(
                        "+{} ~{} -{}",
                        summary.tables_added, summary.tables_modified, summary.tables_removed
                    ))
                    .font(TextStyle::new(p.px(11.), 500.))
                    .color(p.fg_secondary),
                )
                .child(el().grow(1.0))
                .child(
                    row()
                        .key("compare-apply")
                        .h(p.px(20.))
                        .px(p.px(6.))
                        .center()
                        .radius(p.px(4.))
                        .fill(p.panel_raised)
                        .hover_fill(p.menu_hover)
                        .on_press(move |app: &mut CellarApp| {
                            if let Some(view) = app.compare_views.get_mut(&tab_key(numeric_id)) {
                                view.confirming = true;
                            }
                        })
                        .child(
                            text("Apply to source")
                                .font(TextStyle::new(p.px(11.), 500.))
                                .color(p.fg),
                        ),
                ),
        )
        .child(
            row()
                .grow(1.0)
                .min_h(0.0)
                .child(
                    col()
                        .w(p.px(360.))
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(rune::ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(statements),
                )
                .child(widgets::divider(p))
                .child(
                    col()
                        .grow(1.0)
                        .min_h(0.0)
                        .padding(p.px(8.))
                        .fill(p.inset)
                        .scroll(rune::ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(
                            text(view.migration_sql.text.clone())
                                .font(k.ty.mono)
                                .color(p.fg),
                        ),
                ),
        )
}
