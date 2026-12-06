//! The shell's context menus: connections, folders, the sidebar's `...` menu,
//! schema nodes, and tables. Each is a `rune_kit::Menu` in the window layer.

use cellar_app_core::domain::schema_visibility;
use cellar_app_core::model::{ConnectionState, QueryTarget, SchemaNode, TableTarget};
use rune::El;
use rune_kit::{Menu, MenuItem};

use crate::assets::{
    COPY, DATABASE, DIAGRAM, DIFF, EDIT, EYE, EYE_OFF, FILE_TEXT, FOLDER, FOLDER_OPEN, FOLDER_PLUS,
    HISTORY, PLUS, POWER, REFRESH, SCHEMA, SEARCH, SETTINGS, TABLE, TERMINAL, TRASH,
};
use crate::state::CellarApp;

use super::{commands, menus};

/// Which schema node a context menu was opened on.
fn schema_node(menu: &crate::state::modals::SchemaMenuState) -> Option<SchemaNode> {
    match &menu.schema {
        Some(schema) => Some(SchemaNode::Schema {
            connection_id: menu.connection_id.clone(),
            database: menu.database.clone(),
            schema: schema.clone(),
        }),
        None => Some(SchemaNode::Database {
            connection_id: menu.connection_id.clone(),
            database: menu.database.clone(),
        }),
    }
}

/// The connection context menu.
pub fn connection(app: &CellarApp, layer: &mut Vec<El>) {
    let Some(menu) = app.modals.menus.connection.as_ref() else {
        return;
    };
    let Some(config) = app
        .model
        .connections()
        .iter()
        .find(|config| config.id == menu.connection_id)
        .cloned()
    else {
        return;
    };
    let state = app.model.connection_state(&config.id).clone();
    let connected = matches!(state, ConnectionState::Connected);
    let busy = matches!(
        state,
        ConnectionState::Connecting | ConnectionState::Disconnecting
    );
    let retry = matches!(
        state,
        ConnectionState::Connected | ConnectionState::Error(_)
    );
    let id = config.id.clone();
    let target = commands::query_target(app, &config);
    let current_folder = commands::current_folder(app, &id);

    let mut builder = Menu::new("connection-context")
        .label("Connection actions")
        .open(true)
        .at(menu.x, menu.y)
        .on_close(|app: &mut CellarApp| app.modals.menus.connection = None);

    builder = builder.item(menus::item("New SQL query", &TERMINAL).on_select_tx({
        let target = target.clone();
        move |app: &mut CellarApp, _tx| {
            app.modals.menus.connection = None;
            commands::open_query(app, target.clone(), "");
        }
    }));
    if retry {
        builder = builder.item(
            menus::item(
                if matches!(state, ConnectionState::Error(_)) {
                    "Retry connection"
                } else {
                    "Reconnect"
                },
                &REFRESH,
            )
            .on_select_tx({
                let id = id.clone();
                move |app: &mut CellarApp, _tx| {
                    app.modals.menus.connection = None;
                    app.spawn_reconnect(id.clone());
                }
            }),
        );
    }
    let toggle_label = if busy {
        "Connecting…"
    } else if connected {
        "Disconnect"
    } else {
        "Connect"
    };
    builder = builder.item(if busy {
        menus::item(toggle_label, &POWER)
    } else {
        menus::item(toggle_label, &POWER).on_select_tx({
            let id = id.clone();
            move |app: &mut CellarApp, _tx| {
                app.modals.menus.connection = None;
                if connected {
                    app.spawn_disconnect(id.clone());
                } else {
                    app.model.select_connection(&id);
                    app.spawn_connect(id.clone());
                }
            }
        })
    });
    builder = builder
        .item(menus::item("Refresh schema", &HISTORY).on_select_tx({
            let id = id.clone();
            move |app: &mut CellarApp, _tx| {
                app.modals.menus.connection = None;
                app.spawn_refresh_connection(id.clone());
            }
        }))
        .separator()
        .item(menus::item("ER diagram", &DIAGRAM).on_select_tx({
            let target = target.clone();
            move |app: &mut CellarApp, _tx| {
                app.modals.menus.connection = None;
                commands::open_er_diagram(app, &target.connection_id, &target.database, None);
            }
        }))
        .item(menus::item("Schema compare…", &DIFF).on_select_tx({
            let target = target.clone();
            move |app: &mut CellarApp, _tx| {
                commands::open_schema_compare(app, &target.connection_id, &target.database);
            }
        }))
        .item(menus::item("Visible schemas…", &EYE).on_select_tx({
            let target = target.clone();
            move |app: &mut CellarApp, _tx| {
                commands::open_schema_visibility(app, &target.connection_id, &target.database);
            }
        }))
        .separator()
        .item(menus::item("Edit…", &EDIT).on_select_tx({
            let id = id.clone();
            move |app: &mut CellarApp, _tx| {
                app.modals.menus.connection = None;
                app.edit_connection(&id);
            }
        }))
        .item(menus::item("Duplicate", &COPY).on_select_tx({
            let config = config.clone();
            move |app: &mut CellarApp, _tx| commands::duplicate_connection(app, &config)
        }));

    let folders = commands::folders(app);
    let others: Vec<(String, String)> = folders
        .into_iter()
        .filter(|(folder, _)| Some(folder) != current_folder.as_ref())
        .collect();
    for (folder_id, name) in others {
        builder = builder.item(
            menus::item(format!("Move to “{name}”"), &FOLDER).on_select_tx({
                let id = id.clone();
                move |app: &mut CellarApp, _tx| {
                    commands::move_connection(app, &id, Some(&folder_id));
                }
            }),
        );
    }
    builder = builder.item(
        menus::item("Move to new folder", &FOLDER_PLUS).on_select_tx({
            let id = id.clone();
            move |app: &mut CellarApp, _tx| commands::new_folder(app, Some(id.clone()))
        }),
    );
    if current_folder.is_some() {
        builder = builder.item(
            menus::item("Remove from folder", &FOLDER_OPEN).on_select_tx({
                let id = id.clone();
                move |app: &mut CellarApp, _tx| commands::move_connection(app, &id, None)
            }),
        );
    }
    builder = builder.separator().item(
        menus::item("Remove connection", &TRASH)
            .danger(true)
            .on_select_tx({
                let config = config.clone();
                move |app: &mut CellarApp, _tx| commands::confirm_delete(app, &config)
            }),
    );
    menus::push_layer(builder, &app.theme.kit, layer);
}

/// The sidebar header's `...` menu.
pub fn sidebar_actions(app: &CellarApp, layer: &mut Vec<El>) {
    let Some(menu) = app.modals.menus.sidebar_actions.as_ref() else {
        return;
    };
    let connected: Vec<String> = app
        .model
        .connections()
        .iter()
        .filter(|config| {
            matches!(
                app.model.connection_state(&config.id),
                ConnectionState::Connected
            )
        })
        .map(|config| config.id.clone())
        .collect();
    let mut builder = Menu::new("sidebar-actions")
        .label("Sidebar actions")
        .open(true)
        .at(menu.x, menu.y)
        .on_close(|app: &mut CellarApp| app.modals.menus.sidebar_actions = None);
    builder = builder
        .item(
            menus::item("New connection", &PLUS).on_select_tx(|app: &mut CellarApp, _tx| {
                app.modals.menus.sidebar_actions = None;
                app.open_connection_editor(None);
            }),
        )
        .item(
            menus::item("New folder", &FOLDER_PLUS).on_select_tx(|app: &mut CellarApp, _tx| {
                commands::new_folder(app, None);
            }),
        )
        .separator()
        .item(menus::item("Import connections…", &DATABASE).on_select_tx(
            |app: &mut CellarApp, _tx| {
                app.modals.menus.sidebar_actions = None;
                app.modals.connection_import = Some(crate::state::modals::ConnectionImportState {
                    source: crate::state::modals::ImportSource::DataGrip,
                    candidates: Vec::new(),
                    skipped: Vec::new(),
                    message: None,
                    importing: false,
                });
            },
        ))
        .item(
            menus::item("Visible schemas…", &EYE).on_select_tx(|app: &mut CellarApp, _tx| {
                let Some(config) = app.model.active_connection().cloned() else {
                    app.bottom.push_message("Add a connection first");
                    return;
                };
                let database = commands::query_target(app, &config).database;
                commands::open_schema_visibility(app, &config.id, &database);
            }),
        )
        .item(menus::item("Refresh schemas", &HISTORY).on_select_tx({
            let connected = connected.clone();
            move |app: &mut CellarApp, _tx| {
                app.modals.menus.sidebar_actions = None;
                for id in &connected {
                    app.spawn_refresh_connection(id.clone());
                }
            }
        }))
        .separator()
        .item(
            menus::item("Settings", &SETTINGS).on_select_tx(|app: &mut CellarApp, _tx| {
                app.modals.menus.sidebar_actions = None;
                app.open_settings(
                    cellar_app_core::domain::settings_search::SettingsCategory::Appearance,
                );
            }),
        );
    menus::push_layer(builder, &app.theme.kit, layer);
}

/// A folder's context menu: rename, colour, remove.
pub fn folder(app: &CellarApp, layer: &mut Vec<El>) {
    let Some(menu) = app.modals.menus.folder.as_ref() else {
        return;
    };
    let Some((name, color, has_children)) =
        app.sidebar_layout.items.iter().find_map(|item| match item {
            cellar_app_core::domain::sidebar_layout::SidebarItem::Folder {
                id,
                name,
                color,
                children,
                ..
            } if id == &menu.folder_id => Some((name.clone(), color.clone(), !children.is_empty())),
            _ => None,
        })
    else {
        return;
    };
    let id = menu.folder_id.clone();
    let mut builder = Menu::new("folder-context")
        .label(format!("Folder {name}"))
        .open(true)
        .at(menu.x, menu.y)
        .on_close(|app: &mut CellarApp| app.modals.menus.folder = None);
    builder = builder.item(menus::item("Rename folder", &EDIT).on_select_tx({
        let id = id.clone();
        move |app: &mut CellarApp, _tx| commands::begin_folder_rename(app, &id)
    }));
    builder = builder.group_label("Colour");
    for (hex, label) in cellar_app_core::theme_tokens::CONNECTION_SWATCHES {
        builder = builder.item(
            MenuItem::new(label)
                .lead(swatch(hex))
                .checked(color.as_deref() == Some(hex))
                .on_select_tx({
                    let id = id.clone();
                    move |app: &mut CellarApp, _tx| {
                        commands::set_folder_color(app, &id, Some(hex.to_owned()));
                    }
                }),
        );
    }
    builder = builder.item(
        MenuItem::new("Clear colour")
            .icon(&EYE_OFF)
            .checked(color.is_none())
            .on_select_tx({
                let id = id.clone();
                move |app: &mut CellarApp, _tx| commands::set_folder_color(app, &id, None)
            }),
    );
    builder = builder.separator().item(
        menus::item(
            if has_children {
                "Remove folder (keep connections)"
            } else {
                "Remove folder"
            },
            &TRASH,
        )
        .danger(true)
        .on_select_tx({
            let id = id.clone();
            move |app: &mut CellarApp, _tx| commands::remove_folder(app, &id)
        }),
    );
    menus::push_layer(builder, &app.theme.kit, layer);
}

fn swatch(hex: &str) -> El {
    rune::el()
        .size(10.0, 10.0)
        .radius(5.0)
        .fill(rune::color::hex(hex).unwrap_or(rune::Color::TRANSPARENT))
}

/// A database or schema node's context menu.
pub fn schema(app: &CellarApp, layer: &mut Vec<El>) {
    let Some(menu) = app.modals.menus.schema.as_ref() else {
        return;
    };
    let Some(node) = schema_node(menu) else {
        return;
    };
    let connection_id = menu.connection_id.clone();
    let database = menu.database.clone();
    let schema_name = menu.schema.clone();
    let prefs = commands::visibility_prefs(app, &connection_id, &database);
    let auto_empty = app
        .model
        .databases(&connection_id)
        .iter()
        .find(|candidate| candidate.name == database)
        .is_some_and(|candidate| schema_visibility::auto_hide_empty(&candidate.schemas, &prefs));
    let show_empty = prefs.show_hidden;
    let schema_hidden = schema_name
        .as_ref()
        .is_some_and(|schema| prefs.hidden.contains(schema));
    let target = QueryTarget {
        connection_id: connection_id.clone(),
        database: database.clone(),
    };
    let mut builder = Menu::new("schema-context")
        .label("Schema actions")
        .open(true)
        .at(menu.x, menu.y)
        .on_close(|app: &mut CellarApp| app.modals.menus.schema = None);

    builder = builder.item(menus::item("New SQL query", &TERMINAL).on_select_tx({
        let target = target.clone();
        move |app: &mut CellarApp, _tx| {
            app.modals.menus.schema = None;
            commands::open_query(app, target.clone(), "");
        }
    }));

    match (&schema_name, node) {
        (None, node) => {
            builder = builder
                .item(menus::item("Open ER diagram", &DIAGRAM).on_select_tx({
                    let connection_id = connection_id.clone();
                    let database = database.clone();
                    move |app: &mut CellarApp, _tx| {
                        app.modals.menus.schema = None;
                        commands::open_er_diagram(app, &connection_id, &database, None);
                    }
                }))
                .item(menus::item("Refresh schemas", &HISTORY).on_select_tx({
                    let connection_id = connection_id.clone();
                    move |app: &mut CellarApp, _tx| {
                        app.modals.menus.schema = None;
                        app.spawn_refresh_connection(connection_id.clone());
                    }
                }))
                .item(menus::item("Compare schema…", &DIFF).on_select_tx({
                    let connection_id = connection_id.clone();
                    let database = database.clone();
                    move |app: &mut CellarApp, _tx| {
                        commands::open_schema_compare(app, &connection_id, &database);
                    }
                }))
                .item(menus::item("Choose visible schemas…", &EYE).on_select_tx({
                    let connection_id = connection_id.clone();
                    let database = database.clone();
                    move |app: &mut CellarApp, _tx| {
                        commands::open_schema_visibility(app, &connection_id, &database);
                    }
                }));
            if auto_empty || show_empty {
                builder = builder.item(
                    menus::item(
                        if show_empty {
                            "Hide empty schemas"
                        } else {
                            "Show empty schemas"
                        },
                        if show_empty { &EYE_OFF } else { &EYE },
                    )
                    .on_select_tx({
                        let connection_id = connection_id.clone();
                        let database = database.clone();
                        move |app: &mut CellarApp, _tx| {
                            commands::set_empty_schemas_visible(
                                app,
                                &connection_id,
                                &database,
                                !show_empty,
                            );
                        }
                    }),
                );
            }
            builder = builder.item(menus::item("Copy name", &COPY).on_select_tx({
                let database = database.clone();
                move |app: &mut CellarApp, tx: &mut rune::Tx| {
                    tx.copy(database.clone());
                    app.modals.menus.schema = None;
                }
            }));
            builder = builder.item(menus::item("Expand / collapse", &SCHEMA).on_select_tx(
                move |app: &mut CellarApp, _tx| {
                    app.model.toggle_node(node.clone());
                    app.modals.menus.schema = None;
                },
            ));
        }
        (Some(schema), node) => {
            let qualified = super::status_bar::dialect_for(
                app.connection(&connection_id)
                    .map(|config| config.engine)
                    .unwrap_or(cellar_core::driver::Engine::Postgres),
            )
            .quote_qualified(&database, schema);
            builder = builder
                .item(menus::item("Compare schema…", &DIFF).on_select_tx({
                    let connection_id = connection_id.clone();
                    let database = database.clone();
                    move |app: &mut CellarApp, _tx| {
                        commands::open_schema_compare(app, &connection_id, &database);
                    }
                }))
                .item(menus::item("Open ER diagram", &DIAGRAM).on_select_tx({
                    let connection_id = connection_id.clone();
                    let database = database.clone();
                    let schema = schema.clone();
                    move |app: &mut CellarApp, _tx| {
                        app.modals.menus.schema = None;
                        commands::open_er_diagram(
                            app,
                            &connection_id,
                            &database,
                            Some(schema.clone()),
                        );
                    }
                }))
                .item(
                    menus::item(
                        if schema_hidden {
                            "Show in sidebar"
                        } else {
                            "Hide from sidebar"
                        },
                        if schema_hidden { &EYE } else { &EYE_OFF },
                    )
                    .on_select_tx({
                        let connection_id = connection_id.clone();
                        let database = database.clone();
                        let schema = schema.clone();
                        move |app: &mut CellarApp, _tx| {
                            commands::set_schema_hidden(
                                app,
                                &connection_id,
                                &database,
                                &schema,
                                !schema_hidden,
                            );
                        }
                    }),
                )
                .item(menus::item("Copy qualified name", &COPY).on_select_tx({
                    let qualified = qualified.clone();
                    move |app: &mut CellarApp, tx: &mut rune::Tx| {
                        tx.copy(qualified.clone());
                        app.modals.menus.schema = None;
                    }
                }))
                .item(menus::item("Copy name", &COPY).on_select_tx({
                    let schema = schema.clone();
                    move |app: &mut CellarApp, tx: &mut rune::Tx| {
                        tx.copy(schema.clone());
                        app.modals.menus.schema = None;
                    }
                }))
                .item(menus::item("Expand / collapse", &SCHEMA).on_select_tx(
                    move |app: &mut CellarApp, _tx| {
                        app.model.toggle_node(node.clone());
                        app.modals.menus.schema = None;
                    },
                ));
        }
    }
    menus::push_layer(builder, &app.theme.kit, layer);
}

/// A table or view row's context menu.
pub fn table(app: &CellarApp, layer: &mut Vec<El>) {
    let Some(menu) = app.modals.menus.table.as_ref() else {
        return;
    };
    let target: TableTarget = menu.target.clone();
    let sql = commands::select_sql(app, &target);
    let qualified = super::status_bar::dialect_for(
        app.connection(&target.connection_id)
            .map(|config| config.engine)
            .unwrap_or(cellar_core::driver::Engine::Postgres),
    )
    .quote_qualified(&target.schema, &target.table);
    let is_view = app
        .model
        .databases(&target.connection_id)
        .iter()
        .find(|database| database.name == target.database)
        .and_then(|database| {
            database
                .schemas
                .iter()
                .find(|schema| schema.name == target.schema)
        })
        .is_some_and(|schema| schema.views.iter().any(|view| view.name == target.table));
    let node = SchemaNode::relation(&target);
    let mut builder = Menu::new("table-context")
        .label("Table actions")
        .open(true)
        .at(menu.x, menu.y)
        .on_close(|app: &mut CellarApp| app.modals.menus.table = None);
    builder = builder
        .item(
            menus::item("Open", if is_view { &SCHEMA } else { &TABLE }).on_select_tx({
                let target = target.clone();
                move |app: &mut CellarApp, _tx| {
                    app.modals.menus.table = None;
                    commands::open_table(app, target.clone());
                }
            }),
        )
        .item(menus::item("Query SELECT *", &TERMINAL).on_select_tx({
            let target = target.clone();
            let sql = sql.clone();
            move |app: &mut CellarApp, _tx| {
                app.modals.menus.table = None;
                commands::open_query(
                    app,
                    QueryTarget {
                        connection_id: target.connection_id.clone(),
                        database: target.database.clone(),
                    },
                    sql.clone(),
                );
            }
        }))
        .item(menus::item("Find usages", &SEARCH).on_select_tx({
            let target = target.clone();
            move |app: &mut CellarApp, _tx| {
                app.modals.menus.table = None;
                commands::find_usages(app, &target.connection_id, &target);
            }
        }))
        .item(menus::item("Refresh schema", &REFRESH).on_select_tx({
            let connection_id = target.connection_id.clone();
            move |app: &mut CellarApp, _tx| {
                app.modals.menus.table = None;
                app.spawn_refresh_connection(connection_id.clone());
            }
        }))
        .item(menus::item("Copy qualified name", &COPY).on_select_tx({
            let qualified = qualified.clone();
            move |app: &mut CellarApp, tx: &mut rune::Tx| {
                tx.copy(qualified.clone());
                app.modals.menus.table = None;
            }
        }))
        .item(menus::item("Copy name", &COPY).on_select_tx({
            let name = target.table.clone();
            move |app: &mut CellarApp, tx: &mut rune::Tx| {
                tx.copy(name.clone());
                app.modals.menus.table = None;
            }
        }))
        .item(menus::item("View structure", &FILE_TEXT).on_select_tx(
            move |app: &mut CellarApp, _tx| {
                if !app.model.node_expanded(&node) {
                    app.model.toggle_node(node.clone());
                }
                app.modals.menus.table = None;
            },
        ));
    menus::push_layer(builder, &app.theme.kit, layer);
}

/// Every shell menu that is open, appended to `layer`.
pub fn render(app: &CellarApp, layer: &mut Vec<El>) {
    connection(app, layer);
    sidebar_actions(app, layer);
    folder(app, layer);
    schema(app, layer);
    table(app, layer);
}
