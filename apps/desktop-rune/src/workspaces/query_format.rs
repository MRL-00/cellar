//! A conservative SQL formatter for the query toolbar.
//!
//! This is deliberately not a re-printer: it never moves clauses, re-indents
//! user layout, or drops comments. It normalises what a formatter can change
//! without ever changing meaning:
//!
//! - keywords are upper-cased outside strings, dollar quotes, comments, and
//!   quoted identifiers;
//! - trailing whitespace is removed and runs of blank lines collapse to one;
//! - statements are separated by a blank line, keeping their order.
//!
//! Executable SQL is built elsewhere (`cellar_sql`, `cellar_diff`,
//! `cellar-schema-diff`); this only re-prints text the user already owns.

use cellar_core::driver::Engine;

/// Keywords the formatter upper-cases. Kept to unambiguous SQL words so an
/// unquoted identifier that happens to be spelled like one is not mangled in a
/// dialect that allows it as a name.
const KEYWORDS: &[&str] = &[
    "ADD",
    "ALL",
    "ALTER",
    "ANALYZE",
    "AND",
    "ANY",
    "AS",
    "ASC",
    "BEGIN",
    "BETWEEN",
    "BY",
    "CASCADE",
    "CASE",
    "CAST",
    "CHECK",
    "COLUMN",
    "COMMIT",
    "CONSTRAINT",
    "CREATE",
    "CROSS",
    "DATABASE",
    "DEFAULT",
    "DELETE",
    "DESC",
    "DISTINCT",
    "DO",
    "DROP",
    "ELSE",
    "END",
    "EXCEPT",
    "EXISTS",
    "EXPLAIN",
    "FALSE",
    "FETCH",
    "FILTER",
    "FIRST",
    "FOR",
    "FOREIGN",
    "FROM",
    "FULL",
    "FUNCTION",
    "GROUP",
    "HAVING",
    "IF",
    "IN",
    "INDEX",
    "INNER",
    "INSERT",
    "INTERSECT",
    "INTO",
    "IS",
    "JOIN",
    "KEY",
    "LAST",
    "LANGUAGE",
    "LATERAL",
    "LEFT",
    "LIKE",
    "LIMIT",
    "MERGE",
    "NATURAL",
    "NOT",
    "NULL",
    "NULLS",
    "OFFSET",
    "ON",
    "ONLY",
    "OR",
    "ORDER",
    "OUTER",
    "OVER",
    "PARTITION",
    "PRIMARY",
    "RECURSIVE",
    "REFERENCES",
    "RETURNS",
    "RETURNING",
    "RIGHT",
    "ROLLBACK",
    "ROW",
    "ROWS",
    "SCHEMA",
    "SELECT",
    "SET",
    "TABLE",
    "THEN",
    "TRUE",
    "TRUNCATE",
    "UNION",
    "UNIQUE",
    "UPDATE",
    "USING",
    "VACUUM",
    "VALUES",
    "VIEW",
    "WHEN",
    "WHERE",
    "WINDOW",
    "WITH",
];

/// Format `sql` for the query editor. `engine` is accepted for symmetry with
/// the other typed SQL builders; the keyword set here is the SQL-92 overlap all
/// supported dialects share.
pub fn format_sql(sql: &str, engine: Engine) -> String {
    let _ = engine;
    let upper = upper_keywords(sql);
    let statements = cellar_sql::split_statements(&upper)
        .into_iter()
        .map(|statement| tidy_lines(statement.text))
        .filter(|statement| !statement.is_empty())
        .collect::<Vec<_>>();
    if statements.is_empty() {
        return collapse_blank_lines(&upper);
    }
    statements.join(";\n\n")
}

/// `true` when formatting would change the text, so the toolbar can disable it.
pub fn would_change(sql: &str, engine: Engine) -> bool {
    !sql.trim().is_empty() && format_sql(sql, engine) != sql
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

/// Upper-cases keywords while copying every other byte through untouched.
fn upper_keywords(sql: &str) -> String {
    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\'' | b'"' => {
                let end = skip_quoted(bytes, index, bytes[index]);
                out.push_str(&sql[index..end]);
                index = end;
            }
            b'-' if bytes.get(index + 1) == Some(&b'-') => {
                let end = sql[index..]
                    .find('\n')
                    .map_or(bytes.len(), |offset| index + offset);
                out.push_str(&sql[index..end]);
                index = end;
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                let end = sql[index + 2..]
                    .find("*/")
                    .map_or(bytes.len(), |offset| index + 2 + offset + 2);
                out.push_str(&sql[index..end]);
                index = end;
            }
            b'$' => {
                if let Some(end) = skip_dollar_quote(sql, index) {
                    out.push_str(&sql[index..end]);
                    index = end;
                } else {
                    out.push('$');
                    index += 1;
                }
            }
            byte if is_word_byte(byte) => {
                let start = index;
                while index < bytes.len() && is_word_byte(bytes[index]) {
                    index += 1;
                }
                let word = &sql[start..index];
                let upper = word.to_ascii_uppercase();
                if KEYWORDS.contains(&upper.as_str()) {
                    out.push_str(&upper);
                } else {
                    out.push_str(word);
                }
            }
            byte => {
                out.push(byte as char);
                index += 1;
            }
        }
    }
    out
}

fn skip_quoted(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b'\\' && quote == b'\'' {
            index = (index + 2).min(bytes.len());
        } else if bytes[index] == quote {
            if bytes.get(index + 1) == Some(&quote) {
                index += 2;
            } else {
                return index + 1;
            }
        } else {
            index += 1;
        }
    }
    bytes.len()
}

/// The end of a `$tag$ … $tag$` body, when one starts at `start`.
fn skip_dollar_quote(sql: &str, start: usize) -> Option<usize> {
    let bytes = sql.as_bytes();
    let mut end = start + 1;
    if bytes
        .get(end)
        .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
    {
        end += 1;
        while bytes
            .get(end)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            end += 1;
        }
    }
    if bytes.get(end) != Some(&b'$') {
        return None;
    }
    let tag = &sql[start..=end];
    sql[end + 1..]
        .find(tag)
        .map(|close| end + 1 + close + tag.len())
}

/// Strips trailing spaces per line and blank lines at both ends.
fn tidy_lines(text: &str) -> String {
    text.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn collapse_blank_lines(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut blank = false;
    for line in text.lines().map(str::trim_end) {
        if line.trim().is_empty() {
            if out.is_empty() || blank {
                continue;
            }
            blank = true;
            out.push("");
        } else {
            blank = false;
            out.push(line);
        }
    }
    out.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::{format_sql, would_change};
    use cellar_core::driver::Engine;

    #[test]
    fn keywords_are_upper_cased_outside_literals_and_comments() {
        let sql = "select 'select ' || \"from\" from t -- select\nwhere a = 'from'";
        let formatted = format_sql(sql, Engine::Postgres);
        assert_eq!(
            formatted,
            "SELECT 'select ' || \"from\" FROM t -- select\nWHERE a = 'from'"
        );
    }

    #[test]
    fn statements_are_separated_by_a_blank_line_and_trailing_spaces_dropped() {
        let sql = "select 1;   \n\n\nselect 2   ";
        assert_eq!(format_sql(sql, Engine::Sqlite), "SELECT 1;\n\nSELECT 2");
        assert!(!would_change(
            &format_sql(sql, Engine::Sqlite),
            Engine::Sqlite
        ));
        assert!(would_change(sql, Engine::Sqlite));
    }

    #[test]
    fn dollar_quoted_bodies_and_block_comments_are_left_alone() {
        let sql =
            "create function f() returns int as $body$ select 1 $body$ language sql /* select */";
        let formatted = format_sql(sql, Engine::Postgres);
        assert!(formatted.contains("$body$ select 1 $body$"));
        assert!(formatted.contains("/* select */"));
        assert!(formatted.starts_with("CREATE FUNCTION"));
    }

    #[test]
    fn blank_sql_stays_blank() {
        assert_eq!(format_sql("   \n\n", Engine::MySql), "");
        assert!(!would_change("   ", Engine::MySql));
    }
}
