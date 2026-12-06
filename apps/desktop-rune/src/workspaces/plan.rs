//! The execution-plan tab: an indented, collapsible plan tree with cost and
//! timing bars.

use cellar_core::query::{PlanMode, PlanNode, QueryPlan};
use rune::{El, TextStyle, el, icon, row, text};

use super::{action, hairline, pill, view_state};
use crate::assets::{CHEVRON_DOWN, CHEVRON_RIGHT, TREE, TRIANGLE_ALERT};
use crate::state::CellarApp;
use crate::theme::CellarPalette;

/// Deepest plan level rendered before the tree stops indenting.
const MAX_DEPTH: usize = 14;
/// Total nodes rendered before the tree truncates.
const MAX_NODES: usize = 300;

/// The execution-plan tab body.
pub(super) fn plan_panel(app: &CellarApp) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let Some(tab_id) = app.active_tab_id() else {
        return empty(
            "No active query",
            "Open a query tab and explain a statement to see its plan.",
            p,
        );
    };
    let toolbar = row()
        .key("plan-toolbar")
        .w_full()
        .items_center()
        .gap(p.px(6.))
        .pb(p.px(4.))
        .child(
            text("Execution plan")
                .font(TextStyle::new(p.px(11.5), 600.))
                .color(p.fg),
        )
        .child(pill(
            if app.bottom.plan_mode == PlanMode::Analyze {
                "analyze"
            } else {
                "estimate"
            },
            if app.bottom.plan_mode == PlanMode::Analyze {
                p.warn
            } else {
                p.fg_muted
            },
            if app.bottom.plan_mode == PlanMode::Analyze {
                p.warn_soft
            } else {
                p.panel_muted
            },
            p,
        ))
        .child(el().grow(1.0))
        .child(action(
            mini_button("plan-estimate", "Estimate", p),
            !app.bottom.plan_loading,
            move |app: &mut CellarApp| {
                app.spawn_explain_query(tab_id, PlanMode::Estimate);
            },
        ))
        .child(action(
            mini_button("plan-analyze", "Analyze", p),
            !app.bottom.plan_loading,
            move |app: &mut CellarApp| {
                app.spawn_explain_query(tab_id, PlanMode::Analyze);
            },
        ))
        .children(app.bottom.plan_loading.then(|| {
            row().items_center().gap(p.px(4.)).child(
                text("planning…")
                    .font(TextStyle::new(p.px(10.5), 400.))
                    .color(p.accent),
            )
        }));

    let mut body = rune::col().w_full().min_w(0.0).child(toolbar);
    if let Some(error) = &app.bottom.plan_error {
        body = body.child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .child(icon(&TRIANGLE_ALERT, p.px(12.)).color(p.prod).a11y_hidden())
                .child(text(error.clone()).font(k.ty.mono).color(p.prod).wrap()),
        );
        return body;
    }

    let Some(plan) = app.bottom.active_plan.as_ref() else {
        body = body.child(empty(
            "No plan yet",
            "Press Explain or Analyze in the query toolbar to inspect the statement.",
            p,
        ));
        return body;
    };

    body = body.child(plan_metrics(plan, p)).child(hairline(p));
    if plan.mode == PlanMode::Analyze {
        body = body.child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .px(p.px(8.))
                .py(p.px(4.))
                .radius(p.px(4.))
                .fill(p.warn_soft)
                .child(icon(&TRIANGLE_ALERT, p.px(12.)).color(p.warn).a11y_hidden())
                .child(
                    text(
                        "EXPLAIN ANALYZE executes the statement. Writes can change data, take \
                         locks, or trigger side effects.",
                    )
                    .font(TextStyle::new(p.px(11.), 400.))
                    .color(p.fg_secondary)
                    .wrap(),
                ),
        );
    }
    let max_cost = plan
        .root
        .total_cost
        .unwrap_or(0.)
        .max(plan.root.actual_total_time_ms.unwrap_or(0.));
    let mut seen = 0usize;
    body = body.child(plan_node(
        &plan.root,
        &format!("plan:{tab_id}:root"),
        0,
        max_cost,
        &mut seen,
        p,
    ));
    body
}

fn plan_metrics(plan: &QueryPlan, p: &CellarPalette) -> El {
    let mut metrics = row().w_full().items_center().gap(p.px(6.)).pb(p.px(6.));
    for (label, value, warn) in [
        (
            "planning",
            format_ms(plan.planning_time_ms),
            plan.mode == PlanMode::Analyze,
        ),
        (
            "execution",
            format_ms(plan.execution_time_ms),
            plan.mode == PlanMode::Analyze,
        ),
        ("round trip", format!("{} ms", plan.duration_ms), false),
        (
            "engine",
            plan.database
                .as_ref()
                .map(|database| format!("{} · {database}", plan.engine))
                .unwrap_or_else(|| plan.engine.clone()),
            false,
        ),
    ] {
        metrics = metrics.child(
            rune::col()
                .grow(1.0)
                .gap(p.px(1.))
                .px(p.px(8.))
                .py(p.px(4.))
                .radius(p.px(4.))
                .border(1.0, p.border)
                .fill(p.panel)
                .child(
                    text(label.to_uppercase())
                        .font(TextStyle::new(p.px(9.5), 500.))
                        .color(p.fg_muted),
                )
                .child(
                    text(value)
                        .font(TextStyle::new(p.px(11.5), 400.).mono())
                        .color(if warn { p.warn } else { p.fg_secondary }),
                ),
        );
    }
    metrics
}

/// One plan node: header line, metric line with bars, then its children.
fn plan_node(
    node: &PlanNode,
    path: &str,
    depth: usize,
    max_cost: f64,
    seen: &mut usize,
    p: &CellarPalette,
) -> El {
    if *seen >= MAX_NODES || depth > MAX_DEPTH {
        return row().child(
            text("…")
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        );
    }
    *seen += 1;
    let collapsed = view_state::collapsed(path);
    let has_children = !node.children.is_empty();
    let heat = if max_cost > 0.0 {
        (node.total_cost.unwrap_or(0.0) / max_cost).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let heat_bar = heat as f32;
    let relation = node.relation_name.as_ref().map(|name| {
        node.schema_name
            .as_ref()
            .map_or_else(|| name.clone(), |schema| format!("{schema}.{name}"))
    });
    let toggle_path = path.to_owned();

    let mut header = row()
        .key(format!("plan-node-{path}"))
        .w_full()
        .items_center()
        .gap(p.px(6.))
        .pl(p.px(2. + depth as f32 * 14.))
        .py(p.px(2.))
        .hover_fill(p.menu_hover)
        .child(if has_children {
            icon(
                if collapsed {
                    &CHEVRON_RIGHT
                } else {
                    &CHEVRON_DOWN
                },
                p.px(10.),
            )
            .color(p.fg_muted)
            .a11y_hidden()
        } else {
            el().w(p.px(10.))
        })
        .child(
            text(node.node_type.clone())
                .font(TextStyle::new(p.px(11.5), 600.).mono())
                .color(if depth == 0 { p.accent } else { p.fg }),
        )
        .children(relation.map(|relation| {
            text(relation)
                .font(TextStyle::new(p.px(11.), 400.).mono())
                .color(p.fg_secondary)
        }))
        .children(node.index_name.as_ref().map(|index| {
            text(index.clone())
                .font(TextStyle::new(p.px(10.5), 400.).mono())
                .color(p.accent)
        }))
        .children(
            node.join_type
                .as_ref()
                .map(|join| pill(join.to_lowercase(), p.fg_muted, p.panel_muted, p)),
        )
        .child(el().grow(1.0))
        .child(
            text(format!(
                "cost {} · rows {} · {:.0}%",
                node.total_cost
                    .map_or_else(|| "?".into(), |cost| format!("{cost:.2}")),
                node.plan_rows
                    .map_or_else(|| "?".into(), |rows| rows.to_string()),
                heat * 100.0
            ))
            .font(TextStyle::new(p.px(10.5), 400.).mono())
            .color(p.fg_muted),
        );
    if has_children {
        header = header.on_press(move |_app: &mut CellarApp| {
            view_state::toggle_collapsed(toggle_path.clone());
        });
    }

    let mut block = rune::col()
        .key(format!("plan-block-{path}"))
        .w_full()
        .child(header);
    block = block.child(
        row()
            .w_full()
            .items_center()
            .gap(p.px(8.))
            .pl(p.px(24. + depth as f32 * 14.))
            .child(bar("cost", heat_bar, p.accent, p))
            .children(node.actual_total_time_ms.map(|_| {
                let ratio = node
                    .actual_total_time_ms
                    .map(|time| {
                        if max_cost > 0.0 {
                            (time / max_cost).clamp(0.0, 1.0) as f32
                        } else {
                            0.0
                        }
                    })
                    .unwrap_or(0.0);
                bar("actual", ratio, p.warn, p)
            }))
            .children(node.actual_total_time_ms.map(|time| {
                text(format!(
                    "{time:.2} ms · rows {} · loops {}",
                    node.actual_rows
                        .map_or_else(|| "?".into(), |rows| format!("{rows:.0}")),
                    node.actual_loops
                        .map_or_else(|| "?".into(), |loops| loops.to_string())
                ))
                .font(TextStyle::new(p.px(10.5), 400.).mono())
                .color(p.fg_secondary)
            })),
    );
    if !node.details.is_empty() {
        let mut details = rune::col()
            .w_full()
            .gap(p.px(1.))
            .pl(p.px(24. + depth as f32 * 14.));
        for detail in node.details.iter().take(12) {
            details = details.child(
                text(format!("{}: {}", detail.label, detail.value))
                    .font(TextStyle::new(p.px(10.5), 400.).mono())
                    .color(p.fg_muted),
            );
        }
        block = block.child(details);
    }
    if has_children && !collapsed {
        let mut children = rune::col().w_full().gap(p.px(2.));
        for (index, child) in node.children.iter().enumerate() {
            let child_path = format!("{path}/{index}");
            children = children.child(plan_node(child, &child_path, depth + 1, max_cost, seen, p));
        }
        block = block.child(children);
    }
    block
}

/// A 64pt labelled proportion bar.
fn bar(label: &'static str, ratio: f32, tint: rune::Color, p: &CellarPalette) -> El {
    let width = 64.0;
    row()
        .items_center()
        .gap(p.px(4.))
        .child(
            text(label)
                .font(TextStyle::new(p.px(9.), 500.))
                .color(p.fg_muted),
        )
        .child(
            row()
                .w(p.px(width))
                .h(p.px(4.))
                .radius(p.px(2.))
                .fill(p.panel_muted)
                .child(
                    row()
                        .w(p.px(width * ratio.clamp(0.0, 1.0)))
                        .h(p.px(4.))
                        .radius(p.px(2.))
                        .fill(tint),
                ),
        )
}

fn mini_button(key: &'static str, label: &'static str, p: &CellarPalette) -> El {
    row()
        .key(key)
        .h(p.px(20.))
        .px(p.px(7.))
        .center()
        .radius(p.px(4.))
        .border(1.0, p.border)
        .fill(p.panel_raised)
        .hover_fill(p.menu_hover)
        .child(
            text(label)
                .font(TextStyle::new(p.px(11.), 500.))
                .color(p.fg_secondary),
        )
}

fn empty(title: &'static str, detail: &'static str, p: &CellarPalette) -> El {
    rune::col()
        .key("plan-empty")
        .w_full()
        .items_center()
        .py(p.px(18.))
        .gap(p.px(4.))
        .child(icon(&TREE, p.px(18.)).color(p.fg_muted).a11y_hidden())
        .child(
            text(title)
                .font(TextStyle::new(p.px(12.), 500.))
                .color(p.fg_secondary),
        )
        .child(
            text(detail)
                .w(p.px(360.))
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted)
                .align(rune::Align::Center)
                .wrap(),
        )
}

fn format_ms(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".into(), |value| format!("{value:.2} ms"))
}
