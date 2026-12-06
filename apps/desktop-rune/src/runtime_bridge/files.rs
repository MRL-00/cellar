//! Opening SQLite files from Finder, a drop, or a launch argument.
//!
//! A dropped `.db`/`.sqlite` file becomes (or reuses) a saved local connection,
//! so it behaves like any other connection afterwards.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cellar_core::driver::{ConnectionConfig, Engine, EnvTag, SslMode};

use crate::runtime_bridge::AppEvent;
use crate::state::CellarApp;

/// Extensions Cellar treats as SQLite databases.
pub const SQLITE_EXTENSIONS: [&str; 5] = ["db", "db3", "sdb", "sqlite", "sqlite3"];

/// Whether `path` is an existing file with a SQLite extension.
pub fn is_sqlite_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                SQLITE_EXTENSIONS
                    .iter()
                    .any(|candidate| extension.eq_ignore_ascii_case(candidate))
            })
}

/// The canonical path of a SQLite file, or `None` when it is not one.
pub fn canonical_sqlite_path(path: &Path) -> Option<PathBuf> {
    is_sqlite_file(path)
        .then(|| path.canonicalize().ok())
        .flatten()
}

/// A local connection config pointing at `path`.
pub fn config_for_path(path: &Path) -> ConnectionConfig {
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("SQLite database")
        .to_owned();
    ConnectionConfig {
        id: format!("sqlite-{}", uuid::Uuid::new_v4()),
        name,
        engine: Engine::Sqlite,
        host: String::new(),
        port: 0,
        database: path.to_string_lossy().into_owned(),
        user: String::new(),
        ssl_mode: SslMode::Disable,
        ssh: None,
        env_tag: Some(EnvTag::Local),
        application_name: None,
        color: Some("#a78bfa".into()),
    }
}

impl CellarApp {
    /// Save (or reuse) a connection per SQLite path, then connect each one.
    pub fn open_sqlite_files(&mut self, paths: &[PathBuf]) {
        let mut seen: HashSet<PathBuf> = HashSet::new();
        for path in paths {
            let Some(path) = canonical_sqlite_path(path) else {
                if path.is_file() {
                    self.bottom
                        .push_message(format!("Skipped {}: not a SQLite file", path.display()));
                }
                continue;
            };
            if !seen.insert(path.clone()) {
                continue;
            }
            if let Some(existing) = self.existing_sqlite_connection(&path) {
                if !self.model.connection_expanded(&existing) {
                    self.model.toggle_connection_expanded(&existing);
                }
                self.model.select_connection(&existing);
                self.spawn_connect(existing);
                continue;
            }
            let config = config_for_path(&path);
            let registry = Arc::clone(&self.registry);
            let bridge = self.bridge();
            self.runtime.spawn(async move {
                let result = registry
                    .save(config)
                    .await
                    .map_err(|error| error.to_string());
                bridge.send(AppEvent::SqliteFileOpened { path, result });
            });
        }
    }

    /// A saved connection already pointing at this canonical SQLite path.
    pub fn existing_sqlite_connection(&self, path: &Path) -> Option<String> {
        self.model.connections().iter().find_map(|config| {
            (config.engine == Engine::Sqlite
                && Path::new(&config.database)
                    .canonicalize()
                    .is_ok_and(|existing| existing == path))
            .then(|| config.id.clone())
        })
    }
}
