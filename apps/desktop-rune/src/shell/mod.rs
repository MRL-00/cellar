//! The window shell: title bar, sidebar, tab strips, workspaces, the bottom
//! panel, the AI drawer, the status bar, and the shell's overlays.
//!
//! [`render`] produces the body element and appends the overlays the shell owns
//! (context menus, the update toast) to `layer`; `lib.rs` composes them with
//! `rune_kit::root`.

mod commands;
mod empty_state;
mod menus;
mod schema_tree;
mod sidebar;
mod sidebar_menu;
mod status_bar;
mod tabs;
mod titlebar;
mod toast;
mod workspace;

#[cfg(test)]
mod tests;

use rune::{Cx, El, Phase, col, row};
use rune_kit::SplitPane;

use crate::state::{BottomPanelTabChoice, CellarApp};
use crate::theme::CellarPalette;
use crate::widgets;
use crate::{MIN_MAIN_WIDTH, MIN_SIDEBAR_WIDTH, STATUS_BAR_HEIGHT, TITLEBAR_HEIGHT, workspaces};

/// Sidebar width bounds, in logical points.
pub const SIDEBAR_MIN_WIDTH: f32 = 200.0;
/// Sidebar width ceiling, in logical points.
pub const SIDEBAR_MAX_WIDTH: f32 = 600.0;
/// AI drawer width bounds, in logical points.
pub const AI_PANEL_MIN_WIDTH: f32 = 280.0;
/// AI drawer width ceiling, in logical points.
pub const AI_PANEL_MAX_WIDTH: f32 = 720.0;
/// Bottom panel height floor, in logical points.
pub const BOTTOM_PANEL_MIN_HEIGHT: f32 = 140.0;
/// Bottom panel height ceiling, as a fraction of the body.
pub const BOTTOM_PANEL_MAX_FRACTION: f32 = 0.70;

/// The whole window body.
pub fn render(app: &CellarApp, cx: &mut Cx<CellarApp>, layer: &mut Vec<El>) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let insets = cx.chrome_insets();
    let (width, height) = cx.window_size();
    app.note_system_dark(cx.system_dark());
    app.note_window_size((width, height));

    let titlebar = titlebar::render(app, cx, layer);

    // Dialogs first, then the shell's pointer-anchored menus, then the toast:
    // later children paint and hit-test above earlier ones.
    crate::modals::render_overlays(app, cx, layer);
    sidebar_menu::render(app, layer);
    tabs::render_menu(app, layer);
    if let Some(toast) = toast::render(app, p) {
        layer.push(toast);
    }

    let workspace_area = col()
        .key("workspace-area")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(workspace::render(app, cx, layer, p));

    let main = col()
        .key("main-column")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .child(workspace_area);

    let mut middle = row().key("middle").w_full().grow(1.0).min_h(0.0);
    if app.panels.sidebar_open {
        let ratio = app.panels.sidebar_ratio(width);
        middle = middle.child(
            widgets::panel_resize_handle(
                SplitPane::horizontal(ratio, sidebar::render(app, p), main)
                    .key("workspace-split")
                    .min_sizes(MIN_SIDEBAR_WIDTH, MIN_MAIN_WIDTH)
                    .on_change(|app: &mut CellarApp, ratio| {
                        app.panels.split_ratio = ratio;
                        app.panels.sidebar_width = (ratio * (app.window_width() - 1.0))
                            .clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
                    }),
                "Resize connections sidebar",
                p,
            )
            .build(k),
        );
    } else {
        middle = middle.child(main);
    }

    // A split pane fills its parent (`height: 100%`), so it needs a flexible row
    // to shrink inside: put directly in the body column it would claim the whole
    // height and push the bottom panel and status bar off the window.
    let mut body_content = middle;
    if app.panels.ai_panel_open {
        let ratio = workspace::drawer_ratio(app, width);
        body_content = widgets::panel_resize_handle(
            SplitPane::horizontal(ratio, body_content, workspaces::render_ai_panel(app))
                .key("ai-drawer-split")
                .min_sizes(MIN_MAIN_WIDTH, AI_PANEL_MIN_WIDTH)
                .on_change(|app: &mut CellarApp, ratio| {
                    let width = app.window_width();
                    app.panels.ai_panel_width = ((1.0 - ratio) * (width - 1.0))
                        .clamp(AI_PANEL_MIN_WIDTH, AI_PANEL_MAX_WIDTH);
                }),
            "Resize AI drawer",
            p,
        )
        .build(k);
    }
    let body_content = row()
        .key("body-content")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(body_content);

    let mut body = col()
        .key("shell-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(body_content);
    if app.panels.bottom_panel_open {
        let max = ((height - TITLEBAR_HEIGHT - STATUS_BAR_HEIGHT) * BOTTOM_PANEL_MAX_FRACTION)
            .max(BOTTOM_PANEL_MIN_HEIGHT);
        let panel_height = app
            .panels
            .bottom_panel_height
            .clamp(BOTTOM_PANEL_MIN_HEIGHT, max);
        body = body.child(bottom_panel_resizer(p, max)).child(
            col()
                .key("bottom-panel-slot")
                .w_full()
                .h(panel_height)
                .min_h(0.0)
                .child(workspaces::render_bottom_panel(app)),
        );
    }

    col()
        .key("shell")
        .w_full()
        .h_full()
        .fill(p.bg)
        .on_drop_files(crate::on_open_files)
        .pt(insets.top)
        .child(titlebar)
        .child(widgets::divider(p))
        .child(body)
        .child(widgets::divider(p))
        .child(status_bar::render(app, p))
}

/// A horizontal grab strip above the bottom panel; dragging it resizes the
/// panel between its floor and 70% of the window.
fn bottom_panel_resizer(p: &CellarPalette, max: f32) -> El {
    row()
        .key("bottom-panel-resizer")
        .w_full()
        .h(p.px(7.))
        .cursor(rune::Cursor::ResizeRow)
        .on_drag(
            move |app: &mut CellarApp, drag: &mut rune::Drag, _tx: &mut rune::Tx| match drag.phase {
                Phase::Down => drag.data = app.panels.bottom_panel_height,
                Phase::Move => {
                    app.panels.bottom_panel_height =
                        (drag.data - drag.dy).clamp(BOTTOM_PANEL_MIN_HEIGHT, max);
                }
                Phase::Up => {}
            },
        )
        .child(
            row()
                .w_full()
                .h(1.0)
                .fill(p.border_separator)
                .hover_fill(p.accent),
        )
}

/// Bottom panel tab labels, in the order the panel shows them.
pub const BOTTOM_TABS: [BottomPanelTabChoice; 5] = [
    BottomPanelTabChoice::Results,
    BottomPanelTabChoice::Messages,
    BottomPanelTabChoice::Plan,
    BottomPanelTabChoice::History,
    BottomPanelTabChoice::Notices,
];

/// Re-exported so tests can key the schema tree without walking private modules.
pub use schema_tree::table_key as schema_table_key;
