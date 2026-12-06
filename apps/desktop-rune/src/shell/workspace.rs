//! The center workspace: one pane or two split panes, each with its own tab
//! strip, plus the four-edge drop zones that split a dragged tab out.

use rune::{Cx, DragPayload, El, col, el};
use rune_kit::{SplitAxis, SplitPane};

use crate::state::CellarApp;
use crate::state::workspace_ui::tab_key;
use crate::theme::CellarPalette;
use crate::{grid, workspaces};

use super::empty_state;
use super::tabs::{self, TabDrag};
use cellar_app_core::model::SplitOrientation;

pub fn render(
    app: &CellarApp,
    cx: &mut Cx<CellarApp>,
    layer: &mut Vec<El>,
    p: &CellarPalette,
) -> El {
    let zones = drop_zones(app, cx, p);
    let split = app.model.split();
    let content = match split {
        Some(orientation) => split_panes(app, cx, layer, orientation, zones),
        None => single_pane(app, cx, layer, zones),
    };
    col()
        .key("workspace-root")
        .w_full()
        .h_full()
        .grow(1.0)
        .min_h(0.0)
        .child(content)
}

fn single_pane(
    app: &CellarApp,
    cx: &mut Cx<CellarApp>,
    layer: &mut Vec<El>,
    zones: Option<El>,
) -> El {
    let body = match app.model.active_tab() {
        Some(tab) => content(app, tab, cx, layer),
        None => empty_state::render(app, &app.theme.palette),
    };
    col()
        .key("workspace-single")
        .w_full()
        .h_full()
        .grow(1.0)
        .min_h(0.0)
        .child(tabs::render(app, None))
        .child(
            col()
                .key("workspace-content")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(body)
                .children(zones),
        )
}

fn split_panes(
    app: &CellarApp,
    cx: &mut Cx<CellarApp>,
    layer: &mut Vec<El>,
    orientation: SplitOrientation,
    zones: Option<El>,
) -> El {
    let axis = match orientation {
        SplitOrientation::Vertical => SplitAxis::Horizontal,
        SplitOrientation::Horizontal => SplitAxis::Vertical,
    };
    let first = pane(app, cx, layer, 0);
    let second = pane(app, cx, layer, 1);
    let p = &app.theme.palette;
    let split = SplitPane::new(axis, 0.5, first, second)
        .key("workspace-split-panes")
        .min_sizes(160.0, 160.0)
        .label("Resize the split")
        .divider_width(1.0)
        .divider_color(p.border_divider)
        .active_color(p.accent)
        .handle_size(p.px(6.0))
        .build(&app.theme.kit);
    col()
        .key("workspace-split-content")
        .w_full()
        .h_full()
        .grow(1.0)
        .min_h(0.0)
        .child(split)
        .children(zones)
}

fn pane(app: &CellarApp, cx: &mut Cx<CellarApp>, layer: &mut Vec<El>, pane: u8) -> El {
    let p = &app.theme.palette;
    let focused = app.model.focused_pane() == pane;
    let handle_pane = pane;
    col()
        .key(format!("workspace-pane-{pane}"))
        .w_full()
        .h_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .fill(if focused { p.bg } else { p.inset })
        .child(tabs::render(app, Some(pane)))
        .child(match app.model.active_tab_in_pane(pane) {
            Some(tab) => content(app, tab, cx, layer),
            None => el().grow(1.0).fill(if focused { p.bg } else { p.inset }),
        })
        .on_press(move |app: &mut CellarApp| {
            app.model.focus_pane(handle_pane);
        })
}

fn content(
    app: &CellarApp,
    tab: &cellar_app_core::model::WorkspaceTab,
    cx: &mut Cx<CellarApp>,
    layer: &mut Vec<El>,
) -> El {
    let key = tab_key(tab.id);
    match &tab.kind {
        cellar_app_core::model::TabKind::Table { .. } => {
            grid::render_table_workspace(app, &key, cx, layer)
        }
        cellar_app_core::model::TabKind::Query { .. } => {
            workspaces::render_query_workspace(app, &key, cx, layer)
        }
        cellar_app_core::model::TabKind::ErDiagram { .. } => {
            workspaces::render_er_diagram(app, &key)
        }
        cellar_app_core::model::TabKind::SchemaCompare { .. } => {
            workspaces::render_schema_compare(app, &key)
        }
    }
}

/// The four edge bands shown while a tab is dragged: dropping on one splits the
/// workspace and moves the tab into that pane.
fn drop_zones(app: &CellarApp, cx: &Cx<CellarApp>, p: &CellarPalette) -> Option<El> {
    let drag = cx.active_app_drag()?;
    TabDrag::from(drag.payload())?;
    if app.model.tabs().len() < 2 {
        return None;
    }
    let zones = el()
        .key("split-drop-zones")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let band = |key: &'static str,
                orientation: SplitOrientation,
                pane: u8,
                pin: (Option<f32>, Option<f32>, Option<f32>, Option<f32>),
                horizontal: bool| {
        let zone = el()
            .key(key)
            .pin(pin.0, pin.1, pin.2, pin.3)
            .fill(p.accent_soft)
            .border_sides([1.0, 1.0, 1.0, 1.0], p.accent.alpha(0.28))
            .accepts_payload(|_app: &CellarApp, payload: &DragPayload| {
                TabDrag::from(payload).is_some()
            })
            .on_payload_drop_as(move |app: &mut CellarApp, drag: &TabDrag, _point, _tx| {
                app.model.drop_tab_to_split(drag.id, orientation, pane);
            });
        if horizontal {
            zone.w_frac(1.0 / 6.0).h_frac(1.0)
        } else {
            zone.h_frac(1.0 / 6.0).w_frac(1.0)
        }
    };
    Some(
        zones
            .child(band(
                "split-drop-left",
                SplitOrientation::Vertical,
                0,
                (Some(0.0), Some(0.0), None, Some(0.0)),
                true,
            ))
            .child(band(
                "split-drop-right",
                SplitOrientation::Vertical,
                1,
                (None, Some(0.0), Some(0.0), Some(0.0)),
                true,
            ))
            .child(band(
                "split-drop-top",
                SplitOrientation::Horizontal,
                0,
                (Some(0.0), Some(0.0), Some(0.0), None),
                false,
            ))
            .child(band(
                "split-drop-bottom",
                SplitOrientation::Horizontal,
                1,
                (Some(0.0), None, Some(0.0), Some(0.0)),
                false,
            )),
    )
}

/// A row that keeps the AI drawer and the main column side by side.
pub fn drawer_ratio(app: &CellarApp, width: f32) -> f32 {
    let drawer = app
        .panels
        .ai_panel_width
        .clamp(super::AI_PANEL_MIN_WIDTH, super::AI_PANEL_MAX_WIDTH);
    ((width - drawer) / (width - 1.0).max(1.0)).clamp(0.0, 1.0)
}
