//! The window shell: titlebar, tab strip, sidebar, workspace area, status bar.
//!
//! [`render`] produces the body element and appends any overlays the shell owns
//! to `layer`; `lib.rs` composes them with `rune_kit::root`.

use rune::{Cx, El, TextStyle, col, el, icon, row, text};
use rune_kit::SplitPane;

use crate::assets::{CELLAR_MARK, CHEVRON_DOWN, CHEVRON_RIGHT, ELLIPSIS, PLUS, REFRESH, SETTINGS};
use crate::grid;
use crate::modals;
use crate::state::workspace_ui::tab_key;
use crate::state::{BottomPanelTabChoice, CellarApp};
use crate::theme::CellarPalette;
use crate::widgets;
use crate::workspaces;
use crate::{MIN_MAIN_WIDTH, MIN_SIDEBAR_WIDTH, STATUS_BAR_HEIGHT, TITLEBAR_HEIGHT};

/// The whole window body.
pub fn render(app: &CellarApp, cx: &mut Cx<CellarApp>, layer: &mut Vec<El>) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let insets = cx.chrome_insets();
    let (width, height) = cx.window_size();
    app.note_system_dark(cx.system_dark());
    app.note_window_size((width, height));

    let titlebar = titlebar(app, p, &insets, width);
    let status = status_bar(app, p);

    let workspace_area = col()
        .key("workspace-area")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(tab_strip(app, p))
        .child(widgets::divider(p))
        .child(workspace(app, cx, layer, p));

    let main = col()
        .key("main-column")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(workspace_area);

    let mut middle = row().key("middle").w_full().grow(1.0).min_h(0.0);
    if app.panels.sidebar_open {
        let ratio = app.panels.sidebar_ratio(width);
        middle = middle.child(
            widgets::panel_resize_handle(
                SplitPane::horizontal(ratio, sidebar(app, cx, p), main)
                    .key("workspace-split")
                    .min_sizes(MIN_SIDEBAR_WIDTH, MIN_MAIN_WIDTH)
                    .on_change(|app: &mut CellarApp, ratio| {
                        app.panels.split_ratio = ratio;
                        app.panels.sidebar_width =
                            (ratio * (app.window_width() - 1.0)).max(MIN_SIDEBAR_WIDTH);
                    }),
                "Resize connections sidebar",
                p,
            )
            .build(k),
        );
    } else {
        middle = middle.child(main);
    }
    if app.panels.ai_panel_open {
        middle = middle.child(workspaces::render_ai_panel(app));
    }

    let body = col()
        .key("shell-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(middle);
    let body = if app.panels.bottom_panel_open {
        body.child(widgets::divider(p))
            .child(workspaces::render_bottom_panel(app))
    } else {
        body
    };

    modals::render_overlays(app, cx, layer);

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
        .child(status)
}

fn titlebar(app: &CellarApp, p: &CellarPalette, insets: &rune::ChromeInsets, width: f32) -> El {
    let k = &app.theme.kit;
    let _ = width;
    let title = app
        .model
        .active_tab()
        .map(|tab| tab.title.clone())
        .unwrap_or_else(|| "Cellar".into());
    let connection = app
        .model
        .active_connection()
        .map(|config| config.name.clone())
        .unwrap_or_else(|| "No connection".into());
    let has_pending = app
        .active_tab_id()
        .and_then(|id| app.table_grid(id))
        .and_then(|grid| grid.grid.as_ref())
        .is_some_and(|grid| grid.pending_count() > 0);

    row()
        .key("titlebar")
        .w_full()
        .h(TITLEBAR_HEIGHT)
        .items_center()
        .pl(crate::titlebar_lead(insets.leading, p.px(10.)))
        .pr(insets.trailing + p.px(12.))
        .gap(p.px(8.))
        .fill(p.panel)
        .window_drag()
        .child(icon(&CELLAR_MARK, p.px(14.)).color(p.accent).a11y_hidden())
        .child(text(&title).font(k.ty.small).color(p.fg))
        .child(
            text(connection)
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted),
        )
        .children(has_pending.then(|| {
            row()
                .px(p.px(6.))
                .h(p.px(16.))
                .center()
                .radius(p.px(3.))
                .fill(p.update_soft)
                .child(
                    text("pending")
                        .font(TextStyle::new(p.px(10.5), 500.))
                        .color(p.warn),
                )
        }))
        .child(el().grow(1.0))
        .child(toolbar_icon(
            "titlebar-refresh",
            &REFRESH,
            "Refresh schema",
            p,
            |app: &mut CellarApp| {
                if let Some(id) = app
                    .model
                    .active_connection()
                    .map(|config| config.id.clone())
                {
                    app.spawn_refresh_connection(id);
                }
            },
        ))
        .child(toolbar_icon(
            "titlebar-settings",
            &SETTINGS,
            "Settings",
            p,
            |app: &mut CellarApp| {
                app.open_settings(
                    cellar_app_core::domain::settings_search::SettingsCategory::Appearance,
                );
            },
        ))
}

fn toolbar_icon(
    key: &'static str,
    glyph: &'static rune::Icon,
    label: &'static str,
    p: &CellarPalette,
    on_press: impl Fn(&mut CellarApp) + 'static,
) -> El {
    row()
        .key(key)
        .size(p.px(22.), p.px(20.))
        .center()
        .radius(p.px(4.))
        .hover_fill(p.menu_hover)
        .on_press(on_press)
        .child(icon(glyph, p.px(12.)).color(p.fg_muted).label(label))
}

fn tab_strip(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let active = app.active_tab_id();
    let mut strip = row()
        .key("tab-strip")
        .w_full()
        .h(app.theme.palette.tab_height)
        .items_center()
        .px(p.px(6.))
        .gap(p.px(2.))
        .fill(p.panel);
    for tab in app.model.tabs() {
        let id = tab.id;
        let selected = active == Some(id);
        let title = tab.title.clone();
        let pinned = tab.pinned;
        strip = strip.child(
            row()
                .key(format!("tab-{id}"))
                .h(app.theme.palette.tab_height - p.px(6.))
                .px(p.px(8.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(4.))
                .fill(if selected { p.panel_raised } else { p.panel })
                .hover_fill(p.menu_hover)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |app: &mut CellarApp| {
                    app.model.select_tab(id);
                })
                .child(text(title).font(k.ty.small).color(if selected {
                    p.fg
                } else {
                    p.fg_secondary
                }))
                .children(pinned.then(|| {
                    text("•")
                        .font(TextStyle::new(p.px(10.), 400.))
                        .color(p.accent)
                }))
                .child(
                    row()
                        .key(format!("tab-{id}-close"))
                        .size(p.px(14.), p.px(14.))
                        .center()
                        .radius(p.px(3.))
                        .hover_fill(p.menu_hover)
                        .on_press(move |app: &mut CellarApp| {
                            app.model.close_tab(id);
                            app.forget_tab(id);
                        })
                        .child(
                            icon(&crate::assets::CLOSE, p.px(9.))
                                .color(p.fg_muted)
                                .label("Close tab"),
                        ),
                ),
        );
    }
    strip
        .child(el().grow(1.0))
        .child(toolbar_icon(
            "new-query",
            &PLUS,
            "New query",
            p,
            |app: &mut CellarApp| {
                app.new_query();
            },
        ))
        .child(toolbar_icon(
            "tab-menu",
            &ELLIPSIS,
            "All actions (⌘K)",
            p,
            |app: &mut CellarApp| app.open_command_palette(),
        ))
}

/// The active tab's workspace, or the empty state.
fn workspace(
    app: &CellarApp,
    cx: &mut Cx<CellarApp>,
    layer: &mut Vec<El>,
    p: &CellarPalette,
) -> El {
    let Some(tab) = app.model.active_tab() else {
        return empty_state(app, p);
    };
    match &tab.kind {
        cellar_app_core::model::TabKind::Table { .. } => {
            grid::render_table_workspace(app, &tab_key(tab.id), cx, layer)
        }
        cellar_app_core::model::TabKind::Query { .. } => {
            workspaces::render_query_workspace(app, &tab_key(tab.id), cx, layer)
        }
        cellar_app_core::model::TabKind::ErDiagram { .. } => {
            workspaces::render_er_diagram(app, &tab_key(tab.id))
        }
        cellar_app_core::model::TabKind::SchemaCompare { .. } => {
            workspaces::render_schema_compare(app, &tab_key(tab.id))
        }
    }
}

fn empty_state(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let connections = app.model.connections().len();
    let subtitle = if connections == 0 {
        "Connect to a database to browse schemas, run SQL, and review changes before commit."
    } else {
        "Pick a connection, open a table, or press ⌘T for a new query."
    };
    col()
        .key("empty-state")
        .grow(1.0)
        .h_full()
        .center()
        .fill(p.bg)
        .child(
            col()
                .items_center()
                .gap(p.px(10.))
                .px(p.px(40.))
                .py(p.px(32.))
                .w(p.px(420.))
                .radius(p.px(12.))
                .border(1.0, p.border)
                .fill(p.panel)
                .child(widgets::hero_mark(p))
                .child(
                    text("Welcome to Cellar")
                        .font(TextStyle::new(p.px(21.), 600.))
                        .color(p.fg)
                        .align(rune::Align::Center),
                )
                .child(
                    text(subtitle)
                        .w(p.px(340.))
                        .wrap()
                        .font(k.ty.ui)
                        .color(p.fg_muted)
                        .align(rune::Align::Center),
                )
                .child(
                    row()
                        .gap(p.px(8.))
                        .child(
                            widgets::primary_button("New connection")
                                .on_press(|app: &mut CellarApp| app.open_connection_editor(None))
                                .build(k),
                        )
                        .child(
                            widgets::ghost_button("New query")
                                .on_press(|app: &mut CellarApp| {
                                    app.new_query();
                                })
                                .build(k),
                        ),
                ),
        )
}

fn sidebar(app: &CellarApp, _cx: &mut Cx<CellarApp>, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let filter = app.sidebar.filter.text.trim().to_lowercase();
    let mut list = col()
        .key("connection-list")
        .w_full()
        .gap(p.px(1.))
        .py(p.px(4.));
    for config in app.model.connections() {
        if !filter.is_empty()
            && !cellar_app_core::domain::sidebar_layout::connection_matches(config, &filter)
        {
            continue;
        }
        list = list.child(connection_row(app, config, p));
    }
    if app.model.connections().is_empty() {
        list = list
            .child(
                text("No saved connections")
                    .font(k.ty.small)
                    .color(p.fg_secondary)
                    .px(p.px(10.))
                    .py(p.px(6.)),
            )
            .child(
                text("Add one to browse a schema")
                    .font(k.ty.small)
                    .color(p.fg_muted)
                    .px(p.px(10.)),
            );
    }

    col()
        .key("sidebar")
        .w_full()
        .h_full()
        .fill(p.panel)
        .child(
            row()
                .h(p.px(30.))
                .px(p.px(10.))
                .items_center()
                .justify_between()
                .child(
                    text("Connections")
                        .font(TextStyle::new(p.px(11.), 600.))
                        .color(p.fg_tertiary)
                        .text_case(rune::TextCase::Uppercase),
                )
                .child(
                    row()
                        .gap(p.px(2.))
                        .child(toolbar_icon(
                            "new-connection",
                            &PLUS,
                            "New connection",
                            p,
                            |app: &mut CellarApp| app.open_connection_editor(None),
                        ))
                        .child(toolbar_icon(
                            "import-connections",
                            &ELLIPSIS,
                            "Import connections",
                            p,
                            |app: &mut CellarApp| {
                                app.modals.connection_import =
                                    Some(crate::state::modals::ConnectionImportState {
                                        source: crate::state::modals::ImportSource::DataGrip,
                                        candidates: Vec::new(),
                                        skipped: Vec::new(),
                                        message: None,
                                        importing: false,
                                    });
                            },
                        )),
                ),
        )
        .child(widgets::divider(p))
        .child(
            row()
                .h(p.px(28.))
                .mx(p.px(8.))
                .my(p.px(6.))
                .px(p.px(6.))
                .items_center()
                .gap(p.px(6.))
                .radius(p.px(4.))
                .border(1.0, p.border)
                .fill(p.inset)
                .child(
                    icon(&crate::assets::SEARCH, p.px(11.))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                )
                .child(
                    widgets::compact_input(&app.sidebar.filter, "Filter connections", p)
                        .on_edit(|app: &mut CellarApp| &mut app.sidebar.filter)
                        .build(k)
                        .key("sidebar-filter")
                        .grow(1.0),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(widgets::divider(p))
        .child(
            row()
                .h(p.px(28.))
                .px(p.px(10.))
                .items_center()
                .gap(p.px(6.))
                .hover_fill(p.menu_hover)
                .on_press(|app: &mut CellarApp| {
                    app.open_settings(
                        cellar_app_core::domain::settings_search::SettingsCategory::Appearance,
                    );
                })
                .child(icon(&SETTINGS, p.px(12.)).color(p.fg_muted).a11y_hidden())
                .child(text("Settings").font(k.ty.small).color(p.fg_secondary)),
        )
}

fn connection_row(
    app: &CellarApp,
    config: &cellar_core::driver::ConnectionConfig,
    p: &CellarPalette,
) -> El {
    let k = &app.theme.kit;
    let id = config.id.clone();
    let expanded = app.model.connection_expanded(&id);
    let state = app.model.connection_state(&id).clone();
    let production = config.env_tag == Some(cellar_core::driver::EnvTag::Prod);
    let state_color = match state {
        cellar_app_core::model::ConnectionState::Disconnected => p.fg_disabled,
        cellar_app_core::model::ConnectionState::Connecting
        | cellar_app_core::model::ConnectionState::Disconnecting => p.warn,
        cellar_app_core::model::ConnectionState::Connected => p.insert,
        cellar_app_core::model::ConnectionState::Error(_) => p.prod,
    };
    let name = config.name.clone();
    let row_key = format!("connection-{id}");

    col()
        .w_full()
        .child(
            row()
                .key(row_key)
                .w_full()
                .h(p.px(24.))
                .px(p.px(6.))
                .items_center()
                .gap(p.px(4.))
                .cursor(rune::Cursor::Pointer)
                .hover_fill(p.menu_hover)
                .on_press(move |app: &mut CellarApp| {
                    app.model.select_connection(&id);
                    if app.model.toggle_connection_expanded(&id) {
                        app.spawn_connect(id.clone());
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
                .child(text(name).font(k.ty.small).color(p.fg).grow(1.0))
                .children(production.then(|| widgets::prod_badge(p)))
                .child(
                    el().size(p.px(6.), p.px(6.))
                        .radius(p.px(3.))
                        .fill(state_color)
                        .label("connection state"),
                ),
        )
        .children(expanded.then(|| schema_tree(app, config, p)))
}

fn schema_tree(
    app: &CellarApp,
    config: &cellar_core::driver::ConnectionConfig,
    p: &CellarPalette,
) -> El {
    let k = &app.theme.kit;
    let mut tree = col().w_full().pl(p.px(14.)).pb(p.px(4.));
    let databases = app.model.databases(&config.id);
    if databases.is_empty() {
        let message = match app.model.connection_state(&config.id) {
            cellar_app_core::model::ConnectionState::Connecting => "Connecting…",
            cellar_app_core::model::ConnectionState::Connected => "No schemas",
            _ => "Connect to browse",
        };
        return tree.child(
            text(message)
                .font(TextStyle::new(p.px(11.), 400.))
                .color(p.fg_muted)
                .py(p.px(2.)),
        );
    }
    for database in databases {
        tree = tree.child(
            text(database.name.clone())
                .font(TextStyle::new(p.px(11.5), 500.))
                .color(p.fg_secondary)
                .py(p.px(2.)),
        );
        for schema in &database.schemas {
            let connection_id = config.id.clone();
            let database_name = database.name.clone();
            let schema_name = schema.name.clone();
            let node = cellar_app_core::model::SchemaNode::Schema {
                connection_id: connection_id.clone(),
                database: database_name.clone(),
                schema: schema_name.clone(),
            };
            let expanded = app.model.node_expanded(&node);
            let table_count = schema.tables.len();
            tree = tree.child(
                row()
                    .key(format!(
                        "schema-{connection_id}-{database_name}-{schema_name}"
                    ))
                    .h(p.px(22.))
                    .px(p.px(4.))
                    .items_center()
                    .gap(p.px(4.))
                    .radius(p.px(3.))
                    .hover_fill(p.menu_hover)
                    .on_press({
                        let node = node.clone();
                        move |app: &mut CellarApp| app.model.toggle_node(node.clone())
                    })
                    .child(
                        icon(
                            if expanded {
                                &CHEVRON_DOWN
                            } else {
                                &CHEVRON_RIGHT
                            },
                            p.px(9.),
                        )
                        .color(p.fg_muted)
                        .a11y_hidden(),
                    )
                    .child(
                        text(schema_name.clone())
                            .font(k.ty.small)
                            .color(p.fg_secondary),
                    )
                    .child(
                        text(format!("({table_count})"))
                            .font(TextStyle::new(p.px(10.), 400.))
                            .color(p.fg_muted),
                    ),
            );
            if expanded {
                for table in &schema.tables {
                    let target = cellar_app_core::model::TableTarget {
                        connection_id: connection_id.clone(),
                        database: database_name.clone(),
                        schema: schema_name.clone(),
                        table: table.name.clone(),
                    };
                    let label = table.name.clone();
                    tree = tree.child(
                        row()
                            .key(format!(
                                "table-{connection_id}-{database_name}-{schema_name}-{}",
                                table.name
                            ))
                            .h(p.px(21.))
                            .pl(p.px(14.))
                            .pr(p.px(4.))
                            .items_center()
                            .gap(p.px(4.))
                            .radius(p.px(3.))
                            .hover_fill(p.menu_hover)
                            .on_press(move |app: &mut CellarApp| {
                                let (id, ready) =
                                    app.model.open_table_with_lookup(target.clone(), None);
                                if ready {
                                    app.spawn_table_page(id);
                                }
                            })
                            .child(
                                icon(&crate::assets::TABLE, p.px(10.))
                                    .color(p.fg_muted)
                                    .a11y_hidden(),
                            )
                            .child(text(label).font(k.ty.small).color(p.fg_tertiary)),
                    );
                }
            }
        }
    }
    tree
}

fn status_bar(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let (label, color) = match app.model.active_connection() {
        Some(config) => match app.model.connection_state(&config.id) {
            cellar_app_core::model::ConnectionState::Connected => {
                (format!("Connected · {}", config.name), p.insert)
            }
            cellar_app_core::model::ConnectionState::Connecting => {
                (format!("Connecting · {}", config.name), p.warn)
            }
            cellar_app_core::model::ConnectionState::Disconnecting => {
                (format!("Disconnecting · {}", config.name), p.warn)
            }
            cellar_app_core::model::ConnectionState::Error(error) => {
                (format!("Connection error: {error}"), p.prod)
            }
            cellar_app_core::model::ConnectionState::Disconnected => {
                (format!("Disconnected · {}", config.name), p.fg_disabled)
            }
        },
        None => ("Disconnected".into(), p.fg_disabled),
    };
    let metrics = app
        .active_tab_id()
        .map(|id| {
            match app
                .model
                .tabs()
                .iter()
                .find(|tab| tab.id == id)
                .map(|tab| &tab.kind)
            {
                Some(cellar_app_core::model::TabKind::Query {
                    state:
                        cellar_app_core::model::QueryState::Complete {
                            rows_received,
                            duration_ms,
                        },
                    ..
                }) => format!("{rows_received} rows · {duration_ms} ms"),
                Some(cellar_app_core::model::TabKind::Query {
                    state: cellar_app_core::model::QueryState::Running { rows_received },
                    ..
                }) => format!("{rows_received} rows · running"),
                Some(cellar_app_core::model::TabKind::Table { page, .. }) => {
                    format!("{} rows", page.rows)
                }
                _ => "— rows · — ms".into(),
            }
        })
        .unwrap_or_else(|| "— rows · — ms".into());

    row()
        .key("status-bar")
        .w_full()
        .h(STATUS_BAR_HEIGHT)
        .items_center()
        .justify_between()
        .px(p.px(10.))
        .fill(p.panel)
        .child(
            row()
                .items_center()
                .gap(p.px(6.))
                .child(el().size(p.px(6.), p.px(6.)).radius(p.px(3.)).fill(color))
                .child(
                    text(label)
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_tertiary),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(p.px(12.))
                .child(text(metrics).font(k.ty.mono).color(p.fg_muted))
                .child(text("UTF-8 · LF").font(k.ty.mono).color(p.fg_tertiary))
                .child(
                    text(format!("{} tabs", app.model.tabs().len()))
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                ),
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
