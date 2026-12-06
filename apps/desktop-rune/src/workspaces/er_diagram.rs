//! The ER diagram workspace: a pan/zoom canvas of draggable table cards with
//! cubic-Bézier foreign-key connectors.

use cellar_app_core::domain::er_layout::{NodeLayout, fit_parameters, layout_nodes};
use cellar_core::er::ErGraph;
use rune::{El, LineCap, Path, Shape, TextStyle, canvas_with, el, icon, row, text};

use super::{action, engine_color, hairline, pill, placeholder};
use crate::assets::{
    CHEVRON_DOWN, CHEVRON_RIGHT, DATABASE, DIAGRAM, EXPAND, REFRESH, TABLE, TYPE_KEY, TYPE_LINK,
};
use crate::state::CellarApp;
use crate::theme::CellarPalette;
use cellar_app_core::model::TabKind;

/// Canvas extent before zoom; nodes past this scroll.
const CANVAS_WIDTH: f32 = 1600.0;
const CANVAS_HEIGHT: f32 = 900.0;

/// A laid-out table card in canvas points.
struct CardBox {
    id: String,
    schema: String,
    name: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    layout_x: f32,
    layout_y: f32,
    columns: Vec<cellar_core::er::ErColumn>,
    visible: usize,
    row_count: Option<u64>,
}

/// An ER diagram tab.
pub(super) fn er_diagram(app: &CellarApp, tab_id: &str) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let Some(view) = app.er_views.get(tab_id) else {
        return placeholder("Diagram", "Loading the schema graph…", p, k);
    };
    if let Some(error) = &view.error {
        return placeholder("Diagram", error, p, k);
    }
    let graph = view.graph.as_ref();
    let state = &view.view;
    let layouts = graph
        .map(|graph| visible_layout(graph, state))
        .unwrap_or_default();
    let boxes = layouts
        .iter()
        .map(|layout| CardBox {
            id: layout.node.id.clone(),
            schema: layout.node.schema.clone(),
            name: layout.node.name.clone(),
            x: state.tx + layout.x * state.zoom,
            y: state.ty + layout.y * state.zoom,
            width: layout.width * state.zoom,
            height: layout.height * state.zoom,
            layout_x: layout.x,
            layout_y: layout.y,
            columns: layout.node.columns.clone(),
            visible: layout.visible_columns,
            row_count: layout.node.row_count,
        })
        .collect::<Vec<_>>();

    let toolbar = toolbar(app, state, graph, p, tab_id);
    let segments = connector_segments(graph, &boxes, state.zoom);
    let ink = p.accent;
    let canvas = canvas_with(move |_size, _scale| {
        let mut shape = Shape::new();
        for [from, c1, c2, to] in &segments {
            let path = Path::new().move_to(*from).cubic_to(*c1, *c2, *to);
            shape = shape.stroke_path(&path, 1.8, LineCap::Round, ink);
        }
        shape
    })
    .key("er-connectors")
    .absolute(0.0, 0.0)
    .size(p.px(CANVAS_WIDTH), p.px(CANVAS_HEIGHT))
    .a11y_hidden();

    let drag_key = tab_id.to_owned();
    let mut surface = rune::col()
        .key("er-canvas")
        .w(p.px(CANVAS_WIDTH))
        .h(p.px(CANVAS_HEIGHT))
        .fill(p.inset)
        .on_drag(move |app: &mut CellarApp, drag, _tx| {
            let Some(view) = app.er_views.get_mut(&drag_key) else {
                return;
            };
            let state = &mut view.view;
            match drag.phase {
                rune::Phase::Down => {
                    state.drag = Some((state.tx, state.ty, drag.x, drag.y));
                }
                rune::Phase::Move => {
                    if let Some((tx, ty, _, _)) = state.drag {
                        state.tx = tx + drag.dx;
                        state.ty = ty + drag.dy;
                    }
                }
                rune::Phase::Up => state.drag = None,
            }
        })
        .on_wheel({
            let wheel_key = tab_id.to_owned();
            move |app: &mut CellarApp, wheel, _tx| {
                let Some(view) = app.er_views.get_mut(&wheel_key) else {
                    return false;
                };
                if wheel.mods.cmd || wheel.mods.ctrl {
                    let factor = if wheel.dy > 0.0 { 0.92 } else { 1.08 };
                    view.view.zoom = (view.view.zoom * factor).clamp(0.15, 2.5);
                } else {
                    view.view.tx -= wheel.dx;
                    view.view.ty -= wheel.dy;
                }
                true
            }
        })
        .child(canvas);

    for card in &boxes {
        surface = surface.child(card_element(card, state.zoom, tab_id, p));
    }
    if boxes.is_empty() {
        surface = surface.child(
            rune::col()
                .absolute(p.px(240.), p.px(120.))
                .gap(p.px(4.))
                .child(
                    text("No tables in this diagram")
                        .font(TextStyle::new(p.px(13.), 500.))
                        .color(p.fg_secondary),
                )
                .child(
                    text("Show a schema from the filter, or refresh the diagram.")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                ),
        );
    }

    rune::col()
        .key("er-workspace")
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .fill(p.bg)
        .child(toolbar)
        .children(schema_menu(app, tab_id, state, graph, p))
        .child(hairline(p))
        .child(
            rune::col()
                .key("er-viewport")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll_xy()
                .child(surface),
        )
}

fn visible_layout(
    graph: &ErGraph,
    state: &cellar_app_core::domain::er_layout::ErViewState,
) -> Vec<NodeLayout> {
    let nodes = graph
        .nodes
        .iter()
        .filter(|node| !state.hidden_schemas.contains(&node.schema))
        .cloned()
        .collect::<Vec<_>>();
    let mut outgoing = std::collections::BTreeMap::<String, Vec<String>>::new();
    for edge in &graph.edges {
        outgoing
            .entry(edge.source.clone())
            .or_default()
            .push(edge.id.clone());
    }
    layout_nodes(&nodes, &outgoing, state)
}

/// One cubic-Bézier connector per foreign key: source right edge to target left
/// edge (mirrored when the target sits to the left of the source), bending
/// horizontally so parallel keys stay readable.
fn connector_segments(graph: Option<&ErGraph>, boxes: &[CardBox], zoom: f32) -> Vec<[[f32; 2]; 4]> {
    let Some(graph) = graph else {
        return Vec::new();
    };
    let mut segments = Vec::new();
    for edge in &graph.edges {
        let (Some(source), Some(target)) = (
            boxes.iter().find(|card| card.id == edge.source),
            boxes.iter().find(|card| card.id == edge.target),
        ) else {
            continue;
        };
        let anchor = (22.0 * zoom).max(10.0);
        let (from, to) = if source.x <= target.x {
            (
                [source.x + source.width, source.y + anchor],
                [target.x, target.y + anchor],
            )
        } else {
            (
                [source.x, source.y + anchor],
                [target.x + target.width, target.y + anchor],
            )
        };
        let bend = ((to[0] - from[0]).abs() * 0.45).max(36.0);
        let direction = if to[0] >= from[0] { bend } else { -bend };
        segments.push([
            from,
            [from[0] + direction, from[1]],
            [to[0] - direction, to[1]],
            to,
        ]);
    }
    segments
}

fn card_element(card: &CardBox, zoom: f32, tab_id: &str, p: &CellarPalette) -> El {
    let font = (11.5 * zoom).clamp(8.0, 15.0);
    let row_height = (18.0 * zoom).clamp(13.0, 24.0);
    let drag_id = card.id.clone();
    let start_x = card.layout_x;
    let start_y = card.layout_y;
    let tab_id = tab_id.to_owned();
    let open_id = card.id.clone();
    let schema = card.schema.clone();
    let name = card.name.clone();
    let mut element = rune::col()
        .key(format!("er-node-{}", card.id))
        .absolute(card.x, card.y)
        .w(card.width)
        .min_h(card.height)
        .radius((6.0 * zoom).clamp(3.0, 8.0))
        .border(1.0, p.border_strong)
        .fill(p.panel)
        .shadow(4.0, 14.0, p.overlay)
        .on_drag(move |app: &mut CellarApp, drag, _tx| {
            let Some(view) = app.er_views.get_mut(&tab_id) else {
                return;
            };
            match drag.phase {
                rune::Phase::Down => {
                    view.dragging = Some(drag_id.clone());
                }
                rune::Phase::Move => {
                    let zoom = view.view.zoom.max(0.15);
                    view.view.overrides.insert(
                        drag_id.clone(),
                        (start_x + drag.dx / zoom, start_y + drag.dy / zoom),
                    );
                }
                rune::Phase::Up => {
                    view.dragging = None;
                }
            }
        })
        .on_press(move |app: &mut CellarApp| {
            if let Some(target) = table_target(app, &open_id) {
                let (new_tab, _) = app.model.open_table(target);
                app.spawn_table_page(new_tab);
            }
        })
        .child(
            row()
                .w_full()
                .h(row_height + 4.0)
                .items_center()
                .gap(p.px(4.))
                .px(p.px(6.))
                .radius((6.0 * zoom).clamp(3.0, 8.0))
                .fill(p.panel_raised)
                .border(1.0, p.border)
                .child(
                    text(format!("{schema}.{name}"))
                        .font(TextStyle::new(font, 600.))
                        .color(p.fg),
                )
                .child(el().grow(1.0))
                .children(card.row_count.map(|count| {
                    text(format!("{count}"))
                        .font(TextStyle::new((font - 1.0).max(8.0), 400.).mono())
                        .color(p.fg_muted)
                })),
        );
    for column in card.columns.iter().take(card.visible) {
        let mut line = row()
            .w_full()
            .h(row_height)
            .items_center()
            .gap(p.px(4.))
            .px(p.px(6.))
            .child(if column.is_primary_key {
                icon(&TYPE_KEY, (11.0 * zoom).clamp(7.0, 13.0))
                    .color(p.warn)
                    .a11y_hidden()
            } else if column.is_foreign_key {
                icon(&TYPE_LINK, (11.0 * zoom).clamp(7.0, 13.0))
                    .color(p.accent)
                    .a11y_hidden()
            } else {
                el().w((11.0 * zoom).clamp(7.0, 13.0))
            })
            .child(
                text(column.name.clone())
                    .font(TextStyle::new((font - 0.5).max(8.0), 400.).mono())
                    .color(if column.is_primary_key {
                        p.fg
                    } else {
                        p.fg_secondary
                    }),
            )
            .child(el().grow(1.0))
            .child(
                text(column.data_type.clone())
                    .font(TextStyle::new((font - 1.5).max(7.0), 400.).mono())
                    .color(p.fg_muted),
            );
        if column.is_primary_key {
            line = line.child(
                text("PK")
                    .font(TextStyle::new((font - 2.0).max(7.0), 700.).mono())
                    .color(p.warn),
            );
        } else if column.is_foreign_key {
            line = line.child(
                text("FK")
                    .font(TextStyle::new((font - 2.0).max(7.0), 700.).mono())
                    .color(p.accent),
            );
        }
        if !column.nullable {
            line = line.child(
                text("!")
                    .font(TextStyle::new((font - 1.5).max(7.0), 600.).mono())
                    .color(p.warn),
            );
        }
        element = element.child(line);
    }
    if card.columns.len() > card.visible {
        element = element.child(
            row()
                .w_full()
                .h(row_height)
                .items_center()
                .px(p.px(6.))
                .child(
                    text(format!(
                        "+{} more columns — click to open",
                        card.columns.len() - card.visible
                    ))
                    .font(TextStyle::new((font - 1.5).max(7.0), 400.))
                    .color(p.fg_muted),
                ),
        );
    }
    element
}

fn table_target(app: &CellarApp, node_id: &str) -> Option<cellar_app_core::model::TableTarget> {
    let tab = app.model.active_tab()?;
    let TabKind::ErDiagram { target, .. } = &tab.kind else {
        return None;
    };
    let (schema, table) = node_id.split_once('.')?;
    Some(cellar_app_core::model::TableTarget {
        connection_id: target.connection_id.clone(),
        database: target.database.clone(),
        schema: schema.to_owned(),
        table: table.to_owned(),
    })
}

fn toolbar(
    app: &CellarApp,
    state: &cellar_app_core::domain::er_layout::ErViewState,
    graph: Option<&ErGraph>,
    p: &CellarPalette,
    tab_id: &str,
) -> El {
    let engine = app
        .model
        .active_tab()
        .and_then(|tab| match &tab.kind {
            TabKind::ErDiagram { target, .. } => Some(target.connection_id.clone()),
            _ => None,
        })
        .and_then(|connection_id| app.connection(&connection_id))
        .map(|config| config.engine);
    let node_count = graph.map(|graph| graph.nodes.len()).unwrap_or(0);
    let edge_count = graph.map(|graph| graph.edges.len()).unwrap_or(0);
    let schema_count = graph.map(|graph| graph.schemas.len()).unwrap_or(0);
    let out_key = tab_id.to_owned();
    let in_key = tab_id.to_owned();
    let fit_key = tab_id.to_owned();
    let layout_key = tab_id.to_owned();
    let menu_key = tab_id.to_owned();
    let compact_key = tab_id.to_owned();
    let refresh_key = parse(tab_id);
    let zoom = state.zoom;
    let compact = state.compact;
    row()
        .key("er-toolbar")
        .w_full()
        .h(p.px(36.))
        .items_center()
        .gap(p.px(4.))
        .px(p.px(10.))
        .fill(p.panel)
        .border(1.0, p.border_divider)
        .child(icon(&DIAGRAM, p.px(13.)).color(p.accent).a11y_hidden())
        .child(
            text("ER diagram")
                .font(TextStyle::new(p.px(11.5), 600.))
                .color(p.fg),
        )
        .children(engine.map(|engine| {
            row()
                .size(p.px(6.), p.px(6.))
                .radius(p.px(3.))
                .fill(engine_color(engine).unwrap_or(p.accent))
        }))
        .child(
            text(format!("{node_count} tables · {edge_count} relationships"))
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_secondary),
        )
        .child(el().grow(1.0))
        .child(action(
            toolbar_button("er-zoom-out", "−", p),
            zoom > 0.16,
            move |app: &mut CellarApp| {
                let view = app.er_view_mut(parse(&out_key));
                view.view.zoom = (view.view.zoom / 1.2).max(0.1);
            },
        ))
        .child(
            row().w(p.px(44.)).center().child(
                text(format!("{:.0}%", zoom * 100.0))
                    .font(TextStyle::new(p.px(11.), 400.).mono())
                    .color(p.fg_muted),
            ),
        )
        .child(action(
            toolbar_button("er-zoom-in", "+", p),
            zoom < 2.4,
            move |app: &mut CellarApp| {
                let view = app.er_view_mut(parse(&in_key));
                view.view.zoom = (view.view.zoom * 1.2).min(2.5);
            },
        ))
        .child(action(
            labelled_button("er-fit", &EXPAND, "Fit", false, p),
            graph.is_some(),
            move |app: &mut CellarApp| {
                let view = app.er_view_mut(parse(&fit_key));
                if let Some(graph) = view.graph.clone() {
                    let (zoom, tx, ty) = fit_parameters(&graph, &view.view);
                    view.view.zoom = zoom;
                    view.view.tx = tx;
                    view.view.ty = ty;
                }
            },
        ))
        .child(action(
            labelled_button("er-auto-layout", &REFRESH, "Auto arrange", false, p),
            graph.is_some(),
            move |app: &mut CellarApp| {
                let view = app.er_view_mut(parse(&layout_key));
                view.view.overrides.clear();
                if let Some(graph) = view.graph.clone() {
                    let (zoom, tx, ty) = fit_parameters(&graph, &view.view);
                    view.view.zoom = zoom;
                    view.view.tx = tx;
                    view.view.ty = ty;
                }
            },
        ))
        .child(action(
            labelled_button("er-compact", &TABLE, "Compact", compact, p),
            graph.is_some(),
            move |app: &mut CellarApp| {
                let view = app.er_view_mut(parse(&compact_key));
                view.view.compact = !view.view.compact;
            },
        ))
        .child(action(
            row()
                .key("er-schema-filter")
                .h(p.px(22.))
                .px(p.px(6.))
                .center()
                .gap(p.px(4.))
                .radius(p.px(4.))
                .border(1.0, p.border)
                .fill(if state.schema_menu {
                    p.accent_soft
                } else {
                    p.panel
                })
                .hover_fill(p.menu_hover)
                .child(icon(&DATABASE, p.px(11.)).color(p.fg_muted).a11y_hidden())
                .child(
                    text("Schemas")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_secondary),
                )
                .child(pill(
                    if state.hidden_schemas.is_empty() {
                        schema_count.to_string()
                    } else {
                        format!("{schema_count} · {} hidden", state.hidden_schemas.len())
                    },
                    p.fg_muted,
                    p.panel_muted,
                    p,
                ))
                .child(
                    icon(&CHEVRON_DOWN, p.px(10.))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                ),
            graph.is_some(),
            move |app: &mut CellarApp| {
                let view = app.er_view_mut(parse(&menu_key));
                view.view.schema_menu = !view.view.schema_menu;
            },
        ))
        .child(action(
            toolbar_button("er-refresh", "⟳", p),
            true,
            move |app: &mut CellarApp| app.spawn_er_diagram(refresh_key),
        ))
}

/// A square icon button on the ER toolbar.
fn toolbar_button(key: impl Into<String>, label: &'static str, p: &CellarPalette) -> El {
    row()
        .key(key)
        .size(p.px(22.), p.px(22.))
        .center()
        .radius(p.px(4.))
        .hover_fill(p.panel_raised)
        .child(
            text(label.to_owned())
                .font(TextStyle::new(p.px(12.), 500.))
                .color(p.fg_muted),
        )
}

/// A labelled toolbar button, tinted when its toggle is on.
fn labelled_button(
    key: impl Into<String>,
    glyph: &'static rune::Icon,
    label: &'static str,
    active: bool,
    p: &CellarPalette,
) -> El {
    row()
        .key(key)
        .h(p.px(22.))
        .px(p.px(6.))
        .center()
        .gap(p.px(4.))
        .radius(p.px(4.))
        .border(1.0, if active { p.accent } else { p.border })
        .fill(if active { p.accent_soft } else { p.panel })
        .hover_fill(p.menu_hover)
        .child(
            icon(glyph, p.px(11.))
                .color(if active { p.accent } else { p.fg_muted })
                .a11y_hidden(),
        )
        .child(
            text(label)
                .font(TextStyle::new(p.px(11.), 500.))
                .color(if active { p.fg } else { p.fg_secondary }),
        )
}

fn schema_menu(
    _app: &CellarApp,
    tab_id: &str,
    state: &cellar_app_core::domain::er_layout::ErViewState,
    graph: Option<&ErGraph>,
    p: &CellarPalette,
) -> Option<El> {
    if !state.schema_menu {
        return None;
    }
    let graph = graph?;
    let mut menu = rune::col()
        .key("er-schema-menu")
        .w_full()
        .items_center()
        .flex_wrap()
        .gap(p.px(4.))
        .px(p.px(8.))
        .py(p.px(4.))
        .fill(p.panel_muted);
    for schema in &graph.schemas {
        let hidden = state.hidden_schemas.contains(schema);
        let name = schema.clone();
        let tab_id = tab_id.to_owned();
        let chip = pill(
            name.clone(),
            if hidden { p.fg_muted } else { p.fg },
            if hidden { p.panel_muted } else { p.accent_soft },
            p,
        )
        .key(format!("er-schema-{name}"))
        .hover_fill(p.menu_hover)
        .child(if hidden {
            icon(&CHEVRON_RIGHT, p.px(9.))
                .color(p.fg_muted)
                .a11y_hidden()
        } else {
            icon(&CHEVRON_DOWN, p.px(9.)).color(p.accent).a11y_hidden()
        })
        .on_press(move |app: &mut CellarApp| {
            if let Some(view) = app.er_views.get_mut(&tab_id) {
                let hidden = &mut view.view.hidden_schemas;
                if !hidden.remove(&name) {
                    hidden.insert(name.clone());
                }
            }
        });
        menu = menu.child(chip);
    }
    Some(menu)
}

fn parse(tab_id: &str) -> u64 {
    tab_id.parse::<u64>().unwrap_or(0)
}
