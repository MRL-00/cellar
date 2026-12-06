//! SQL completion for the query editor: relation/column lookup, alias
//! resolution, and the keyword and snippet catalogues.
//!
//! The returned items are framework-neutral; a front end maps
//! [`CompletionKind`] onto its own menu styling.

use std::{collections::HashSet, sync::LazyLock};

use cellar_core::schema::{Column, Database};
use regex::Regex;

static ALIAS_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(?:from|join|update|into)\s+((?:"[^"]+"|[A-Za-z_][\w$]*)(?:\s*\.\s*(?:"[^"]+"|[A-Za-z_][\w$]*))?)(?:\s+(?:as\s+)?([A-Za-z_][\w$]*))?"#)
        .expect("static SQL alias regex")
});

/// What an item completes to. Front ends pick an icon and colour per kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Table,
    View,
    Column,
    Schema,
    Keyword,
    Snippet,
}

/// One completion candidate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    /// Secondary text, such as a column's engine-native type.
    pub detail: Option<String>,
    pub kind: Option<CompletionKind>,
    /// Text to insert instead of the label (snippets).
    pub insert_text: Option<String>,
    /// How much of the label the typed word already covers, so the menu
    /// highlights exactly that prefix.
    pub filter_text: Option<String>,
}

#[derive(Clone, Debug)]
struct Relation {
    schema: String,
    name: String,
    columns: Vec<Column>,
    kind: CompletionKind,
}

/// Completion provider over one connection's loaded database.
pub struct SqlCompletionProvider {
    relations: Vec<Relation>,
}

impl SqlCompletionProvider {
    /// Builds the provider for `database`, falling back to the connection's
    /// default, then to the first loaded database.
    pub fn new(databases: &[Database], database: &str) -> Self {
        let selected = databases
            .iter()
            .find(|item| item.name == database)
            .or_else(|| databases.iter().find(|item| item.is_default))
            .or_else(|| databases.first());
        let relations = selected
            .into_iter()
            .flat_map(|database| &database.schemas)
            .flat_map(|schema| {
                schema
                    .tables
                    .iter()
                    .map(|table| Relation {
                        schema: schema.name.clone(),
                        name: table.name.clone(),
                        columns: table.columns.clone(),
                        kind: CompletionKind::Table,
                    })
                    .chain(schema.views.iter().map(|view| Relation {
                        schema: schema.name.clone(),
                        name: view.name.clone(),
                        columns: view.columns.clone(),
                        kind: CompletionKind::View,
                    }))
            })
            .collect();
        Self { relations }
    }

    /// Every candidate for the caret at byte `offset` in `sql`.
    pub fn items(&self, sql: &str, offset: usize) -> Vec<CompletionItem> {
        let before = &sql[..offset.min(sql.len())];
        let token_start = token_start(before);
        let token = &before[token_start..];
        let qualifier = token
            .rfind('.')
            .map(|dot| normalize(&token[..dot]))
            .filter(|value| !value.is_empty());
        let statement_start = before.rfind(';').map_or(0, |index| index + 1);
        let statement_end = sql[offset.min(sql.len())..]
            .find(';')
            .map_or(sql.len(), |index| offset.min(sql.len()) + index);
        let statement = &sql[statement_start..statement_end];
        let aliases = aliases(statement, &self.relations);
        if let Some(qualifier) = qualifier {
            if let Some(relation) = aliases
                .iter()
                .find_map(|(alias, relation)| (alias == &qualifier).then_some(*relation))
                .or_else(|| {
                    self.relations
                        .iter()
                        .find(|relation| normalize(&relation.name) == qualifier)
                })
            {
                return columns(&relation.columns);
            }
            let scoped = self
                .relations
                .iter()
                .filter(|relation| normalize(&relation.schema) == qualifier)
                .collect::<Vec<_>>();
            if !scoped.is_empty() {
                return relations(scoped);
            }
        }

        let previous = previous_word(&before[..token_start]);
        if [
            "from", "join", "into", "update", "table", "describe", "truncate",
        ]
        .contains(&previous.as_str())
        {
            let mut items = relations(self.relations.iter().collect());
            items.extend(schemas(&self.relations));
            items.extend(keywords());
            return items;
        }

        let mut items = snippets();
        let visible_columns: Vec<Column> = if aliases.is_empty() {
            self.relations
                .iter()
                .flat_map(|relation| relation.columns.clone())
                .collect()
        } else {
            let qualify = aliases.len() > 1;
            aliases
                .iter()
                .flat_map(|(alias, relation)| {
                    relation.columns.iter().cloned().map(move |mut column| {
                        if qualify {
                            column.name = format!("{alias}.{}", column.name);
                        }
                        column
                    })
                })
                .collect()
        };
        items.extend(columns(&visible_columns));
        items.extend(relations(self.relations.iter().collect()));
        items.extend(keywords());
        items
    }

    /// Filters `items` to the word the user is typing, then stamps the
    /// replacement range's start so the front end can swap the partial word.
    pub fn completions(&self, sql: &str, offset: usize) -> (usize, Vec<CompletionItem>) {
        let offset = offset.min(sql.len());
        let start = replacement_start(sql, offset);
        let items = matching(self.items(sql, offset), &sql[start..offset]);
        (start, items)
    }
}

/// Whether the last typed character should open the menu on its own.
pub fn is_completion_trigger(text: &str) -> bool {
    text.chars()
        .last()
        .is_some_and(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$' | '.'))
}

/// Keeps the items whose label, or its last dotted segment, starts with the
/// word being typed. Each kept item's `filter_text` is the matched prefix: the
/// menu highlights that many bytes of the label, and without it falls back to
/// the whole typed query, which can outrun a short label.
pub fn matching(items: Vec<CompletionItem>, word: &str) -> Vec<CompletionItem> {
    let word = word.trim_start_matches('"');
    items
        .into_iter()
        .filter_map(|mut item| {
            let label = item.label.to_ascii_lowercase();
            let starts = |text: &str| text.starts_with(&word.to_ascii_lowercase());
            let prefix = if starts(&label) {
                item.label.get(..word.len()).unwrap_or_default().to_owned()
            } else if label.rsplit_once('.').is_some_and(|(_, last)| starts(last)) {
                String::new()
            } else {
                return None;
            };
            item.filter_text = Some(prefix);
            Some(item)
        })
        .collect()
}

/// Byte offset where the partially typed token starts.
pub fn replacement_start(sql: &str, offset: usize) -> usize {
    let before = &sql[..offset.min(sql.len())];
    let start = token_start(before);
    before[start..]
        .rfind('.')
        .map_or(start, |dot| start + dot + 1)
}

/// The last word before the token being completed. Separators at the end of the
/// prefix leave empty segments, which must not swallow the keyword check.
fn previous_word(prefix: &str) -> String {
    prefix
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .rfind(|word| !word.is_empty())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn token_start(before: &str) -> usize {
    before
        .char_indices()
        .rev()
        .find(|(_, ch)| !ch.is_ascii_alphanumeric() && !matches!(ch, '_' | '$' | '.' | '"'))
        .map_or(0, |(index, ch)| index + ch.len_utf8())
}

fn item(label: impl Into<String>, kind: CompletionKind) -> CompletionItem {
    CompletionItem {
        label: label.into(),
        kind: Some(kind),
        ..CompletionItem::default()
    }
}

fn columns(source: &[Column]) -> Vec<CompletionItem> {
    let mut seen = HashSet::new();
    source
        .iter()
        .filter(|column| seen.insert(column.name.to_ascii_lowercase()))
        .map(|column| CompletionItem {
            detail: Some(column.data_type.clone()),
            ..item(&column.name, CompletionKind::Column)
        })
        .collect()
}

fn relations(source: Vec<&Relation>) -> Vec<CompletionItem> {
    source
        .into_iter()
        .flat_map(|relation| {
            [
                CompletionItem {
                    detail: Some(
                        match relation.kind {
                            CompletionKind::View => "view",
                            _ => "table",
                        }
                        .into(),
                    ),
                    ..item(&relation.name, relation.kind)
                },
                item(
                    format!("{}.{}", relation.schema, relation.name),
                    relation.kind,
                ),
            ]
        })
        .collect()
}

fn schemas(relations: &[Relation]) -> Vec<CompletionItem> {
    let mut seen = HashSet::new();
    relations
        .iter()
        .filter(|relation| seen.insert(relation.schema.to_ascii_lowercase()))
        .map(|relation| item(&relation.schema, CompletionKind::Schema))
        .collect()
}

/// The keyword catalogue offered after `FROM`/`JOIN` and at statement level.
pub fn keywords() -> Vec<CompletionItem> {
    [
        "SELECT",
        "FROM",
        "WHERE",
        "JOIN",
        "LEFT JOIN",
        "INNER JOIN",
        "GROUP BY",
        "ORDER BY",
        "HAVING",
        "LIMIT",
        "INSERT INTO",
        "UPDATE",
        "DELETE FROM",
        "CREATE TABLE",
        "ALTER TABLE",
        "DROP TABLE",
        "WITH",
        "VALUES",
        "RETURNING",
        "EXPLAIN",
    ]
    .into_iter()
    .map(|keyword| item(keyword, CompletionKind::Keyword))
    .collect()
}

/// Shorthand snippets that expand into statement skeletons.
pub fn snippets() -> Vec<CompletionItem> {
    [
        ("sel", "SELECT *\nFROM \nLIMIT 100;"),
        ("ins", "INSERT INTO \n  ()\nVALUES\n  ();"),
        ("upd", "UPDATE \nSET \nWHERE ;"),
        ("del", "DELETE FROM \nWHERE ;"),
        ("jln", "LEFT JOIN  ON "),
    ]
    .into_iter()
    .map(|(label, body)| CompletionItem {
        insert_text: Some(body.into()),
        ..item(label, CompletionKind::Snippet)
    })
    .collect()
}

/// Words that follow a table name but are never aliases.
const ALIAS_STOP_WORDS: &[&str] = &[
    "on",
    "where",
    "join",
    "left",
    "right",
    "inner",
    "outer",
    "full",
    "cross",
    "group",
    "order",
    "limit",
    "having",
    "set",
    "values",
    "returning",
];

fn aliases<'a>(statement: &str, relations: &'a [Relation]) -> Vec<(String, &'a Relation)> {
    ALIAS_PATTERN
        .captures_iter(statement)
        .flat_map(|capture| {
            let raw = capture.get(1)?.as_str();
            let name = normalize(raw.rsplit('.').next()?);
            let relation = relations
                .iter()
                .find(|relation| normalize(&relation.name) == name)?;
            let alias = capture
                .get(2)
                .map(|alias| normalize(alias.as_str()))
                .filter(|alias| !ALIAS_STOP_WORDS.contains(&alias.as_str()));
            Some(
                std::iter::once((name.clone(), relation)).chain(
                    alias
                        .filter(|alias| alias != &name)
                        .map(|alias| (alias, relation)),
                ),
            )
        })
        .flatten()
        .collect()
}

fn normalize(value: &str) -> String {
    value.trim().trim_matches('"').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use cellar_core::schema::{Column, Database, Schema, Table, View};

    use super::{
        is_completion_trigger, keywords, matching, replacement_start, CompletionItem,
        CompletionKind, SqlCompletionProvider,
    };

    fn column(name: &str, data_type: &str) -> Column {
        Column {
            name: name.into(),
            data_type: data_type.into(),
            nullable: false,
            default: None,
            is_primary_key: false,
            ordinal: 1,
            comment: None,
        }
    }

    fn provider() -> SqlCompletionProvider {
        SqlCompletionProvider::new(
            &[Database {
                name: "app".into(),
                is_default: true,
                schemas: vec![Schema {
                    name: "public".into(),
                    tables: vec![Table {
                        name: "customers".into(),
                        schema: "public".into(),
                        row_count: None,
                        columns: vec![column("email", "text"), column("id", "int8")],
                        primary_key: vec!["id".into()],
                        foreign_keys: Vec::new(),
                        indexes: Vec::new(),
                    }],
                    views: vec![View {
                        name: "active".into(),
                        schema: "public".into(),
                        columns: vec![column("email", "text")],
                        definition: None,
                    }],
                }],
            }],
            "app",
        )
    }

    fn labels(items: &[CompletionItem]) -> Vec<&str> {
        items.iter().map(|item| item.label.as_str()).collect()
    }

    #[test]
    fn qualifier_completion_is_scoped_to_the_relation() {
        let items = provider().items("SELECT c. FROM public.customers c", 9);
        assert_eq!(labels(&items), ["email", "id"]);
        assert!(items
            .iter()
            .all(|item| item.kind == Some(CompletionKind::Column)));
        let by_name = provider().items("SELECT customers. FROM customers", 17);
        assert_eq!(labels(&by_name), ["email", "id"]);
        let by_schema = provider().items("SELECT public. FROM public.customers", 14);
        assert_eq!(
            labels(&by_schema),
            ["customers", "public.customers", "active", "public.active"]
        );
    }

    #[test]
    fn from_position_offers_relations_schemas_and_keywords() {
        let items = provider().items("SELECT * FROM ", 14);
        assert_eq!(
            items.len(),
            4 + 1 + keywords().len(),
            "from position offers relations, schemas, and keywords only"
        );
        assert!(!items
            .iter()
            .any(|item| item.kind == Some(CompletionKind::Snippet)));
        assert!(items
            .iter()
            .any(|item| item.label == "public" && item.kind == Some(CompletionKind::Schema)));
        assert!(items
            .iter()
            .any(|item| item.detail.as_deref() == Some("view")));
    }

    #[test]
    fn ambiguous_alias_lists_qualify_columns_and_snippets_lead() {
        let items = provider().items("SELECT  FROM customers c JOIN public.customers d", 7);
        assert_eq!(items[0].kind, Some(CompletionKind::Snippet));
        assert!(items.iter().any(|item| item.label == "c.email"));
        assert!(items.iter().any(|item| item.label == "d.id"));
        let single = provider().items("SELECT  FROM customers c", 7);
        assert!(single.iter().any(|item| item.label == "c.email"));
        assert!(single.iter().any(|item| item.label == "customers.email"));
        assert!(!single.iter().any(|item| item.label == "d.email"));
    }

    #[test]
    fn typed_words_filter_items_and_bound_the_menu_highlight() {
        let items = matching(
            vec![
                CompletionItem {
                    label: "id".into(),
                    kind: Some(CompletionKind::Column),
                    ..CompletionItem::default()
                },
                CompletionItem {
                    label: "customers".into(),
                    ..CompletionItem::default()
                },
                CompletionItem {
                    label: "public.Customer_notes".into(),
                    ..CompletionItem::default()
                },
            ],
            "Custom",
        );
        let kept = items
            .iter()
            .map(|item| (item.label.as_str(), item.filter_text.as_deref()))
            .collect::<Vec<_>>();
        assert_eq!(
            kept,
            [
                ("customers", Some("custom")),
                ("public.Customer_notes", Some(""))
            ]
        );
    }

    #[test]
    fn replacement_range_covers_only_the_typed_token() {
        let sql = "SELECT public.custom";
        assert_eq!(replacement_start(sql, sql.len()), 14);
        let plain = "SELECT cust";
        assert_eq!(replacement_start(plain, plain.len()), 7);
        assert_eq!(replacement_start("SELECT ", 7), 7);
        assert_eq!(replacement_start("SELECT cust", 99), 7);
        let (start, items) = provider().completions("SELECT * FROM cust", 16);
        assert_eq!(start, 14);
        assert_eq!(labels(&items), ["customers", "public.customers"]);
    }

    #[test]
    fn triggers_only_follow_identifier_characters() {
        assert!(is_completion_trigger("a"));
        assert!(is_completion_trigger("."));
        assert!(!is_completion_trigger(" "));
        assert!(!is_completion_trigger(""));
    }
}
