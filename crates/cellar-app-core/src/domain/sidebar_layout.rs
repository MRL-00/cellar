//! Sidebar folder/connection ordering and the read-only legacy WebKit
//! local-storage migration used for first-run preference and layout import.

use std::{collections::HashSet, fs, path::PathBuf};

use cellar_core::driver::ConnectionConfig;
use serde::{Deserialize, Serialize};
use sqlx::{sqlite::SqliteConnectOptions, ConnectOptions, Connection, Row};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SidebarItem {
    Connection {
        id: String,
    },
    Folder {
        id: String,
        name: String,
        collapsed: bool,
        #[serde(default)]
        children: Vec<String>,
        color: Option<String>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct SidebarLayout {
    pub items: Vec<SidebarItem>,
    pub shell: Option<ShellLayout>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellLayout {
    pub panels: ShellPanels,
    pub left_width: f32,
    pub right_width: f32,
    pub bottom_height: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct ShellPanels {
    pub left: bool,
    pub right: bool,
    pub bottom: bool,
}

#[derive(Deserialize)]
struct PersistedLayout {
    state: PersistedState,
}

#[derive(Deserialize)]
struct PersistedState {
    items: Vec<SidebarItem>,
}

#[derive(Deserialize)]
struct PersistedShell {
    state: ShellLayout,
}

impl SidebarLayout {
    pub async fn load(connections: &[ConnectionConfig]) -> Self {
        let valid: HashSet<&str> = connections.iter().map(|c| c.id.as_str()).collect();
        let mut best = Vec::new();
        let mut best_score = 0;
        let mut best_path = None;
        for path in legacy_local_storage_paths() {
            let Some(items) = read_layout(&path).await else {
                continue;
            };
            let score = items
                .iter()
                .map(|item| match item {
                    SidebarItem::Connection { id } => usize::from(valid.contains(id.as_str())),
                    SidebarItem::Folder { children, .. } => children
                        .iter()
                        .filter(|id| valid.contains(id.as_str()))
                        .count(),
                })
                .sum();
            if score > best_score || score == best_score && prefers_dev_layout(&path) {
                best = items;
                best_score = score;
                best_path = Some(path);
            }
        }

        reconcile(&mut best, connections);
        let shell = match best_path {
            Some(path) => read_shell_layout(&path).await,
            None => None,
        };
        Self { items: best, shell }
    }
}

pub fn reconcile(items: &mut Vec<SidebarItem>, connections: &[ConnectionConfig]) {
    let valid = connections
        .iter()
        .map(|connection| connection.id.as_str())
        .collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    items.retain_mut(|item| match item {
        SidebarItem::Connection { id } => valid.contains(id.as_str()) && seen.insert(id.clone()),
        SidebarItem::Folder { children, .. } => {
            children.retain(|id| valid.contains(id.as_str()) && seen.insert(id.clone()));
            true
        }
    });
    items.extend(
        connections
            .iter()
            .filter(|connection| !seen.contains(&connection.id))
            .map(|connection| SidebarItem::Connection {
                id: connection.id.clone(),
            }),
    );
}

/// Finds pre-GPUI WebKit local-storage databases for one-time preference and
/// layout migration. This remains read-only so users can skip directly from an
/// older release without losing their setup.
pub fn legacy_local_storage_paths() -> Vec<PathBuf> {
    let Some(library) = dirs::home_dir().map(|path| path.join("Library/WebKit")) else {
        return Vec::new();
    };
    ["cellar-desktop", "com.cellar.desktop"]
        .into_iter()
        .flat_map(|bundle| {
            let root = library.join(bundle).join("WebsiteData/Default");
            fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| {
                    let name = entry.file_name();
                    entry
                        .path()
                        .join(name)
                        .join("LocalStorage/localstorage.sqlite3")
                })
                .filter(|path| path.is_file())
                .collect::<Vec<_>>()
        })
        .collect()
}

async fn read_layout(path: &std::path::Path) -> Option<Vec<SidebarItem>> {
    let json = read_local_storage_value(path, "cellar.sidebarLayout.v1").await?;
    serde_json::from_str::<PersistedLayout>(&json)
        .ok()
        .map(|layout| layout.state.items)
}

async fn read_shell_layout(path: &std::path::Path) -> Option<ShellLayout> {
    let json = read_local_storage_value(path, "cellar.layout.v1").await?;
    serde_json::from_str::<PersistedShell>(&json)
        .ok()
        .map(|layout| layout.state)
}

pub async fn read_local_storage_value(path: &std::path::Path, key: &str) -> Option<String> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .disable_statement_logging();
    let mut connection = sqlx::SqliteConnection::connect_with(&options).await.ok()?;
    let bytes: Vec<u8> = sqlx::query("SELECT value FROM ItemTable WHERE key = ?")
        .bind(key)
        .fetch_one(&mut connection)
        .await
        .ok()?
        .try_get(0)
        .ok()?;
    decode_webkit_value(&bytes)
}

pub fn decode_webkit_value(bytes: &[u8]) -> Option<String> {
    let utf16: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16(&utf16).ok()
}

pub fn prefers_dev_layout(path: &std::path::Path) -> bool {
    let Some(origin) = path.ancestors().nth(2).map(|dir| dir.join("origin")) else {
        return false;
    };
    fs::read(origin).is_ok_and(|bytes| bytes.windows(3).any(|window| window == [1, 0x96, 0x05]))
}

impl SidebarLayout {
    /// Drops stale connection ids and appends any connection not yet placed.
    pub fn reconcile(&mut self, connections: &[ConnectionConfig]) {
        reconcile(&mut self.items, connections);
    }
}

pub fn connection_matches(config: &ConnectionConfig, query: &str) -> bool {
    [
        config.name.as_str(),
        config.host.as_str(),
        config.database.as_str(),
        config.user.as_str(),
    ]
    .iter()
    .any(|value| value.to_lowercase().contains(query))
        || format!("{:?}", config.engine)
            .to_lowercase()
            .contains(query)
}

#[cfg(test)]
mod tests {
    use cellar_core::driver::{ConnectionConfig, Engine, SslMode};

    use super::{connection_matches, decode_webkit_value, reconcile, SidebarItem};

    #[test]
    fn decodes_webkit_utf16_local_storage() {
        let bytes: Vec<u8> = "{\"state\":{}}"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(
            decode_webkit_value(&bytes).as_deref(),
            Some("{\"state\":{}}")
        );
    }

    #[test]
    fn connection_filter_matches_visible_metadata() {
        let config = ConnectionConfig {
            id: "prod".into(),
            name: "Epic Prod V2".into(),
            engine: Engine::Postgres,
            host: "db.internal".into(),
            port: 5432,
            user: "cellar".into(),
            database: "epicdb".into(),
            ssl_mode: SslMode::Prefer,
            ssh: None,
            env_tag: None,
            application_name: None,
            color: None,
        };
        assert!(connection_matches(&config, "epic prod"));
        assert!(connection_matches(&config, "postgres"));
        assert!(connection_matches(&config, "db.internal"));
        assert!(!connection_matches(&config, "sqlite"));

        let mut layout = Vec::new();
        reconcile(&mut layout, &[config]);
        assert!(matches!(layout.as_slice(), [SidebarItem::Connection { id }] if id == "prod"));
    }
}
