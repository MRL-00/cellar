//! The tab strip: one bar per split pane, drag-to-reorder, drop-to-move, the
//! split toggles, and the tab context menu.

use rune::{DragPayload, El, TextStyle, el, icon, row, text};
use rune_kit::Menu;

use crate::assets::{
    CLOSE, DIAGRAM, DIFF, ELLIPSIS, HISTORY, PLUS, SPLIT_HORIZONTAL, SPLIT_VERTICAL, TABLE,
    TERMINAL,
};
use crate::state::{CellarApp, modals};
use crate::theme::CellarPalette;

use super::menus;

/// The in-app drag payload a tab carries between strips and drop zones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabDrag {
    pub id: u64,
}

impl TabDrag {
    /// Reads a payload back, ignoring drags from anywhere else.
    pub fn from(payload: &DragPayload) -> Option<&TabDrag> {
        (payload.tag() == Some("cellar/tab"))
            .then(|| payload.downcast_ref::<TabDrag>())
            .flatten()
    }
}

/// The tabs a pane shows, in display order.
fn pane_tabs(app: &CellarApp, pane: Option<u8>) -> Vec<&cellar_app_core::model::WorkspaceTab> {
    app.model
        .tabs()
        .iter()
        .filter(|tab| pane.is_none_or(|pane| app.model.tab_pane(tab.id) == pane))
        .collect()
}

/// Whether a query tab has edits its last successful run did not include.
pub fn tab_is_dirty(app: &CellarApp, tab: &cellar_app_core::model::WorkspaceTab) -> bool {
    use cellar_app_core::model::{QueryState, TabKind};
    let TabKind::Query { state, .. } = &tab.kind else {
        return false;
    };
    let sql = app
        .query_editor(tab.id)
        .map(|editor| editor.sql.text.trim())
        .unwrap_or_default();
    !sql.is_empty() && !matches!(state, QueryState::Complete { .. })
}

pub fn render(app: &CellarApp, pane: Option<u8>) -> El {
    let p = &app.theme.palette;
    let active_id = pane
        .and_then(|pane| app.model.active_tab_in_pane(pane))
        .or_else(|| app.model.active_tab())
        .map(|tab| tab.id);
    let strip_focused = pane.is_none_or(|pane| app.model.focused_pane() == pane);
    let can_query = app.model.active_connection().is_some() || !app.model.connections().is_empty();
    let can_split = app.model.split().is_some() || app.model.tabs().len() > 1;
    let horizontal =
        app.model.split() == Some(cellar_app_core::model::SplitOrientation::Horizontal);
    let vertical = app.model.split() == Some(cellar_app_core::model::SplitOrientation::Vertical);

    let mut strip = row()
        .key(match pane {
            Some(pane) => format!("tab-strip-{pane}"),
            None => "tab-strip".into(),
        })
        .w_full()
        .h(p.tab_height)
        .items_end()
        .min_w(0.0)
        .fill(p.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.grid_line);

    let tabs = pane_tabs(app, pane);
    if tabs.is_empty() {
        strip = strip.child(
            row().h(p.tab_height).px(p.px(12.)).items_center().child(
                text("no tabs — double-click a table in the sidebar")
                    .font(TextStyle::new(p.px(11.5), 400.))
                    .color(p.fg_muted),
            ),
        );
    }
    for tab in tabs {
        strip = strip.child(tab_element(
            app,
            tab,
            active_id == Some(tab.id),
            strip_focused,
        ));
    }

    // `+`: a new query editor against the active connection.
    let plus = row()
        .key(match pane {
            Some(pane) => format!("new-query-{pane}"),
            None => "new-query".into(),
        })
        .h(p.tab_height)
        .w(p.px(28.))
        .center()
        .child(icon(&PLUS, p.px(12.)).color(p.fg_secondary).a11y_hidden());
    let plus = if can_query {
        plus.cursor(rune::Cursor::Pointer)
            .hover_fill(p.panel_raised)
            .help("New SQL query (⌘T)")
            .on_press(move |app: &mut CellarApp| {
                if let Some(pane) = pane {
                    app.model.focus_pane(pane);
                }
                app.new_query();
            })
    } else {
        plus.opacity(0.4)
    };

    strip.child(plus).child(pane_drop_target(pane, p)).child(
        row()
            .h_full()
            .items_center()
            .gap(p.px(1.))
            .px(p.px(6.))
            .border_sides([0.0, 0.0, 0.0, 1.0], p.border)
            .child(split_button(
                app,
                pane,
                "split-horizontal",
                &SPLIT_HORIZONTAL,
                horizontal,
                can_split,
                cellar_app_core::model::SplitOrientation::Horizontal,
            ))
            .child(split_button(
                app,
                pane,
                "split-vertical",
                &SPLIT_VERTICAL,
                vertical,
                can_split,
                cellar_app_core::model::SplitOrientation::Vertical,
            ))
            .child(reopen_button(app, pane, p))
            .child(
                row()
                    .key(match pane {
                        Some(pane) => format!("tab-menu-{pane}"),
                        None => "tab-menu".into(),
                    })
                    .size(p.px(22.), p.px(22.))
                    .center()
                    .radius(p.px(4.))
                    .hover_fill(p.panel_raised)
                    .cursor(rune::Cursor::Pointer)
                    .help("All actions (⌘K)")
                    .on_press(|app: &mut CellarApp| app.open_command_palette())
                    .child(
                        icon(&ELLIPSIS, p.px(12.))
                            .color(p.fg_tertiary)
                            .a11y_hidden(),
                    ),
            ),
    )
}

fn pane_drop_target(pane: Option<u8>, p: &CellarPalette) -> El {
    let mut target = el()
        .key(match pane {
            Some(pane) => format!("tab-strip-drop-{pane}"),
            None => "tab-strip-drop".into(),
        })
        .h_full()
        .grow(1.0)
        .min_w(p.px(12.));
    if let Some(pane) = pane {
        target = target
            .accepts_payload(|_app: &CellarApp, payload| TabDrag::from(payload).is_some())
            .on_payload_drop_as(move |app: &mut CellarApp, drag: &TabDrag, _point, _tx| {
                if app.model.move_tab_to_pane(drag.id, pane) {
                    app.modals.menus.dismiss();
                }
            });
    }
    target
}

/// `⌘⇧T`: pops the closed-tab stack. Dimmed with no history to reopen.
fn reopen_button(app: &CellarApp, pane: Option<u8>, p: &CellarPalette) -> El {
    let button = row()
        .key(match pane {
            Some(pane) => format!("reopen-closed-tab-{pane}"),
            None => "reopen-closed-tab".into(),
        })
        .size(p.px(22.), p.px(22.))
        .center()
        .radius(p.px(4.))
        .child(
            icon(&HISTORY, p.px(12.))
                .color(if app.has_closed_tabs() {
                    p.fg_secondary
                } else {
                    p.fg_muted
                })
                .a11y_hidden(),
        );
    if app.has_closed_tabs() {
        button
            .cursor(rune::Cursor::Pointer)
            .hover_fill(p.panel_raised)
            .help("Reopen closed tab (⌘⇧T)")
            .on_press(|app: &mut CellarApp| {
                app.reopen_closed_tab();
            })
    } else {
        button.opacity(0.45).help("No recently closed tabs")
    }
}

fn split_button(
    app: &CellarApp,
    pane: Option<u8>,
    key: &'static str,
    glyph: &'static rune::Icon,
    active: bool,
    enabled: bool,
    orientation: cellar_app_core::model::SplitOrientation,
) -> El {
    let p = &app.theme.palette;
    let button = row()
        .key(match pane {
            Some(pane) => format!("{key}-{pane}"),
            None => key.into(),
        })
        .size(p.px(22.), p.px(22.))
        .center()
        .radius(p.px(4.))
        .fill(if active {
            p.accent_soft
        } else {
            rune::Color::TRANSPARENT
        })
        .child(
            icon(glyph, p.px(12.))
                .color(if active { p.accent } else { p.fg_secondary })
                .a11y_hidden(),
        );
    if enabled {
        button
            .cursor(rune::Cursor::Pointer)
            .hover_fill(p.panel_raised)
            .help(match orientation {
                cellar_app_core::model::SplitOrientation::Horizontal => "Split down",
                cellar_app_core::model::SplitOrientation::Vertical => "Split right",
            })
            .on_press(move |app: &mut CellarApp| {
                app.model.toggle_split(orientation);
            })
    } else {
        button.opacity(0.45)
    }
}

fn tab_icon(tab: &cellar_app_core::model::WorkspaceTab) -> &'static rune::Icon {
    use cellar_app_core::model::TabKind;
    match tab.kind {
        TabKind::Table { .. } => &TABLE,
        TabKind::Query { .. } => &TERMINAL,
        TabKind::ErDiagram { .. } => &DIAGRAM,
        TabKind::SchemaCompare { .. } => &DIFF,
    }
}

fn tab_element(
    app: &CellarApp,
    tab: &cellar_app_core::model::WorkspaceTab,
    active: bool,
    strip_focused: bool,
) -> El {
    let p = &app.theme.palette;
    let id = tab.id;
    let title = tab.title.clone();
    let pinned = tab.pinned;
    let dirty = tab_is_dirty(app, tab);

    let mut element = row()
        .key(format!("tab-{id}"))
        .h(p.tab_height)
        .max_w(p.px(260.))
        .min_w(0.0)
        .items_center()
        .gap(p.px(6.))
        .pl(p.px(10.))
        .pr(p.px(8.))
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border)
        .fill(if active { p.bg } else { p.panel })
        .cursor(rune::Cursor::Pointer)
        .hover_fill(if active { p.bg } else { p.panel_raised })
        .on_drag_payload(move |_app: &CellarApp| {
            Some(DragPayload::tagged("cellar/tab", TabDrag { id }))
        })
        .on_payload_drop_as(move |app: &mut CellarApp, drag: &TabDrag, _point, _tx| {
            app.model.reorder_tab(drag.id, id);
        })
        .on_secondary_press(move |app: &mut CellarApp, point, _tx| {
            app.model.select_tab(id);
            app.modals.menus.tab = Some(modals::TabMenuState {
                tab_id: id,
                x: point.x,
                y: point.y,
            });
        })
        .on_press(move |app: &mut CellarApp| {
            app.model.select_tab(id);
        });

    if active && strip_focused {
        element = element.child(
            el().absolute(0.0, 0.0)
                .w(p.px(2.))
                .h(p.tab_height)
                .fill(p.accent)
                .a11y_hidden(),
        );
    }
    if active {
        // The active tab merges with the pane below it: paint over the strip's
        // bottom hairline so no line runs under the selected tab.
        element = element.child(
            el().absolute(0.0, (p.tab_height - 1.0).max(0.0))
                .w_full()
                .h(1.0)
                .fill(p.bg)
                .a11y_hidden(),
        );
    }

    let mut element = element
        .child(
            icon(tab_icon(tab), p.px(11.))
                .color(p.fg_secondary)
                .a11y_hidden(),
        )
        .child(
            text(title)
                .font(TextStyle::new(p.px(11.5), 400.).mono())
                .color(if active { p.fg } else { p.fg_secondary })
                .truncate()
                .grow(1.0),
        );

    if pinned {
        element = element.child(
            text("•")
                .font(TextStyle::new(p.px(10.), 400.))
                .color(p.accent)
                .a11y_hidden(),
        );
    }
    if dirty {
        element = element.child(
            row().key(format!("tab-{id}-dirty")).center().child(
                el().size(p.px(6.), p.px(6.))
                    .radius(p.px(3.))
                    .fill(p.fg_muted),
            ),
        );
    }

    element.child(
        row()
            .key(format!("tab-{id}-close"))
            .size(p.px(16.), p.px(16.))
            .center()
            .radius(p.px(3.))
            .hover_fill(p.panel_raised)
            .cursor(rune::Cursor::Pointer)
            .help("Close tab")
            .on_press(move |app: &mut CellarApp| close_tab(app, id))
            .child(
                icon(&CLOSE, p.px(10.))
                    .color(if active { p.fg_secondary } else { p.fg_muted })
                    .a11y_hidden(),
            ),
    )
}

/// Close one tab and drop the widget state it retained.
pub fn close_tab(app: &mut CellarApp, id: u64) {
    app.close_tab(id);
}

/// The tab context menu, when one is open.
pub fn render_menu(app: &CellarApp, layer: &mut Vec<El>) {
    let Some(menu) = app.modals.menus.tab.as_ref() else {
        return;
    };
    let Some(tab) = app.model.tabs().iter().find(|tab| tab.id == menu.tab_id) else {
        return;
    };
    let id = tab.id;
    let pinned = tab.pinned;
    let title = tab.title.clone();
    let is_table = matches!(tab.kind, cellar_app_core::model::TabKind::Table { .. });
    let pane = app.model.tab_pane(id);
    let pane_ids: Vec<u64> = app
        .model
        .tabs()
        .iter()
        .filter(|tab| app.model.tab_pane(tab.id) == pane)
        .map(|tab| tab.id)
        .collect();
    let index = pane_ids
        .iter()
        .position(|candidate| *candidate == id)
        .unwrap_or(0);
    let others: Vec<u64> = pane_ids
        .iter()
        .copied()
        .filter(|candidate| *candidate != id)
        .collect();
    let right: Vec<u64> = pane_ids.iter().copied().skip(index + 1).collect();
    let all: Vec<u64> = pane_ids.clone();
    let split = app.model.split();
    let other_pane = 1 - pane.min(1);

    let mut menu_builder = Menu::new("tab-context")
        .label("Tab actions")
        .open(true)
        .at(menu.x, menu.y)
        .on_close(|app: &mut CellarApp| app.modals.menus.tab = None);

    menu_builder = menu_builder.item(menus::item("Close", &CLOSE).on_select_tx(
        move |app: &mut CellarApp, _tx| {
            app.modals.menus.tab = None;
            close_tab(app, id);
        },
    ));
    for (label, targets, glyph) in [
        ("Close Others", others, &CLOSE),
        ("Close Tabs to the Right", right, &CLOSE),
        ("Close All", all, &CLOSE),
    ] {
        let mut item = menus::item(label, glyph);
        if !targets.is_empty() {
            item = item.on_select_tx(move |app: &mut CellarApp, _tx| {
                app.modals.menus.tab = None;
                for id in &targets {
                    app.close_tab(*id);
                }
            });
        }
        menu_builder = menu_builder.item(item);
    }
    menu_builder = menu_builder.separator();
    menu_builder = menu_builder.item(
        menus::item(if pinned { "Unpin tab" } else { "Pin tab" }, &HISTORY)
            .checked(pinned)
            .on_select_tx(move |app: &mut CellarApp, _tx| {
                app.model.toggle_tab_pin(id);
                app.modals.menus.tab = None;
            }),
    );
    if split.is_some() {
        menu_builder = menu_builder.item(
            menus::item("Move to Other Split", &SPLIT_VERTICAL).on_select_tx(
                move |app: &mut CellarApp, _tx| {
                    app.model.move_tab_to_pane(id, other_pane);
                    app.modals.menus.tab = None;
                },
            ),
        );
    } else {
        menu_builder =
            menu_builder.item(menus::item("Move to Split", &SPLIT_VERTICAL).on_select_tx(
                move |app: &mut CellarApp, _tx| {
                    app.model.drop_tab_to_split(
                        id,
                        cellar_app_core::model::SplitOrientation::Vertical,
                        1,
                    );
                    app.modals.menus.tab = None;
                },
            ));
    }
    menu_builder = menu_builder.item(
        menus::item(
            if is_table {
                "Copy qualified name"
            } else {
                "Copy title"
            },
            &crate::assets::COPY,
        )
        .on_select_tx(move |app: &mut CellarApp, tx: &mut rune::Tx| {
            tx.copy(title.clone());
            app.modals.menus.tab = None;
        }),
    );
    menus::push_layer(menu_builder, &app.theme.kit, layer);
}
