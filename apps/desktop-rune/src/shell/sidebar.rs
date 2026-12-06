//! The connections sidebar: filter, header menu, folder groups with inline
//! rename and drag-to-reorder, connection rows, and the schema tree beneath an
//! expanded connection.

use cellar_app_core::domain::sidebar_drag::{
    DraggedSidebarItem, SidebarDragKind, SidebarDropTarget,
};
use cellar_app_core::domain::sidebar_layout::{self, SidebarItem};
use cellar_app_core::model::ConnectionState;
use cellar_core::driver::ConnectionConfig;
use rune::{Color, DragPayload, El, TextStyle, col, el, icon, row, text};
use rune_kit::Kit;

use crate::assets::{
    CHEVRON_DOWN, CHEVRON_RIGHT, CLOSE, ELLIPSIS, FOLDER, FOLDER_OPEN, PLUS, SEARCH, SETTINGS,
};
use crate::state::CellarApp;
use crate::theme::CellarPalette;
use crate::widgets;

use super::{commands, schema_tree};

/// The in-app drag payload a sidebar row carries.
pub fn drag_payload(item: DraggedSidebarItem) -> DragPayload {
    DragPayload::tagged("cellar/sidebar", item)
}

fn is_sidebar_drag(payload: &DragPayload) -> Option<&DraggedSidebarItem> {
    (payload.tag() == Some("cellar/sidebar"))
        .then(|| payload.downcast_ref::<DraggedSidebarItem>())
        .flatten()
}

pub fn render(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let filter = app.sidebar.filter.text.trim().to_lowercase();
    let filtering = !filter.is_empty();

    let mut list = row_list(app, &filter, filtering, p);
    if app.model.connections().is_empty() && app.sidebar_layout.items.is_empty() {
        list = list.child(empty_hint(p));
    }
    if !filtering {
        list = list.child(root_drop_end(app, p));
    }

    col()
        .key("sidebar")
        .w_full()
        .h_full()
        .min_w(0.0)
        .fill(p.panel)
        .child(header(app, p))
        .child(filter_row(app, p))
        .child(widgets::scrollbar(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .key("connection-list")
                        .w_full()
                        .gap(p.px(1.))
                        .pb(p.px(12.))
                        .child(list),
                ),
            p,
        ))
        .child(settings_bar(p, k))
}

fn header(app: &CellarApp, p: &CellarPalette) -> El {
    let count = app.model.connections().len();
    row()
        .key("sidebar-header")
        .w_full()
        .h(p.px(28.))
        .pl(p.px(10.))
        .pr(p.px(8.))
        .items_center()
        .justify_between()
        .child(
            row()
                .items_center()
                .gap(p.px(6.))
                .child(
                    text("Connections")
                        .font(TextStyle::new(p.px(10.5), 600.))
                        .text_case(rune::TextCase::Uppercase)
                        .color(p.fg_muted),
                )
                .child(
                    row()
                        .h(p.px(15.))
                        .px(p.px(6.))
                        .center()
                        .radius(p.px(8.))
                        .fill(p.panel_raised)
                        .child(
                            text(count.to_string())
                                .font(TextStyle::new(p.px(10.), 500.))
                                .color(p.fg_muted),
                        ),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(p.px(1.))
                .child(
                    row()
                        .key("sidebar-new-connection")
                        .size(p.px(22.), p.px(22.))
                        .center()
                        .radius(p.px(4.))
                        .hover_group()
                        .hover_fill(p.panel_raised)
                        .cursor(rune::Cursor::Pointer)
                        .help("New connection")
                        .on_press(|app: &mut CellarApp| app.open_connection_editor(None))
                        .child(
                            icon(&PLUS, p.px(12.))
                                .color(p.fg_muted)
                                .group_color(p.fg)
                                .a11y_hidden(),
                        ),
                )
                .child(
                    row()
                        .key("sidebar-menu")
                        .size(p.px(22.), p.px(22.))
                        .center()
                        .radius(p.px(4.))
                        .hover_group()
                        .hover_fill(p.panel_raised)
                        .cursor(rune::Cursor::Pointer)
                        .help("Connection actions")
                        .on_any_press(|app: &mut CellarApp, button, point, _tx| {
                            if button != rune::PointerButton::Primary || !inside(&point) {
                                return;
                            }
                            app.modals.menus.sidebar_actions =
                                Some(crate::state::modals::SidebarActionsMenuState {
                                    x: point.window_x,
                                    y: point.window_y,
                                });
                        })
                        .child(
                            icon(&ELLIPSIS, p.px(12.))
                                .color(p.fg_muted)
                                .group_color(p.fg)
                                .a11y_hidden(),
                        ),
                ),
        )
}

/// The filter row: `inset` fill, a hairline `border`, the placeholder when
/// empty with the `⌘F` hint, and a clear button once typed in.
fn filter_row(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let typed = !app.sidebar.filter.text.is_empty();
    let mut field = row()
        .w_full()
        .h(p.px(28.))
        .mx(p.px(8.))
        .mb(p.px(6.))
        .px(p.px(8.))
        .items_center()
        .gap(p.px(6.))
        .radius(p.px(4.))
        .border(1.0, p.border)
        .fill(p.inset)
        .child(icon(&SEARCH, p.px(11.)).color(p.fg_muted).a11y_hidden())
        .child(
            widgets::compact_input(&app.sidebar.filter, "Filter…", p)
                .height(p.px(20.))
                .text_style(TextStyle::new(p.px(12.), 400.).lh(p.px(16.)))
                .placeholder("Filter…")
                .on_edit(|app: &mut CellarApp| &mut app.sidebar.filter)
                .build(k)
                .key("sidebar-filter")
                .grow(1.0),
        );
    if typed {
        field = field.child(
            row()
                .key("sidebar-filter-clear")
                .size(p.px(16.), p.px(16.))
                .center()
                .radius(p.px(3.))
                .hover_fill(p.panel_raised)
                .cursor(rune::Cursor::Pointer)
                .help("Clear filter")
                .on_press(|app: &mut CellarApp| {
                    app.sidebar.filter = rune::TextEdit::new("");
                    app.sidebar.focused_node = None;
                })
                .child(icon(&CLOSE, p.px(10.)).color(p.fg_tertiary).a11y_hidden()),
        );
    } else {
        field = field.child(widgets::keycap("⌘F", p));
    }
    field
}

/// The pinned bottom bar: a hairline divider over the Settings row.
fn settings_bar(p: &CellarPalette, _k: &Kit) -> El {
    row()
        .key("sidebar-settings")
        .w_full()
        .h(p.px(39.))
        .py(p.px(6.))
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(
            row()
                .w_full()
                .h(p.px(27.))
                .px(p.px(14.))
                .items_center()
                .gap(p.px(6.))
                .hover_group()
                .hover_fill(p.panel_raised)
                .cursor(rune::Cursor::Pointer)
                .help("Settings (⌘,)")
                .on_press(|app: &mut CellarApp| {
                    app.open_settings(
                        cellar_app_core::domain::settings_search::SettingsCategory::Appearance,
                    );
                })
                .child(
                    icon(&SETTINGS, p.px(12.))
                        .color(p.fg_secondary)
                        .a11y_hidden(),
                )
                .child(
                    text("Settings")
                        .font(TextStyle::new(p.px(12.), 400.))
                        .color(p.fg_secondary)
                        .group_color(p.fg),
                ),
        )
}

fn empty_hint(p: &CellarPalette) -> El {
    col()
        .w_full()
        .gap(p.px(6.))
        .child(
            row()
                .key("sidebar-empty-new-connection")
                .mx(p.px(8.))
                .h(p.px(30.))
                .px(p.px(8.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(4.))
                .border(1.0, p.border)
                .hover_border(p.accent.alpha(0.55))
                .hover_fill(p.accent_soft)
                .cursor(rune::Cursor::Pointer)
                .help("New connection (⌘N)")
                .on_press(|app: &mut CellarApp| app.open_connection_editor(None))
                .child(icon(&PLUS, p.px(11.)).color(p.fg_tertiary).a11y_hidden())
                .child(
                    text("New connection")
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_secondary),
                ),
        )
        .child(
            col()
                .w_full()
                .items_center()
                .py(p.px(8.))
                .gap(p.px(2.))
                .child(
                    text("No saved connections")
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_secondary),
                )
                .child(
                    text("Add one to browse a schema")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                ),
        )
}

/// Every root row: layout items first, then any connection the layout missed.
fn row_list(app: &CellarApp, filter: &str, filtering: bool, p: &CellarPalette) -> El {
    let mut list = col().w_full();
    let placed: Vec<&str> = app
        .sidebar_layout
        .items
        .iter()
        .flat_map(|item| match item {
            SidebarItem::Connection { id } => vec![id.as_str()],
            SidebarItem::Folder { children, .. } => children.iter().map(String::as_str).collect(),
        })
        .collect();

    for (index, item) in app.sidebar_layout.items.iter().enumerate() {
        match item {
            SidebarItem::Connection { id } => {
                let Some(config) = app
                    .model
                    .connections()
                    .iter()
                    .find(|config| &config.id == id)
                else {
                    continue;
                };
                if filtering && !sidebar_layout::connection_matches(config, filter) {
                    continue;
                }
                list = list.child(drop_target(
                    SidebarDropTarget::Root(index),
                    col()
                        .key(format!("drag-connection-{id}"))
                        .w_full()
                        .child(connection_row(app, config, p))
                        .children(
                            app.model
                                .connection_expanded(id)
                                .then(|| schema_tree::render(app, config, p)),
                        ),
                ));
            }
            SidebarItem::Folder {
                id,
                name,
                collapsed,
                children,
                color,
            } => {
                let visible: Vec<(usize, &ConnectionConfig)> = children
                    .iter()
                    .enumerate()
                    .filter_map(|(child_index, child_id)| {
                        let config = app
                            .model
                            .connections()
                            .iter()
                            .find(|config| &config.id == child_id)?;
                        (!filtering || sidebar_layout::connection_matches(config, filter))
                            .then_some((child_index, config))
                    })
                    .collect();
                if filtering && visible.is_empty() {
                    continue;
                }
                let expanded = filtering || !collapsed;
                list = list.child(folder_group(
                    app,
                    id,
                    name,
                    color.as_deref(),
                    expanded,
                    &visible,
                    p,
                ));
            }
        }
    }

    let unplaced: Vec<&ConnectionConfig> = app
        .model
        .connections()
        .iter()
        .filter(|config| !placed.contains(&config.id.as_str()))
        .filter(|config| !filtering || sidebar_layout::connection_matches(config, filter))
        .collect();
    for (offset, config) in unplaced.into_iter().enumerate() {
        let index = app.sidebar_layout.items.len() + offset;
        list = list.child(drop_target(
            SidebarDropTarget::Root(index),
            col()
                .key(format!("drag-connection-{}", config.id))
                .w_full()
                .child(connection_row(app, config, p))
                .children(
                    app.model
                        .connection_expanded(&config.id)
                        .then(|| schema_tree::render(app, config, p)),
                ),
        ));
    }
    list
}

#[allow(clippy::too_many_arguments)]
fn folder_group(
    app: &CellarApp,
    id: &str,
    name: &str,
    color: Option<&str>,
    expanded: bool,
    visible: &[(usize, &ConnectionConfig)],
    p: &CellarPalette,
) -> El {
    let accent = color.and_then(rune::color::hex);
    let renaming = app
        .sidebar
        .folder_rename_id
        .as_deref()
        .is_some_and(|renaming| renaming == id)
        && app.sidebar.folder_rename.is_some();
    let count = visible.len();

    let mut header = row()
        .key(format!("folder-{id}"))
        .w_full()
        .h(p.px(26.))
        .px(p.px(6.))
        .items_center()
        .gap(p.px(4.))
        .radius(p.px(3.))
        .hover_group()
        .hover_fill(p.panel_muted)
        .cursor(rune::Cursor::Pointer)
        .on_drag_payload({
            let dragged = drag_payload(DraggedSidebarItem {
                kind: SidebarDragKind::Folder,
                id: id.to_owned(),
                label: name.to_owned(),
            });
            move |_app: &CellarApp| Some(dragged.clone())
        })
        .on_press({
            let folder = id.to_owned();
            move |app: &mut CellarApp| commands::toggle_folder(app, &folder)
        })
        .on_secondary_press({
            let id = id.to_owned();
            move |app: &mut CellarApp, point, _tx| {
                app.modals.menus.folder = Some(crate::state::modals::FolderMenuState {
                    folder_id: id.clone(),
                    x: point.x,
                    y: point.y,
                });
            }
        });

    if let Some(accent) = accent {
        header = header.child(el().absolute(0.0, 0.0).w(p.px(2.)).h_full().fill(accent));
    }
    header = header
        .child(
            row().size(p.px(14.), p.px(14.)).center().child(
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
            ),
        )
        .child(
            row().size(p.px(14.), p.px(14.)).center().child(
                icon(if expanded { &FOLDER_OPEN } else { &FOLDER }, p.px(12.))
                    .color(accent.unwrap_or(p.fg_tertiary))
                    .a11y_hidden(),
            ),
        );

    if renaming {
        let k = &app.theme.kit;
        header = header.child(
            row()
                .min_w(0.0)
                .h(p.px(20.))
                .grow(1.0)
                .px(p.px(4.))
                .items_center()
                .radius(p.px(3.))
                .border(1.0, p.fg_muted)
                .fill(p.inset)
                .child(compact_rename(app, p, k)),
        );
    } else {
        header = header.child(
            text(name)
                .font(TextStyle::new(p.px(11.5), 500.))
                .color(p.fg)
                .truncate()
                .min_w(0.0)
                .grow(1.0),
        );
    }

    header = header
        .child(
            text(count.to_string())
                .font(TextStyle::new(p.px(10.5), 500.))
                .color(p.fg_muted)
                .pr(p.px(4.)),
        )
        .child(
            row()
                .key(format!("folder-actions-{id}"))
                .size(p.px(20.), p.px(20.))
                .center()
                .radius(p.px(3.))
                .group_opacity(0.0, 1.0)
                .hover_fill(p.panel_raised)
                .cursor(rune::Cursor::Pointer)
                .help("Folder actions")
                .on_any_press({
                    let id = id.to_owned();
                    move |app: &mut CellarApp, button, point, _tx| {
                        if button != rune::PointerButton::Primary || !inside(&point) {
                            return;
                        }
                        app.modals.menus.folder = Some(crate::state::modals::FolderMenuState {
                            folder_id: id.clone(),
                            x: point.window_x,
                            y: point.window_y,
                        });
                    }
                })
                .child(icon(&ELLIPSIS, p.px(11.)).color(p.fg_muted).a11y_hidden()),
        );

    let drop_child_index = if expanded { 0 } else { count };

    let mut group = col().w_full().min_w(0.0).child(drop_target(
        SidebarDropTarget::Folder(id.to_owned(), drop_child_index),
        header,
    ));

    // Folder children are indented by their own left margin, so the column that
    // holds them reserves that margin: `w_full` rows then end at the sidebar's
    // edge instead of 13 pt past it, which clipped their counts and badges.
    let mut children = col().w_full().min_w(0.0).pr(p.px(13.));

    if expanded {
        if count == 0 {
            group = group.child(
                row()
                    .key(format!("folder-empty-{id}"))
                    .ml(p.px(21.))
                    .mr(p.px(8.))
                    .my(p.px(2.))
                    .px(p.px(8.))
                    .py(p.px(4.))
                    .radius(p.px(4.))
                    .border(1.0, p.border)
                    .border_dash(3.0, 2.0)
                    .child(
                        text("empty folder")
                            .font(TextStyle::new(p.px(11.), 400.))
                            .color(p.fg_muted),
                    ),
            );
        }
        for (child_index, config) in visible {
            let border = accent.map_or(p.border, |accent| Color { a: 0.45, ..accent });
            children = children.child(drop_target(
                SidebarDropTarget::Folder(id.to_owned(), *child_index),
                col()
                    .key(format!("drag-folder-{id}-{}", config.id))
                    .w_full()
                    .min_w(0.0)
                    .ml(p.px(13.))
                    .border_sides([0.0, 0.0, 0.0, 1.0], border)
                    .child(connection_row(app, config, p))
                    .children(
                        app.model
                            .connection_expanded(&config.id)
                            .then(|| schema_tree::render(app, config, p)),
                    ),
            ));
        }
        if count > 0 {
            group = group.child(children);
        }
    }
    group
}

fn compact_rename(app: &CellarApp, p: &CellarPalette, k: &Kit) -> El {
    let Some(draft) = app.sidebar.folder_rename.as_ref() else {
        return text("").a11y_hidden();
    };
    widgets::compact_input(draft, "Folder name", p)
        .height(p.px(18.))
        .on_edit(|app: &mut CellarApp| {
            app.sidebar
                .folder_rename
                .as_mut()
                .expect("rename input renders only with a draft")
        })
        .on_submit(|app: &mut CellarApp, _tx| commands::commit_folder_rename(app))
        .on_key(|app: &mut CellarApp, event, _tx| {
            if event.key == rune::Key::Escape {
                commands::cancel_folder_rename(app);
                return true;
            }
            false
        })
        .build(k)
        .key("folder-rename-input")
        .w_full()
}

fn connection_row(app: &CellarApp, config: &ConnectionConfig, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let id = config.id.clone();
    let expanded = app.model.connection_expanded(&id);
    let state = app.model.connection_state(&id).clone();
    let production = config.env_tag == Some(cellar_core::driver::EnvTag::Prod);
    let state_color = match state {
        ConnectionState::Disconnected => p.fg_disabled,
        ConnectionState::Connecting | ConnectionState::Disconnecting => p.warn,
        ConnectionState::Connected => p.insert,
        ConnectionState::Error(_) => p.prod,
    };
    let name = config.name.clone();
    let accent = config.color.as_deref().and_then(rune::color::hex);
    let connect = id.clone();
    let expand = id.clone();

    let mut element = row()
        .key(format!("connection-{id}"))
        .w_full()
        .h(p.px(26.))
        .pl(p.px(4.))
        .pr(p.px(6.))
        .items_center()
        .gap(p.px(4.))
        .radius(p.px(3.))
        .cursor(rune::Cursor::Pointer)
        .hover_fill(p.panel_muted)
        .on_drag_payload({
            let dragged = drag_payload(DraggedSidebarItem {
                kind: SidebarDragKind::Connection,
                id: id.clone(),
                label: name.clone(),
            });
            move |_app: &CellarApp| Some(dragged.clone())
        })
        .on_press(move |app: &mut CellarApp| toggle_connection(app, &expand))
        .on_double_press(move |app: &mut CellarApp| app.spawn_connect(connect.clone()))
        .on_secondary_press({
            let id = id.clone();
            move |app: &mut CellarApp, point, _tx| {
                app.model.select_connection(&id);
                app.modals.menus.connection = Some(crate::state::modals::ConnectionMenuState {
                    connection_id: id.clone(),
                    x: point.x,
                    y: point.y,
                    show_folders: false,
                });
            }
        });

    if let Some(accent) = accent {
        element = element.child(el().absolute(0.0, 0.0).w(p.px(2.)).h_full().fill(accent));
    }

    element = element
        .child(
            row().size(p.px(14.), p.px(14.)).center().child(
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
            ),
        )
        .child(
            text(name)
                .font(k.ty.small)
                .color(p.fg)
                .truncate()
                .min_w(0.0)
                .grow(1.0),
        );

    if production {
        element = element.child(prod_pill(p));
    }
    element.child(
        el().ml(p.px(4.))
            .size(p.px(6.), p.px(6.))
            .radius(p.px(3.))
            .fill(state_color)
            .label("connection state"),
    )
}

/// The `PROD` tag beside a production connection: a 9 point warning wash with no
/// border, as GPUI draws it.
fn prod_pill(p: &CellarPalette) -> El {
    row()
        .px(p.px(4.))
        .center()
        .radius(p.px(3.))
        .fill(p.warn_soft)
        .child(
            text("PROD")
                .font(TextStyle::new(p.px(9.), 400.))
                .color(p.warn),
        )
}

/// Click semantics shared by a row press: expand (and connect) or collapse.
fn toggle_connection(app: &mut CellarApp, id: &str) {
    app.model.select_connection(id);
    let expand = app.model.toggle_connection_expanded(id);
    if expand && !matches!(app.model.connection_state(id), ConnectionState::Connected) {
        app.spawn_connect(id.to_owned());
    }
}

/// Whether an observed press landed inside the observer's own element.
fn inside(point: &rune::PointerEvent) -> bool {
    point.x >= 0.0 && point.y >= 0.0 && point.x <= point.w && point.y <= point.h
}

fn drop_target(target: SidebarDropTarget, child: El) -> El {
    child
        .accepts_payload(|_app: &CellarApp, payload| is_sidebar_drag(payload).is_some())
        .on_payload_drop_as(
            move |app: &mut CellarApp, drag: &DraggedSidebarItem, _point, _tx| {
                commands::apply_sidebar_drop(app, drag, target.clone());
            },
        )
}

fn root_drop_end(app: &CellarApp, p: &CellarPalette) -> El {
    let index = app.sidebar_layout.items.len();
    drop_target(
        SidebarDropTarget::Root(index),
        el().key("sidebar-drop-end")
            .mx(p.px(8.))
            .h(p.px(2.))
            .fill(Color::TRANSPARENT),
    )
}
