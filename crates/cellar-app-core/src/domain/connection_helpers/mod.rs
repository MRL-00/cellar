//! Connection editor defaults, placeholders, and connect-lifecycle decisions.

use cellar_core::driver::{Engine, SslMode};

use crate::model::ConnectionState;

/// Trimmed input text, as every connection field is stored.
pub fn text(value: &str) -> String {
    value.trim().to_string()
}

/// Trimmed input text, with an empty field becoming `None`.
pub fn optional_text(value: &str) -> Option<String> {
    let value = text(value);
    (!value.is_empty()).then_some(value)
}

/// A URL-safe id derived from a connection name.
pub fn slug(value: &str) -> String {
    let slug = value
        .to_lowercase()
        .chars()
        .fold(String::new(), |mut out, c| {
            if c.is_ascii_alphanumeric() {
                out.push(c);
            } else if !out.ends_with('-') {
                out.push('-');
            }
            out
        });
    slug.trim_matches('-').chars().take(64).collect::<String>()
}

/// The engine's default port; 0 means the connection does not use one.
pub fn default_port(engine: Engine) -> u16 {
    match engine {
        Engine::Postgres | Engine::Supabase | Engine::Neon => 5432,
        Engine::MySql | Engine::PlanetScale => 3306,
        Engine::Mssql | Engine::Azure => 1433,
        Engine::Sqlite => 0,
        Engine::Firestore | Engine::Convex | Engine::Cosmos => 443,
    }
}

/// The database a new connection starts on.
pub fn default_database(engine: Engine) -> &'static str {
    match engine {
        Engine::Postgres | Engine::Supabase => "postgres",
        Engine::MySql => "mysql",
        Engine::Mssql | Engine::Azure => "master",
        Engine::Neon => "neondb",
        _ => "",
    }
}

/// The host and user a new connection starts with.
pub fn default_host_user(engine: Engine) -> (&'static str, &'static str) {
    match engine {
        Engine::Firestore => ("firestore.googleapis.com", "(default)"),
        Engine::Supabase => ("", "postgres"),
        Engine::Convex | Engine::Cosmos | Engine::Neon | Engine::PlanetScale | Engine::Sqlite => {
            ("", "")
        }
        _ => ("localhost", ""),
    }
}

/// The SSL mode a new connection starts with. Hosted engines require TLS.
pub fn default_ssl(engine: Engine) -> SslMode {
    match engine {
        Engine::Sqlite => SslMode::Disable,
        Engine::Firestore
        | Engine::Convex
        | Engine::Cosmos
        | Engine::Supabase
        | Engine::Neon
        | Engine::PlanetScale => SslMode::Require,
        _ => SslMode::Prefer,
    }
}

/// Example connection name for the engine's name field.
pub fn name_placeholder(engine: Engine) -> String {
    match engine {
        Engine::Firestore => "prod-firestore".into(),
        Engine::Convex => "prod-convex".into(),
        Engine::Cosmos => "prod-cosmos".into(),
        _ => format!("local-{}", engine.as_str()),
    }
}

pub fn host_placeholder(engine: Engine) -> &'static str {
    match engine {
        Engine::Convex => "acoustic-panther-123.convex.cloud",
        Engine::Cosmos => "myaccount.documents.azure.com",
        Engine::Supabase => "db.abcdefghijkl.supabase.co",
        Engine::Neon => "ep-cool-name-123456.us-east-1.aws.neon.tech",
        Engine::PlanetScale => "aws.connect.psdb.cloud",
        _ => "",
    }
}

pub fn database_placeholder(engine: Engine) -> &'static str {
    match engine {
        Engine::Firestore => "my-gcp-project",
        Engine::Cosmos => "mydb (optional)",
        _ => "",
    }
}

pub fn user_placeholder(engine: Engine) -> &'static str {
    if engine == Engine::Firestore {
        "(default)"
    } else {
        ""
    }
}

/// The password field's placeholder: a masking note when a secret is already
/// stored, otherwise the shape the engine expects.
pub fn password_placeholder(engine: Engine, existing: bool) -> &'static str {
    if existing {
        "•••••••• (unchanged)"
    } else {
        match engine {
            Engine::Firestore => "{ service_account_json }",
            Engine::Convex => "prod:acoustic-panther-123|…",
            Engine::Cosmos => "Account primary key",
            _ => "",
        }
    }
}

/// Whether a string is a `#rrggbb` colour.
pub fn valid_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

/// Whether a superseded connect may close the runtime connection for its ID.
///
/// A stale attempt may have opened a connection (or tunnel) after save/delete
/// already disconnected, even when introspection later failed, and the runtime
/// would reuse it with the old config. Revisions reset the state to
/// `Disconnected`, so `Connecting`/`Connected`/`Disconnecting` here belong to a
/// newer attempt that owns the runtime connection and must not be torn down.
pub fn close_stale_connection(current: &ConnectionState) -> bool {
    matches!(
        current,
        ConnectionState::Disconnected | ConnectionState::Error(_)
    )
}

#[cfg(test)]
mod tests {
    use cellar_core::driver::{Engine, SslMode};

    use super::{
        close_stale_connection, database_placeholder, default_database, default_host_user,
        default_port, default_ssl, host_placeholder, name_placeholder, optional_text,
        password_placeholder, slug, text, user_placeholder, valid_color,
    };
    use crate::model::ConnectionState;

    #[test]
    fn connection_defaults_match_classic() {
        assert_eq!(slug(" Local DB / Dev "), "local-db-dev");
        assert!(valid_color("#4f8ff7"));
        assert!(!valid_color("red"));
        assert_eq!(default_database(Engine::Postgres), "postgres");
        assert_eq!(default_port(Engine::Sqlite), 0);
        assert_eq!(default_port(Engine::Cosmos), 443);
        assert_eq!(name_placeholder(Engine::Postgres), "local-postgres");
        assert_eq!(
            host_placeholder(Engine::Neon),
            "ep-cool-name-123456.us-east-1.aws.neon.tech"
        );
        assert_eq!(database_placeholder(Engine::Cosmos), "mydb (optional)");
        assert_eq!(user_placeholder(Engine::Firestore), "(default)");
        assert_eq!(
            password_placeholder(Engine::Convex, false),
            "prod:acoustic-panther-123|…"
        );
        assert_eq!(
            password_placeholder(Engine::Postgres, true),
            "•••••••• (unchanged)"
        );
    }

    #[test]
    fn hosted_engines_require_tls_and_local_ones_do_not() {
        assert_eq!(default_ssl(Engine::Postgres), SslMode::Prefer);
        assert_eq!(default_ssl(Engine::Neon), SslMode::Require);
        assert_eq!(default_ssl(Engine::Sqlite), SslMode::Disable);
        assert_eq!(
            default_host_user(Engine::Firestore).0,
            "firestore.googleapis.com"
        );
        assert_eq!(default_host_user(Engine::MySql), ("localhost", ""));
        assert_eq!(default_host_user(Engine::Supabase).1, "postgres");
    }

    #[test]
    fn input_helpers_trim_and_drop_empty_fields() {
        assert_eq!(text("  app  "), "app");
        assert_eq!(optional_text("   "), None);
        assert_eq!(optional_text(" app "), Some("app".into()));
        assert_eq!(slug(""), "");
        assert_eq!(slug("a  b"), "a-b");
    }

    #[test]
    fn stale_connect_closes_only_when_no_newer_attempt_owns_the_id() {
        assert!(close_stale_connection(&ConnectionState::Disconnected));
        assert!(close_stale_connection(&ConnectionState::Error(
            "failed".into()
        )));
        assert!(!close_stale_connection(&ConnectionState::Connecting));
        assert!(!close_stale_connection(&ConnectionState::Connected));
        assert!(!close_stale_connection(&ConnectionState::Disconnecting));
    }
}
