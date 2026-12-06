//! Settings search: the catalogue of searchable settings rows and token
//! matching that ranks label hits above section and value hits.

/// Settings pages a search result can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsCategory {
    General,
    Appearance,
    Editor,
    Grid,
    Keymap,
    Connections,
    History,
    Backups,
    Ai,
    Privacy,
    Updates,
    About,
}

impl SettingsCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Editor => "Editor",
            Self::Grid => "Data grid",
            Self::Keymap => "Keymap",
            Self::Connections => "Connections",
            Self::History => "Query history",
            Self::Backups => "Backups & exports",
            Self::Ai => "AI Assistant",
            Self::Privacy => "Privacy & telemetry",
            Self::Updates => "Updates",
            Self::About => "About",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::General => "icons/settings.svg",
            Self::Appearance => "icons/layout.svg",
            Self::Editor => "icons/edit.svg",
            Self::Grid => "icons/table.svg",
            Self::Keymap => "icons/terminal.svg",
            Self::Connections => "icons/database.svg",
            Self::History => "icons/history.svg",
            Self::Backups => "icons/cloud.svg",
            Self::Ai => "icons/sparkles.svg",
            Self::Privacy => "icons/lock.svg",
            Self::Updates => "icons/power.svg",
            Self::About => "icons/info.svg",
        }
    }
}

/// One searchable settings row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub category: SettingsCategory,
    pub section: &'static str,
    pub label: &'static str,
    /// Extra words the row should answer to (values, synonyms, storage paths).
    pub terms: &'static str,
}

const fn entry(
    category: SettingsCategory,
    section: &'static str,
    label: &'static str,
    terms: &'static str,
) -> Entry {
    Entry {
        category,
        section,
        label,
        terms,
    }
}

/// Every settings row the search dialog indexes.
pub const ENTRIES: &[Entry] = &[
    entry(
        SettingsCategory::General,
        "General",
        "Startup",
        "restore last session empty workspace welcome",
    ),
    entry(
        SettingsCategory::General,
        "General",
        "Default schema search path",
        "public audit analytics",
    ),
    entry(
        SettingsCategory::General,
        "General",
        "Confirm before quitting",
        "quit exit",
    ),
    entry(
        SettingsCategory::General,
        "General",
        "Allow background queries",
        "execution",
    ),
    entry(
        SettingsCategory::General,
        "Updates",
        "Channel",
        "stable beta nightly",
    ),
    entry(
        SettingsCategory::General,
        "Updates",
        "Auto-install on quit",
        "",
    ),
    entry(
        SettingsCategory::Appearance,
        "Theme",
        "Theme",
        "system dark light",
    ),
    entry(
        SettingsCategory::Appearance,
        "Theme",
        "Accent",
        "color colour swatch palette",
    ),
    entry(
        SettingsCategory::Appearance,
        "Theme",
        "Density",
        "compact comfortable",
    ),
    entry(
        SettingsCategory::Appearance,
        "Type",
        "Interface font",
        "sans typeface geist inter",
    ),
    entry(
        SettingsCategory::Appearance,
        "Type",
        "Editor / mono font",
        "monospace sql jetbrains",
    ),
    entry(
        SettingsCategory::Appearance,
        "Type",
        "Font size",
        "scale interface px",
    ),
    entry(
        SettingsCategory::Appearance,
        "Window",
        "Show traffic lights",
        "macos window",
    ),
    entry(
        SettingsCategory::Appearance,
        "Window",
        "Native window controls",
        "title bar",
    ),
    entry(SettingsCategory::Editor, "SQL editor", "Tab size", "2 4 8"),
    entry(
        SettingsCategory::Editor,
        "SQL editor",
        "Indent with",
        "spaces tabs",
    ),
    entry(
        SettingsCategory::Editor,
        "SQL editor",
        "Auto-format on save",
        "format",
    ),
    entry(
        SettingsCategory::Editor,
        "SQL editor",
        "Keyword case",
        "UPPER lower Preserve",
    ),
    entry(
        SettingsCategory::Editor,
        "SQL editor",
        "Show line numbers",
        "gutter",
    ),
    entry(
        SettingsCategory::Editor,
        "SQL editor",
        "Soft wrap",
        "long lines",
    ),
    entry(
        SettingsCategory::Editor,
        "SQL editor",
        "Bracket matching",
        "parentheses pairs",
    ),
    entry(
        SettingsCategory::Editor,
        "Execution",
        "Statement at cursor runs",
        "current statement selection whole file run",
    ),
    entry(
        SettingsCategory::Editor,
        "Execution",
        "LIMIT applied to SELECT *",
        "row limit select",
    ),
    entry(
        SettingsCategory::Grid,
        "Data grid",
        "Row height",
        "20px 22px 28px 36px",
    ),
    entry(
        SettingsCategory::Grid,
        "Data grid",
        "NULL display",
        "dim italic strong empty",
    ),
    entry(
        SettingsCategory::Grid,
        "Data grid",
        "Number alignment",
        "left right",
    ),
    entry(
        SettingsCategory::Grid,
        "Data grid",
        "Stripe alternating rows",
        "zebra",
    ),
    entry(
        SettingsCategory::Grid,
        "Data grid",
        "Remember table sort",
        "column order by persist",
    ),
    entry(
        SettingsCategory::Grid,
        "Data grid",
        "Sticky pkey column",
        "primary key frozen",
    ),
    entry(
        SettingsCategory::Grid,
        "Data grid",
        "Truncate cells over",
        "max cell preview length characters",
    ),
    entry(
        SettingsCategory::Keymap,
        "Keymap",
        "Preset",
        "Cellar DataGrip VS Code Linear",
    ),
    entry(
        SettingsCategory::Keymap,
        "Workspace",
        "Command palette",
        "new connection sql tab settings",
    ),
    entry(
        SettingsCategory::Keymap,
        "Editor",
        "Run statement",
        "run selection format ghost text",
    ),
    entry(
        SettingsCategory::Keymap,
        "Grid",
        "Edit cell",
        "revert commit set null",
    ),
    entry(
        SettingsCategory::Connections,
        "Defaults for new connections",
        "Read-only by default",
        "safety",
    ),
    entry(
        SettingsCategory::Connections,
        "Defaults for new connections",
        "Connection timeout",
        "seconds",
    ),
    entry(
        SettingsCategory::Connections,
        "Defaults for new connections",
        "Keep-alive interval",
        "seconds",
    ),
    entry(
        SettingsCategory::Connections,
        "Defaults for new connections",
        "Application name",
        "cellar client",
    ),
    entry(
        SettingsCategory::Connections,
        "Production safety",
        "Confirm DML on prod",
        "destructive",
    ),
    entry(
        SettingsCategory::Connections,
        "Production safety",
        "Confirm DROP / TRUNCATE on prod",
        "production destructive",
    ),
    entry(
        SettingsCategory::Connections,
        "Production safety",
        "Block UPDATE without WHERE",
        "",
    ),
    entry(
        SettingsCategory::Connections,
        "Production safety",
        "Block DELETE without WHERE",
        "",
    ),
    entry(
        SettingsCategory::Connections,
        "Production safety",
        "Max rows affected before warn",
        "",
    ),
    entry(
        SettingsCategory::History,
        "Query history",
        "Retain history for",
        "7 days 30 days 90 days forever",
    ),
    entry(
        SettingsCategory::History,
        "Query history",
        "Store query results",
        "",
    ),
    entry(
        SettingsCategory::History,
        "Query history",
        "Storage summary",
        "queries last cleared MB",
    ),
    entry(
        SettingsCategory::Backups,
        "Backups",
        "Auto-snapshot before commits",
        "pg_dump schema-only affected rows",
    ),
    entry(
        SettingsCategory::Backups,
        "Backups",
        "Snapshot location",
        "~/.cellar/snapshots",
    ),
    entry(
        SettingsCategory::Backups,
        "Backups",
        "Retain snapshots for",
        "days",
    ),
    entry(
        SettingsCategory::Backups,
        "Export defaults",
        "Format",
        "CSV JSON Parquet SQL INSERT",
    ),
    entry(
        SettingsCategory::Backups,
        "Export defaults",
        "NULL as",
        "\\N",
    ),
    entry(
        SettingsCategory::Backups,
        "Export defaults",
        "Include headers",
        "",
    ),
    entry(
        SettingsCategory::Ai,
        "AI Assistant",
        "Bring-your-own-key",
        "schema queries results privacy",
    ),
    entry(
        SettingsCategory::Ai,
        "Provider",
        "Provider",
        "Anthropic OpenAI Google local custom Ollama",
    ),
    entry(
        SettingsCategory::Ai,
        "Provider",
        "Model",
        "claude gpt gemini fast balanced max",
    ),
    entry(
        SettingsCategory::Ai,
        "Provider",
        "API key",
        "keychain stored secret",
    ),
    entry(
        SettingsCategory::Ai,
        "Provider",
        "Endpoint",
        "proxy custom router OpenAI-compatible",
    ),
    entry(
        SettingsCategory::Ai,
        "Danger zone",
        "Clear AI conversation history",
        "local delete",
    ),
    entry(
        SettingsCategory::Ai,
        "Danger zone",
        "Revoke API key",
        "remove from keychain provider",
    ),
    entry(
        SettingsCategory::Privacy,
        "Telemetry",
        "Send anonymous usage stats",
        "off local private",
    ),
    entry(
        SettingsCategory::Privacy,
        "Telemetry",
        "Send crash reports",
        "stack traces off",
    ),
    entry(
        SettingsCategory::Privacy,
        "Stored locally only",
        "Local data",
        "history snapshots schemas cellar",
    ),
    entry(
        SettingsCategory::Updates,
        "Updates",
        "Version",
        "updater last checked check now",
    ),
    entry(
        SettingsCategory::Updates,
        "Updates",
        "Channel",
        "stable beta nightly",
    ),
    entry(
        SettingsCategory::Updates,
        "Updates",
        "Auto-install on quit",
        "release",
    ),
    entry(
        SettingsCategory::About,
        "About",
        "Cellar",
        "database client development MIT licence",
    ),
    entry(
        SettingsCategory::About,
        "About",
        "Links",
        "docs github changelog acknowledgements",
    ),
];

/// Matches settings rows against a multi-token query, best hit first.
///
/// Every token must appear somewhere in the row; the score sums one weight per
/// token depending on where it matched (category 8, label 6, section 4, values
/// 2). Ties sort by category and label so the list is stable.
pub fn search(query: &str) -> Vec<Entry> {
    let tokens = query
        .to_ascii_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut matches = ENTRIES
        .iter()
        .filter_map(|entry| {
            let category = entry.category.label().to_ascii_lowercase();
            let section = entry.section.to_ascii_lowercase();
            let label = entry.label.to_ascii_lowercase();
            let terms = entry.terms.to_ascii_lowercase();
            let haystack = format!("{category} {section} {label} {terms}");
            tokens
                .iter()
                .all(|token| haystack.contains(token))
                .then(|| {
                    let score = tokens
                        .iter()
                        .map(|token| {
                            if category.contains(token) {
                                8
                            } else if label.contains(token) {
                                6
                            } else if section.contains(token) {
                                4
                            } else {
                                2
                            }
                        })
                        .sum::<u16>();
                    (*entry, score)
                })
        })
        .collect::<Vec<_>>();
    matches.sort_by_key(|(entry, score)| {
        (
            std::cmp::Reverse(*score),
            entry.category.label(),
            entry.label,
        )
    });
    matches.into_iter().map(|(entry, _)| entry).collect()
}

/// The results header's summary line.
pub fn results_summary(count: usize, query: &str) -> String {
    match count {
        0 => format!("No settings match \"{query}\""),
        1 => format!("1 match for \"{query}\""),
        count => format!("{count} matches for \"{query}\""),
    }
}

#[cfg(test)]
mod tests {
    use super::{results_summary, search, SettingsCategory, ENTRIES};

    #[test]
    fn settings_search_matches_all_tokens_and_ranks_labels() {
        let results = search("provider key");
        assert_eq!(results.first().map(|entry| entry.label), Some("API key"));
        assert!(search("soft wrap")
            .iter()
            .any(|entry| entry.label == "Soft wrap"));
        assert!(search("no-such-setting").is_empty());
    }

    #[test]
    fn every_category_is_indexed_and_has_a_label_and_icon() {
        let categories = [
            SettingsCategory::General,
            SettingsCategory::Appearance,
            SettingsCategory::Editor,
            SettingsCategory::Grid,
            SettingsCategory::Keymap,
            SettingsCategory::Connections,
            SettingsCategory::History,
            SettingsCategory::Backups,
            SettingsCategory::Ai,
            SettingsCategory::Privacy,
            SettingsCategory::Updates,
            SettingsCategory::About,
        ];
        for category in categories {
            assert!(!category.label().is_empty());
            assert!(category.icon().starts_with("icons/"));
            assert!(
                ENTRIES.iter().any(|entry| entry.category == category),
                "{} has no searchable rows",
                category.label()
            );
        }
    }

    #[test]
    fn empty_queries_list_every_row_and_count_wording_pluralizes() {
        assert_eq!(search("").len(), ENTRIES.len());
        assert_eq!(results_summary(0, "x"), "No settings match \"x\"");
        assert_eq!(results_summary(1, "x"), "1 match for \"x\"");
        assert_eq!(results_summary(4, "x"), "4 matches for \"x\"");
    }
}
