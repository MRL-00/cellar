//! Shell commands shared by the sidebar, the schema tree, the tabs, and the
//! status bar. Every one mutates [`CellarApp`] and starts any async work through
//! the runtime bridge, so a menu pick and a click cannot drift.

use cellar_app_core::domain::schema_visibility::{self, SchemaVisibilityPrefs};
use cellar_app_core::domain::sidebar_drag::{DraggedSidebarItem, SidebarDropTarget};
use cellar_app_core::domain::sidebar_layout::SidebarItem;
use cellar_app_core::model::{ErDiagramTarget, QueryTarget, TableTarget};
use cellar_core::driver::ConnectionConfig;
use cellar_core::schema::Schema;

use crate::state::CellarApp;
use crate::state::modals;
use crate::state::workspace_ui::{QueryEditorState, tab_key};

/// Open a query editor on `target`, optionally prefilled with `sql`.
pub fn open_query(app: &mut CellarApp, target: QueryTarget, sql: impl Into<String>) {
    let id = app.model.new_query(target);
    let mut editor = QueryEditorState::new(sql);
    editor.wrap = app.preferences.editor.soft_wrap;
    editor.line_numbers = app.preferences.editor.line_numbers;
    app.query_editors.insert(tab_key(id), editor);
}

/// The query target a connection's database list prefers.
pub fn query_target(app: &CellarApp, config: &ConnectionConfig) -> QueryTarget {
    QueryTarget {
        connection_id: config.id.clone(),
        database: cellar_app_core::domain::query_editor_helpers::preferred_database(
            app.model.databases(&config.id),
            &config.database,
        ),
    }
}

/// The `SELECT *` scaffold a table's context menu offers.
pub fn select_sql(app: &CellarApp, target: &TableTarget) -> String {
    let dialect = app
        .connection(&target.connection_id)
        .map(|config| super::status_bar::dialect_for(config.engine))
        .unwrap_or(cellar_sql::Dialect::Postgres);
    format!(
        "SELECT *\nFROM {}\nLIMIT 100;",
        dialect.quote_qualified(&target.schema, &target.table)
    )
}

/// Open a table and load its first page.
pub fn open_table(app: &mut CellarApp, target: TableTarget) {
    let (id, ready) = app.model.open_table_with_lookup(target, None);
    if ready {
        app.spawn_table_page(id);
    }
}

/// Open the ER diagram for a database, optionally one schema.
pub fn open_er_diagram(
    app: &mut CellarApp,
    connection_id: &str,
    database: &str,
    schema: Option<String>,
) {
    let target = ErDiagramTarget {
        connection_id: connection_id.to_owned(),
        database: database.to_owned(),
        schemas: schema.map(|schema| vec![schema]),
    };
    let (id, _) = app.model.open_er_diagram(target);
    app.spawn_er_diagram(id);
}

/// Open the schema-compare dialog, prefilled with a live side when possible.
pub fn open_schema_compare(app: &mut CellarApp, connection_id: &str, database: &str) {
    let mut dialog = modals::SchemaCompareDialogState::new();
    dialog.source = modals::CompareSourceDraft {
        connection_id: Some(connection_id.to_owned()),
        database: database.to_owned(),
        ..modals::CompareSourceDraft::live()
    };
    app.modals.schema_compare = Some(dialog);
    app.modals.menus.dismiss();
}

/// Open the schema-visibility dialog for one database.
pub fn open_schema_visibility(app: &mut CellarApp, connection_id: &str, database: &str) {
    let prefs = visibility_prefs(app, connection_id, database);
    app.modals.schema_visibility = Some(modals::SchemaVisibilityDialogState::new(
        connection_id,
        database,
        prefs.hidden,
        prefs.show_hidden,
    ));
    app.modals.menus.dismiss();
}

/// The visibility preferences recorded for one connection/database pair.
pub fn visibility_prefs(
    app: &CellarApp,
    connection_id: &str,
    database: &str,
) -> SchemaVisibilityPrefs {
    app.schema_visibility
        .get(&schema_visibility::schema_visibility_key(
            connection_id,
            database,
        ))
        .cloned()
        .unwrap_or_default()
}

/// Hide or show one schema in the sidebar.
pub fn set_schema_hidden(
    app: &mut CellarApp,
    connection_id: &str,
    database: &str,
    schema: &str,
    hidden: bool,
) {
    let key = schema_visibility::schema_visibility_key(connection_id, database);
    let prefs = app.schema_visibility.entry(key).or_default();
    schema_visibility::set_schema_hidden(prefs, schema, hidden);
    app.modals.menus.dismiss();
}

/// Show or hide schemas that hold no tables or views.
pub fn set_empty_schemas_visible(
    app: &mut CellarApp,
    connection_id: &str,
    database: &str,
    visible: bool,
) {
    let key = schema_visibility::schema_visibility_key(connection_id, database);
    let prefs = app.schema_visibility.entry(key).or_default();
    prefs.show_hidden = visible;
    app.modals.menus.dismiss();
}

/// The schemas the sidebar lists for one database.
pub fn visible_schemas<'a>(
    app: &'a CellarApp,
    connection_id: &str,
    database: &'a cellar_core::schema::Database,
) -> Vec<&'a Schema> {
    let prefs = visibility_prefs(app, connection_id, &database.name);
    schema_visibility::visible_schemas(&database.schemas, &prefs)
}

/// Find every catalog definition that references a table.
pub fn find_usages(app: &mut CellarApp, connection_id: &str, target: &TableTarget) {
    use crate::runtime_bridge::AppEvent;
    use crate::state::workspace_ui::FindUsagesState;

    app.bottom.history_generation = app.bottom.history_generation.wrapping_add(1);
    let generation = app.bottom.history_generation;
    app.bottom.find_usages = Some(FindUsagesState {
        object_name: target.table.clone(),
        column_name: None,
        loading: true,
        ..FindUsagesState::default()
    });
    app.panels.bottom_panel_open = true;
    app.bottom_panel_tab = crate::state::BottomPanelTabChoice::Notices;
    let registry = std::sync::Arc::clone(&app.registry);
    let bridge = app.bridge();
    let connection_id = connection_id.to_owned();
    let database = target.database.clone();
    let schema = target.schema.clone();
    let object = target.table.clone();
    app.runtime.spawn(async move {
        let result = registry
            .find_usages(&connection_id, Some(database), schema, object, None, false)
            .await
            .map_err(|error| error.to_string());
        bridge.send(AppEvent::FindUsagesFinished { generation, result });
    });
}

/// Ask before deleting a saved connection.
pub fn confirm_delete(app: &mut CellarApp, config: &ConnectionConfig) {
    app.modals.confirm = Some(
        modals::ConfirmDialogState::new(
            format!("Remove {}", config.name),
            "The saved connection is removed from this Mac and its stored credentials are deleted. Databases and their data are untouched.",
            "Remove",
            modals::ConfirmAction::RemoveConnection(config.id.clone()),
        )
        .danger(true),
    );
    app.modals.menus.dismiss();
}

/// Duplicate a connection's metadata under a new name and id.
pub fn duplicate_connection(app: &mut CellarApp, config: &ConnectionConfig) {
    let mut copy = config.clone();
    copy.id = uuid::Uuid::new_v4().to_string();
    copy.name = format!("{} copy", config.name);
    let name = copy.name.clone();
    app.spawn_save_connection(
        copy,
        cellar_core::driver::ConnectionSecrets::default(),
        false,
    );
    app.bottom.push_message(format!(
        "Duplicated {name}; set its password before connecting"
    ));
    app.modals.menus.dismiss();
}

// ---------------------------------------------------------------------------------------------
// Sidebar folders
// ---------------------------------------------------------------------------------------------

/// Move a connection into a folder (`Some`) or back to the root (`None`).
pub fn move_connection(app: &mut CellarApp, connection_id: &str, folder_id: Option<&str>) {
    let drag = DraggedSidebarItem {
        kind: cellar_app_core::domain::sidebar_drag::SidebarDragKind::Connection,
        id: connection_id.to_owned(),
        label: String::new(),
    };
    match folder_id {
        Some(folder) => {
            let index = app
                .sidebar_layout
                .items
                .iter()
                .find(|item| matches!(item, SidebarItem::Folder { id, .. } if id == folder))
                .and_then(|item| match item {
                    SidebarItem::Folder { children, .. } => Some(children.len()),
                    _ => None,
                })
                .unwrap_or(0);
            drop_sidebar_item(
                app,
                &drag,
                SidebarDropTarget::Folder(folder.to_owned(), index),
            );
        }
        None => {
            let index = app.sidebar_layout.items.len();
            drop_sidebar_item(app, &drag, SidebarDropTarget::Root(index));
        }
    }
    app.modals.menus.dismiss();
}

fn drop_sidebar_item(
    app: &mut CellarApp,
    drag: &DraggedSidebarItem,
    target: SidebarDropTarget,
) -> bool {
    cellar_app_core::domain::sidebar_drag::apply_sidebar_drop(
        &mut app.sidebar_layout.items,
        drag,
        target,
    )
}

/// Apply a drag-and-drop result from the rendered rows.
pub fn apply_sidebar_drop(
    app: &mut CellarApp,
    drag: &DraggedSidebarItem,
    target: SidebarDropTarget,
) -> bool {
    let changed = drop_sidebar_item(app, drag, target);
    if changed {
        app.modals.menus.dismiss();
    }
    changed
}

/// Create a folder (optionally moving one connection into it) and start its
/// inline rename.
pub fn new_folder(app: &mut CellarApp, connection_id: Option<String>) {
    let id = format!("folder-{}", uuid::Uuid::new_v4());
    if let Some(connection_id) = connection_id.as_deref() {
        remove_connection(app, connection_id);
    }
    app.sidebar_layout.items.push(SidebarItem::Folder {
        id: id.clone(),
        name: "New folder".into(),
        collapsed: false,
        children: connection_id.into_iter().collect(),
        color: None,
    });
    app.sidebar.folder_rename = Some(rune::TextEdit::new("New folder"));
    app.sidebar.folder_rename_id = Some(id);
    app.modals.menus.dismiss();
}

fn remove_connection(app: &mut CellarApp, connection_id: &str) {
    app.sidebar_layout
        .items
        .retain(|item| !matches!(item, SidebarItem::Connection { id } if id == connection_id));
    for item in &mut app.sidebar_layout.items {
        if let SidebarItem::Folder { children, .. } = item {
            children.retain(|id| id != connection_id);
        }
    }
}

/// Start renaming a folder in place.
pub fn begin_folder_rename(app: &mut CellarApp, folder_id: &str) {
    let name = app
        .sidebar_layout
        .items
        .iter()
        .find_map(|item| match item {
            SidebarItem::Folder { id, name, .. } if id == folder_id => Some(name.clone()),
            _ => None,
        })
        .unwrap_or_default();
    app.sidebar.folder_rename = Some(rune::TextEdit::new(name));
    app.sidebar.folder_rename_id = Some(folder_id.to_owned());
    app.modals.menus.dismiss();
}

/// Write the inline rename draft back into the folder.
pub fn commit_folder_rename(app: &mut CellarApp) {
    let Some(edit) = app.sidebar.folder_rename.take() else {
        return;
    };
    let Some(id) = app.sidebar.folder_rename_id.take() else {
        return;
    };
    let name = edit.text.trim().to_owned();
    if let Some(SidebarItem::Folder { name: current, .. }) =
        app.sidebar_layout.items.iter_mut().find(
            |item| matches!(item, SidebarItem::Folder { id: candidate, .. } if candidate == &id),
        )
    {
        *current = if name.is_empty() {
            "Untitled folder".into()
        } else {
            name
        };
    }
}

/// Abandon the inline rename draft.
pub fn cancel_folder_rename(app: &mut CellarApp) {
    app.sidebar.folder_rename = None;
    app.sidebar.folder_rename_id = None;
}

/// Set (or clear) a folder's accent colour.
pub fn set_folder_color(app: &mut CellarApp, folder_id: &str, color: Option<String>) {
    if let Some(SidebarItem::Folder { color: current, .. }) = app
        .sidebar_layout
        .items
        .iter_mut()
        .find(|item| matches!(item, SidebarItem::Folder { id, .. } if id == folder_id))
    {
        *current = color;
    }
    app.modals.menus.dismiss();
}

/// Toggle a folder's collapsed state.
pub fn toggle_folder(app: &mut CellarApp, folder_id: &str) {
    if let Some(SidebarItem::Folder { collapsed, .. }) = app
        .sidebar_layout
        .items
        .iter_mut()
        .find(|item| matches!(item, SidebarItem::Folder { id, .. } if id == folder_id))
    {
        *collapsed = !*collapsed;
    }
}

/// Remove a folder, keeping its connections at the root.
pub fn remove_folder(app: &mut CellarApp, folder_id: &str) {
    let Some(index) = app
        .sidebar_layout
        .items
        .iter()
        .position(|item| matches!(item, SidebarItem::Folder { id, .. } if id == folder_id))
    else {
        return;
    };
    let SidebarItem::Folder { children, .. } = app.sidebar_layout.items.remove(index) else {
        return;
    };
    app.sidebar_layout.items.splice(
        index..index,
        children
            .into_iter()
            .map(|id| SidebarItem::Connection { id }),
    );
    app.modals.menus.dismiss();
}

/// Every folder id and name, in display order.
pub fn folders(app: &CellarApp) -> Vec<(String, String)> {
    app.sidebar_layout
        .items
        .iter()
        .filter_map(|item| match item {
            SidebarItem::Folder { id, name, .. } => Some((id.clone(), name.clone())),
            _ => None,
        })
        .collect()
}

/// The folder a connection currently sits in, if any.
pub fn current_folder(app: &CellarApp, connection_id: &str) -> Option<String> {
    app.sidebar_layout.items.iter().find_map(|item| match item {
        SidebarItem::Folder { id, children, .. } if children.iter().any(|c| c == connection_id) => {
            Some(id.clone())
        }
        _ => None,
    })
}
