//! Engine labels, brand colours, field captions, and the engine switch.
//!
//! These are the strings and defaults the connection editor and its tests read,
//! kept apart from the drawing code so both stay small.

use super::CellarApp;
use super::connection::editor_mut;
use cellar_app_core::domain::connection_helpers;
use cellar_core::driver::{Engine, EnvTag, SslMode};

/// The engine order the picker shows, matching the GPUI client.
pub(super) const ENGINES: [Engine; 11] = [
    Engine::Postgres,
    Engine::MySql,
    Engine::Sqlite,
    Engine::Supabase,
    Engine::Neon,
    Engine::PlanetScale,
    Engine::Firestore,
    Engine::Convex,
    Engine::Cosmos,
    Engine::Mssql,
    Engine::Azure,
];

pub(super) fn engine_label(engine: Engine) -> &'static str {
    match engine {
        Engine::Postgres => "PostgreSQL",
        Engine::MySql => "MySQL",
        Engine::Mssql => "SQL Server",
        Engine::Azure => "Azure SQL",
        Engine::Sqlite => "SQLite",
        Engine::Firestore => "Firestore",
        Engine::Convex => "Convex",
        Engine::Cosmos => "Cosmos DB",
        Engine::Supabase => "Supabase",
        Engine::Neon => "Neon",
        Engine::PlanetScale => "PlanetScale",
    }
}

pub(super) fn engine_color(engine: Engine) -> &'static str {
    cellar_app_core::theme_tokens::palette::engine_color(engine)
}

pub(super) fn host_label(engine: Engine) -> &'static str {
    match engine {
        Engine::Firestore => "API host",
        Engine::Convex => "Deployment host",
        Engine::Cosmos => "Account endpoint",
        _ => "Host",
    }
}

pub(super) fn database_label(engine: Engine) -> &'static str {
    match engine {
        Engine::Sqlite => "Database file",
        Engine::Firestore => "Project ID",
        _ => "Database",
    }
}

pub(super) fn password_label(engine: Engine) -> &'static str {
    match engine {
        Engine::Firestore => "Credentials",
        Engine::Convex => "Deploy key",
        Engine::Cosmos => "Primary key",
        _ => "Password",
    }
}

pub(super) fn user_label(engine: Engine) -> &'static str {
    if engine == Engine::Firestore {
        "Database ID"
    } else {
        "User"
    }
}

pub(super) fn env_label(env: EnvTag) -> &'static str {
    match env {
        EnvTag::Prod => "prod",
        EnvTag::Staging => "staging",
        EnvTag::Dev => "dev",
        EnvTag::Local => "local",
    }
}

pub(super) fn ssl_mode_label(mode: SslMode) -> &'static str {
    match mode {
        SslMode::Disable => "disable",
        SslMode::Prefer => "prefer",
        SslMode::Require => "require",
        SslMode::VerifyCa => "verify-ca",
        SslMode::VerifyFull => "verify-full",
    }
}

/// Switching engine reseeds the port and SSL defaults the new engine expects,
/// and fills empty host/database/user fields with the engine's own defaults.
pub(super) fn select_engine(app: &mut CellarApp, engine: Engine) {
    let editor = editor_mut(app);
    if editor.engine == engine {
        return;
    }
    editor.engine = engine;
    editor.message = None;
    editor.ssl_mode = connection_helpers::default_ssl(engine);
    editor
        .port
        .replace_text(connection_helpers::default_port(engine).to_string());
    let (host, user) = connection_helpers::default_host_user(engine);
    if editor.host.text.trim().is_empty() {
        editor.host.replace_text(host);
    }
    if editor.user.text.trim().is_empty() {
        editor.user.replace_text(user);
    }
    if editor.database.text.trim().is_empty() {
        editor
            .database
            .replace_text(connection_helpers::default_database(engine));
    }
}

// ---------------------------------------------------------------------------------------------
// Tabs
// ---------------------------------------------------------------------------------------------
