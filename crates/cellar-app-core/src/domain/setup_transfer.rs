//! Export and import of a `.cellar.setup` bundle: settings, connections, and
//! saved table layouts, with the review step's decisions applied to a plan.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use cellar_core::driver::ConnectionConfig;
use serde::{Deserialize, Serialize};

use crate::grid::layout::{GridLayout, PortableGridLayout};
use crate::preferences::Preferences;

/// Marker every setup file must carry.
pub const SETUP_FORMAT: &str = "cellar.setup";
/// Newest bundle schema this build can read.
pub const SETUP_VERSION: u8 = 1;
/// Import limit, so a mistaken large JSON file is rejected up front.
pub const MAX_SETUP_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupBundle {
    pub format: String,
    pub version: u8,
    pub exported_at: String,
    pub app: String,
    pub sections: SetupSections,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SetupSections {
    pub settings: Option<Preferences>,
    pub connections: Option<Vec<ConnectionConfig>>,
    pub table_layouts: Option<HashMap<String, PortableGridLayout>>,
}

impl SetupSections {
    /// Whether anything in the bundle can be imported.
    pub fn has_content(&self) -> bool {
        self.settings.is_some()
            || self
                .connections
                .as_ref()
                .is_some_and(|items| !items.is_empty())
            || self
                .table_layouts
                .as_ref()
                .is_some_and(|items| !items.is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SetupSection {
    Settings,
    Connections,
    TableLayouts,
}

/// The export dialog's current choices.
#[derive(Clone, Debug, Default)]
pub struct ExportSetup {
    pub selected: HashSet<SetupSection>,
    pub connection_ids: HashSet<String>,
}

/// What to do with one incoming connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportDecision {
    Skip,
    Add,
    Replace,
    Copy,
}

#[derive(Clone, Debug)]
pub struct ConnectionImportItem {
    pub incoming: ConnectionConfig,
    pub duplicate_id: Option<String>,
    pub duplicate_name: Option<String>,
    pub decision: ImportDecision,
}

#[derive(Clone, Debug)]
pub struct LayoutImportItem {
    pub key: String,
    pub layout: GridLayout,
    pub exists: bool,
    pub apply: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ImportPlan {
    pub connections: Vec<ConnectionImportItem>,
    pub layouts: Vec<LayoutImportItem>,
    pub settings: Option<(Preferences, bool)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportSummary {
    pub connections_added: usize,
    pub connections_replaced: usize,
    pub connections_skipped: usize,
    pub layouts_added: usize,
    pub layouts_replaced: usize,
    pub layouts_skipped: usize,
    pub settings_applied: bool,
}

impl ImportSummary {
    /// Counts the plan's decisions for the completion screen.
    pub fn from_plan(plan: &ImportPlan) -> Self {
        Self {
            connections_added: plan
                .connections
                .iter()
                .filter(|item| matches!(item.decision, ImportDecision::Add | ImportDecision::Copy))
                .count(),
            connections_replaced: plan
                .connections
                .iter()
                .filter(|item| item.decision == ImportDecision::Replace)
                .count(),
            connections_skipped: plan
                .connections
                .iter()
                .filter(|item| item.decision == ImportDecision::Skip)
                .count(),
            layouts_added: plan
                .layouts
                .iter()
                .filter(|item| item.apply && !item.exists)
                .count(),
            layouts_replaced: plan
                .layouts
                .iter()
                .filter(|item| item.apply && item.exists)
                .count(),
            layouts_skipped: plan.layouts.iter().filter(|item| !item.apply).count(),
            settings_applied: plan.settings.as_ref().is_some_and(|(_, apply)| *apply),
        }
    }
}

/// Builds the bundle for the export dialog's selection.
///
/// Layouts follow the connection filter when connections are exported, so a
/// partial export cannot leak layouts for connections the user left out.
pub fn setup_bundle(
    export: &ExportSetup,
    preferences: &Preferences,
    connections: &[ConnectionConfig],
    table_layouts: &HashMap<String, GridLayout>,
) -> SetupBundle {
    let selected = &export.selected;
    let connections = selected.contains(&SetupSection::Connections).then(|| {
        connections
            .iter()
            .filter(|connection| export.connection_ids.contains(&connection.id))
            .cloned()
            .collect()
    });
    let table_layouts = selected.contains(&SetupSection::TableLayouts).then(|| {
        table_layouts
            .iter()
            .filter(|(key, _)| {
                !selected.contains(&SetupSection::Connections)
                    || export
                        .connection_ids
                        .contains(key.split_once("::").map_or("", |(id, _)| id))
            })
            .map(|(key, layout)| (key.clone(), layout.portable()))
            .collect()
    });
    SetupBundle {
        format: SETUP_FORMAT.into(),
        version: SETUP_VERSION,
        exported_at: chrono::Utc::now().to_rfc3339(),
        app: env!("CARGO_PKG_VERSION").into(),
        sections: SetupSections {
            settings: selected
                .contains(&SetupSection::Settings)
                .then(|| preferences.clone()),
            connections,
            table_layouts,
        },
    }
}

/// Turns a parsed bundle into the review list, marking duplicates.
pub fn import_plan(
    bundle: &SetupBundle,
    existing: &[ConnectionConfig],
    existing_layouts: &HashMap<String, GridLayout>,
) -> ImportPlan {
    let connections = bundle
        .sections
        .connections
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|incoming| {
            let duplicate = existing
                .iter()
                .find(|candidate| connection_identity(candidate) == connection_identity(&incoming));
            ConnectionImportItem {
                duplicate_id: duplicate.map(|connection| connection.id.clone()),
                duplicate_name: duplicate.map(|connection| connection.name.clone()),
                decision: if duplicate.is_some() {
                    ImportDecision::Skip
                } else {
                    ImportDecision::Add
                },
                incoming,
            }
        })
        .collect();
    let layouts = bundle
        .sections
        .table_layouts
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|(key, layout)| {
            let exists = existing_layouts.contains_key(&key);
            LayoutImportItem {
                exists,
                key,
                layout: GridLayout::from_portable(layout),
                apply: !exists,
            }
        })
        .collect();
    ImportPlan {
        connections,
        layouts,
        settings: bundle
            .sections
            .settings
            .clone()
            .map(|settings| (settings.sanitized(), true)),
    }
}

/// Validates and parses a setup file. Every message is written for the user.
pub fn parse_setup(bytes: &[u8]) -> Result<SetupBundle, String> {
    if bytes.len() > MAX_SETUP_BYTES {
        return Err("That setup file is larger than 8 MB.".into());
    }
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| "That doesn't look like valid JSON.")?;
    if value.get("format").and_then(serde_json::Value::as_str) != Some(SETUP_FORMAT) {
        return Err("Not a Cellar setup file (missing the cellar.setup marker).".into());
    }
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if version > u64::from(SETUP_VERSION) {
        return Err(format!(
            "This file was exported by a newer Cellar (v{version}). Update Cellar to import it."
        ));
    }
    let bundle: SetupBundle = serde_json::from_value(value)
        .map_err(|error| format!("That setup file is malformed: {error}"))?;
    bundle
        .sections
        .has_content()
        .then_some(bundle)
        .ok_or_else(|| "This file has no importable sections.".into())
}

pub fn serialize_setup(bundle: &SetupBundle) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(bundle).map_err(|error| error.to_string())
}

/// Writes the bundle to `path` atomically: a sibling temp file is flushed and
/// renamed into place, so an interrupted export never truncates an old file.
pub fn write_setup(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Choose a file inside a folder.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    #[cfg(windows)]
    if path.exists() {
        fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    fs::rename(temporary, path).map_err(|error| error.to_string())
}

/// The fields that make two connections "the same database", ignoring the id,
/// the display name, and anything in the keychain.
pub fn connection_identity(connection: &ConnectionConfig) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        connection.engine.as_str(),
        connection.host.trim().to_lowercase(),
        connection.port,
        connection.database.trim().to_lowercase(),
        connection.user.trim().to_lowercase()
    )
}

pub fn prepared_connections(
    plan: &ImportPlan,
    existing_ids: impl IntoIterator<Item = String>,
) -> Vec<ConnectionConfig> {
    let mut taken = existing_ids.into_iter().collect::<HashSet<_>>();
    let mut prepared = Vec::new();
    for item in &plan.connections {
        let mut connection = item.incoming.clone();
        match item.decision {
            ImportDecision::Skip => continue,
            ImportDecision::Replace => {
                let Some(id) = &item.duplicate_id else {
                    continue;
                };
                connection.id = id.clone();
            }
            ImportDecision::Copy => {
                connection.name = format!("{} (imported)", connection.name);
                connection.id = unique_id(&connection.name, &taken);
            }
            ImportDecision::Add => {
                if connection.id.is_empty() || taken.contains(&connection.id) {
                    connection.id = unique_id(&connection.name, &taken);
                }
            }
        }
        taken.insert(connection.id.clone());
        prepared.push(connection);
    }
    prepared
}

/// Applies Add/Replace/Skip to every row the decision can act on.
pub fn set_connection_bulk(plan: &mut ImportPlan, decision: ImportDecision) {
    for item in &mut plan.connections {
        match decision {
            ImportDecision::Add if item.duplicate_id.is_none() => item.decision = decision,
            ImportDecision::Replace if item.duplicate_id.is_some() => item.decision = decision,
            ImportDecision::Skip => item.decision = decision,
            ImportDecision::Add | ImportDecision::Replace | ImportDecision::Copy => {}
        }
    }
}

/// Applies "apply to all" to the rows sharing the `existing` state.
pub fn set_layout_bulk(plan: &mut ImportPlan, apply: bool, existing: bool) {
    for item in &mut plan.layouts {
        if !apply || item.exists == existing {
            item.apply = apply;
        }
    }
}

/// A slug for `base` that no id in `taken` uses yet.
pub fn unique_id(base: &str, taken: &HashSet<String>) -> String {
    let slug = base
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(64)
        .collect::<String>();
    let slug = if slug.is_empty() { "connection" } else { &slug };
    if !taken.contains(slug) {
        return slug.into();
    }
    (2..)
        .map(|number| format!("{slug}-{number}"))
        .find(|candidate| !taken.contains(candidate))
        .expect("connection id space exhausted")
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use cellar_core::driver::ConnectionConfig;
    use serde_json::json;

    use super::{
        connection_identity, import_plan, parse_setup, prepared_connections, serialize_setup,
        set_connection_bulk, set_layout_bulk, setup_bundle, unique_id, ConnectionImportItem,
        ExportSetup, ImportDecision, ImportPlan, ImportSummary, LayoutImportItem, SetupSection,
    };
    use crate::grid::layout::{GridLayout, PortableGridLayout};
    use crate::preferences::Preferences;

    fn connection(id: &str, name: &str) -> ConnectionConfig {
        serde_json::from_value(json!({
            "id": id, "name": name, "engine": "postgres", "host": "localhost",
            "port": 5432, "database": "app", "user": "me", "ssl_mode": "prefer",
            "env_tag": null, "application_name": null, "color": null
        }))
        .expect("connection config")
    }

    #[test]
    fn setup_parser_rejects_wrong_markers_and_strips_unknown_secrets() {
        assert!(parse_setup(br#"{"format":"wrong","version":1,"sections":{}}"#).is_err());
        assert!(parse_setup(b"not json").is_err());
        assert!(parse_setup(br#"{"format":"cellar.setup","version":9,"sections":{}}"#).is_err());
        assert!(
            parse_setup(br#"{"format":"cellar.setup","version":1,"sections":{}}"#).is_err(),
            "a bundle with no sections is rejected"
        );
        let raw = serde_json::to_vec(&json!({
            "format": "cellar.setup",
            "version": 1,
            "exportedAt": "",
            "app": "0.2.0",
            "sections": { "connections": [{
                "id": "safe", "name": "Safe", "engine": "postgres",
                "host": "localhost", "port": 5432, "database": "app",
                "user": "me", "ssl_mode": "prefer", "env_tag": null,
                "application_name": null, "color": null, "password": "never"
            }] }
        }))
        .unwrap();
        let serialized = serialize_setup(&parse_setup(&raw).unwrap()).unwrap();
        assert!(!String::from_utf8(serialized).unwrap().contains("never"));
    }

    #[test]
    fn bulk_import_only_changes_the_requested_class() {
        let mut plan = ImportPlan {
            connections: vec![
                ConnectionImportItem {
                    incoming: connection("new", "New"),
                    duplicate_id: None,
                    duplicate_name: None,
                    decision: ImportDecision::Skip,
                },
                ConnectionImportItem {
                    incoming: connection("new", "New"),
                    duplicate_id: Some("old".into()),
                    duplicate_name: Some("Old".into()),
                    decision: ImportDecision::Skip,
                },
            ],
            layouts: Vec::new(),
            settings: None,
        };
        set_connection_bulk(&mut plan, ImportDecision::Add);
        assert_eq!(plan.connections[0].decision, ImportDecision::Add);
        assert_eq!(plan.connections[1].decision, ImportDecision::Skip);
        set_connection_bulk(&mut plan, ImportDecision::Replace);
        assert_eq!(plan.connections[1].decision, ImportDecision::Replace);
        plan.layouts = vec![
            LayoutImportItem {
                key: "new".into(),
                layout: GridLayout::from_portable(PortableGridLayout::default()),
                exists: false,
                apply: true,
            },
            LayoutImportItem {
                key: "old".into(),
                layout: GridLayout::from_portable(PortableGridLayout::default()),
                exists: true,
                apply: false,
            },
        ];
        let summary = ImportSummary::from_plan(&plan);
        assert_eq!(
            (summary.connections_added, summary.connections_replaced),
            (1, 1)
        );
        assert_eq!((summary.layouts_added, summary.layouts_skipped), (1, 1));
        set_layout_bulk(&mut plan, true, true);
        assert!(
            plan.layouts[1].apply,
            "existing layouts can be replaced in bulk"
        );
        assert!(
            plan.layouts[0].apply,
            "new layouts were untouched by that bulk"
        );
        set_layout_bulk(&mut plan, false, false);
        assert!(plan.layouts.iter().all(|item| !item.apply));
        set_connection_bulk(&mut plan, ImportDecision::Skip);
        assert!(plan
            .connections
            .iter()
            .all(|item| item.decision == ImportDecision::Skip));
    }

    #[test]
    fn export_only_carries_the_selected_sections_and_connections() {
        let export = ExportSetup {
            selected: HashSet::from([SetupSection::Connections, SetupSection::TableLayouts]),
            connection_ids: HashSet::from(["keep".to_owned()]),
        };
        let layouts = [
            (
                "keep::app::public::users".to_owned(),
                GridLayout::from_portable(PortableGridLayout::default()),
            ),
            (
                "drop::app::public::users".to_owned(),
                GridLayout::from_portable(PortableGridLayout::default()),
            ),
        ]
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();
        let bundle = setup_bundle(
            &export,
            &Preferences::default(),
            &[connection("keep", "Keep"), connection("drop", "Drop")],
            &layouts,
        );
        assert!(bundle.sections.settings.is_none());
        assert_eq!(
            bundle
                .sections
                .connections
                .as_ref()
                .map(|connections| connections.len()),
            Some(1)
        );
        let keys = bundle
            .sections
            .table_layouts
            .as_ref()
            .map(|layouts| layouts.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        assert_eq!(keys, ["keep::app::public::users"]);
    }

    #[test]
    fn import_plan_marks_duplicates_and_prepares_unique_ids() {
        let existing = [connection("keep", "Keep")];
        let mut bundle = setup_bundle(
            &ExportSetup {
                selected: HashSet::from([SetupSection::Connections]),
                connection_ids: HashSet::from(["keep".to_owned(), "other".to_owned()]),
            },
            &Preferences::default(),
            &[connection("keep", "Keep"), connection("other", "Other")],
            &Default::default(),
        );
        // The exported bundle carries two rows; re-importing them into the same
        // connection list makes both duplicates.
        let plan = import_plan(&bundle, &existing, &Default::default());
        assert_eq!(plan.connections.len(), 2);
        assert!(plan
            .connections
            .iter()
            .all(|item| item.duplicate_id.as_deref() == Some("keep")));
        let prepared = prepared_connections(&plan, existing.iter().map(|c| c.id.clone()));
        assert!(prepared.is_empty(), "duplicates default to Skip");

        bundle.sections.connections = Some(vec![connection("other", "My App")]);
        let mut plan = import_plan(&bundle, &[], &Default::default());
        assert_eq!(plan.connections[0].decision, ImportDecision::Add);
        plan.connections[0].decision = ImportDecision::Copy;
        let prepared = prepared_connections(&plan, std::iter::empty());
        assert_eq!(prepared[0].name, "My App (imported)");
        assert_eq!(prepared[0].id, "my-app--imported");
    }

    #[test]
    fn identities_ignore_display_names_and_ids() {
        let first = connection("a", "One");
        let mut second = connection("b", "Two");
        second.host = " LOCALHOST ".into();
        assert_eq!(connection_identity(&first), connection_identity(&second));
        second.database = "other".into();
        assert_ne!(connection_identity(&first), connection_identity(&second));
    }

    #[test]
    fn unique_ids_slug_names_and_avoid_collisions() {
        let taken = HashSet::new();
        assert_eq!(unique_id("My App", &taken), "my-app");
        assert_eq!(unique_id("", &taken), "connection");
        let taken = HashSet::from(["my-app".to_owned(), "my-app-2".to_owned()]);
        assert_eq!(unique_id("My App", &taken), "my-app-3");
    }
}
