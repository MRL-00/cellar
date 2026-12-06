//! Status bar text: connection labels, driver versions, SSL modes, and query
//! metrics.

use cellar_core::driver::{ConnectionConfig, SslMode};

use crate::model::{ConnectionState, TabKind, WorkspaceTab};

/// The connection a tab is bound to, if any.
pub fn tab_connection_id(tab: &WorkspaceTab) -> Option<&str> {
    match &tab.kind {
        TabKind::Table { target, .. } => Some(&target.connection_id),
        TabKind::Query { target, .. } => Some(&target.connection_id),
        TabKind::ErDiagram { target, .. } => Some(&target.connection_id),
        TabKind::SchemaCompare { config, .. } => config
            .source
            .live_connection_id()
            .or_else(|| config.target.live_connection_id()),
    }
}

/// The connection the status bar describes: the active tab's connection looked
/// up in `connections`.
pub fn active_connection<'a>(
    active_tab: Option<&WorkspaceTab>,
    connections: &'a [ConnectionConfig],
) -> Option<&'a ConnectionConfig> {
    let id = tab_connection_id(active_tab?)?;
    connections.iter().find(|config| config.id == id)
}

/// Whether the status dot is lit.
pub fn is_connected(state: Option<&ConnectionState>) -> bool {
    matches!(state, Some(ConnectionState::Connected))
}

/// "user@host", as the status bar shows the session.
pub fn session_label(config: &ConnectionConfig) -> String {
    format!("{}@{}", config.user, config.host)
}

/// Upper-case engine name shown next to the connection.
pub fn engine_label(config: &ConnectionConfig) -> String {
    config.engine.as_str().to_uppercase()
}

/// The SSL badge text, or `None` when SSL is off.
pub fn ssl_badge(config: &ConnectionConfig) -> Option<String> {
    (config.ssl_mode != SslMode::Disable).then(|| format!("SSL · {}", ssl_label(config.ssl_mode)))
}

pub fn ssl_label(mode: SslMode) -> &'static str {
    match mode {
        SslMode::Disable => "disable",
        SslMode::Prefer => "prefer",
        SslMode::Require => "require",
        SslMode::VerifyCa => "verify-ca",
        SslMode::VerifyFull => "verify-full",
    }
}

/// `rows+ · duration ms`, or the placeholder when nothing has run.
pub fn query_metrics_label(metrics: Option<(u64, bool, u64)>) -> String {
    match metrics {
        Some((rows, truncated, duration_ms)) => {
            format!(
                "{rows}{} rows · {duration_ms} ms",
                if truncated { "+" } else { "" }
            )
        }
        None => "— rows · — ms".into(),
    }
}

/// The trailing encoding label. The editor and drivers are UTF-8 only.
pub fn encoding_label() -> &'static str {
    "UTF-8 · LF"
}

/// "SQLite 3.45.0" out of a longer driver banner.
pub fn short_driver_version(version: &str) -> String {
    let mut words = version.split_whitespace();
    match (words.next(), words.next()) {
        (Some(product), Some(number)) if number.starts_with(|ch: char| ch.is_ascii_digit()) => {
            format!("{product} {number}")
        }
        _ => version.chars().take(30).collect(),
    }
}

#[cfg(test)]
mod tests {
    use cellar_core::driver::{ConnectionConfig, SslMode};
    use serde_json::json;

    use super::{
        active_connection, encoding_label, engine_label, is_connected, query_metrics_label,
        session_label, short_driver_version, ssl_badge, ssl_label, tab_connection_id,
    };
    use crate::model::{ConnectionState, QueryState, QueryTarget, TabKind, WorkspaceTab};

    fn connection(id: &str) -> ConnectionConfig {
        serde_json::from_value(json!({
            "id": id, "name": "App", "engine": "postgres", "host": "localhost",
            "port": 5432, "database": "app", "user": "me", "ssl_mode": "prefer",
            "env_tag": null, "application_name": null, "color": null
        }))
        .expect("connection config")
    }

    #[test]
    fn ssl_labels_match_serialized_classic_values() {
        assert_eq!(ssl_label(SslMode::VerifyCa), "verify-ca");
        assert_eq!(ssl_label(SslMode::VerifyFull), "verify-full");
        assert_eq!(ssl_label(SslMode::Disable), "disable");
    }

    #[test]
    fn ssl_badges_only_show_when_ssl_is_on() {
        let mut config = connection("primary");
        assert_eq!(ssl_badge(&config).as_deref(), Some("SSL · prefer"));
        config.ssl_mode = SslMode::Disable;
        assert_eq!(ssl_badge(&config), None);
        assert_eq!(session_label(&config), "me@localhost");
        assert_eq!(engine_label(&config), "POSTGRES");
    }

    #[test]
    fn active_connection_follows_the_active_tab() {
        let connections = [connection("primary"), connection("analytics")];
        let tab = WorkspaceTab {
            id: 1,
            title: "q".into(),
            pinned: false,
            kind: TabKind::Query {
                target: QueryTarget {
                    connection_id: "analytics".into(),
                    database: "app".into(),
                },
                state: QueryState::Editing,
            },
        };
        assert_eq!(
            active_connection(Some(&tab), &connections).map(|config| config.id.as_str()),
            Some("analytics")
        );
        assert_eq!(active_connection(None, &connections), None);
        assert_eq!(tab_connection_id(&tab), Some("analytics"));
        assert!(is_connected(Some(&ConnectionState::Connected)));
        assert!(!is_connected(Some(&ConnectionState::Disconnected)));
        assert!(!is_connected(None));
    }

    #[test]
    fn query_metrics_mark_truncation_and_placeholder() {
        assert_eq!(query_metrics_label(None), "— rows · — ms");
        assert_eq!(
            query_metrics_label(Some((500, false, 12))),
            "500 rows · 12 ms"
        );
        assert_eq!(
            query_metrics_label(Some((500, true, 12))),
            "500+ rows · 12 ms"
        );
        assert_eq!(encoding_label(), "UTF-8 · LF");
    }

    #[test]
    fn driver_versions_keep_the_product_and_number() {
        assert_eq!(
            short_driver_version("SQLite 3.45.0 2024-01-01"),
            "SQLite 3.45.0"
        );
        assert_eq!(short_driver_version("libpq 16"), "libpq 16");
        assert_eq!(short_driver_version("unknown"), "unknown");
        assert_eq!(
            short_driver_version("averylongdriverversionwithoutnumbers"),
            "averylongdriverversionwithoutn"
        );
    }
}
