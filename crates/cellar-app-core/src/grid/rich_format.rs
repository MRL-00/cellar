//! Rich cell summaries: JSON, Postgres arrays, bytea, and geometry values get
//! a compact inline summary plus an expandable detail view. This module
//! decides what to show; front ends decide how to draw it.

use cellar_core::{query::QueryResult, value::CellValue};

use super::json::{highlight_json, HighlightedJson, JsonLayout};

/// Grid cells clip at `MAX_COLUMN_WIDTH`, so a few hundred bytes always fills
/// the visible width without laying out whole documents per row.
pub const INLINE_JSON_LIMIT: usize = 512;
/// Upper bound for the expanded viewer; Copy still yields the full value.
pub const EXPANDED_JSON_LIMIT: usize = 64 * 1024;
/// Array elements shown inline before a `+N` overflow badge.
pub const INLINE_ARRAY_CHIPS: usize = 8;
/// Leading bytes shown inline for a bytea value.
pub const INLINE_BYTES: usize = 8;

/// What a rich cell renders inline and when expanded.
#[derive(Clone, Debug, PartialEq)]
pub enum RichCell {
    /// A JSON document. Highlighting happens lazily via [`inline_json`] and
    /// [`expanded_json`] so painting a cell never deep-clones the value.
    Json,
    /// A bytea value: `\x` head, a size badge, the full hex text, and a dump.
    Bytes {
        head: String,
        size: String,
        raw: String,
    },
    /// A Postgres array literal split into elements.
    Array { values: Vec<String>, raw: String },
    /// A PostGIS value summarised by its geometry kind.
    Geometry { label: String, raw: String },
}

/// The popover header for a cell: `column · type`, lower-cased.
pub fn rich_cell_title(result: &QueryResult, column: usize) -> String {
    result
        .columns
        .get(column)
        .map(|column| format!("{} · {}", column.name, column.data_type).to_lowercase())
        .unwrap_or_default()
}

/// Classifies a cell, or `None` when it renders as plain text.
pub fn classify_rich_cell(result: &QueryResult, row: usize, column: usize) -> Option<RichCell> {
    let data_type = result
        .columns
        .get(column)
        .map(|column| column.data_type.to_ascii_lowercase())
        .unwrap_or_default();
    match result.rows.get(row)?.get(column)? {
        CellValue::Json(_) => Some(RichCell::Json),
        CellValue::Bytes(bytes) => {
            let head = bytes
                .iter()
                .take(INLINE_BYTES)
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let ellipsis = if bytes.len() > INLINE_BYTES {
                "…"
            } else {
                ""
            };
            Some(RichCell::Bytes {
                head: format!("\\x{head}{ellipsis}"),
                size: format_byte_size(bytes.len()),
                raw: format!(
                    "\\x{}",
                    bytes
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect::<String>()
                ),
            })
        }
        CellValue::Text(text) if is_array_type(&data_type) => Some(RichCell::Array {
            values: parse_pg_array(text),
            raw: text.clone(),
        }),
        CellValue::Text(text) if is_geometry_type(&data_type) => Some(RichCell::Geometry {
            label: geometry_label(text),
            raw: text.clone(),
        }),
        _ => None,
    }
}

/// The JSON value at a cell, if it is one.
pub fn json_cell(result: &QueryResult, row: usize, column: usize) -> Option<&serde_json::Value> {
    match result.rows.get(row)?.get(column)? {
        CellValue::Json(value) => Some(value),
        _ => None,
    }
}

/// Single-line highlighted JSON for a grid cell.
pub fn inline_json(value: &serde_json::Value) -> HighlightedJson {
    highlight_json(value, JsonLayout::Inline, INLINE_JSON_LIMIT)
}

/// Pretty highlighted JSON for the expanded viewer.
pub fn expanded_json(value: &serde_json::Value) -> HighlightedJson {
    highlight_json(value, JsonLayout::Pretty, EXPANDED_JSON_LIMIT)
}

/// Text the expanded viewer's Copy button writes: the full JSON document or
/// the raw value for other rich kinds.
pub fn rich_copy_text(result: &QueryResult, row: usize, column: usize) -> String {
    match classify_rich_cell(result, row, column) {
        Some(RichCell::Json) => json_cell(result, row, column)
            .map(ToString::to_string)
            .unwrap_or_default(),
        Some(RichCell::Bytes { raw, .. })
        | Some(RichCell::Array { raw, .. })
        | Some(RichCell::Geometry { raw, .. }) => raw,
        None => String::new(),
    }
}

/// Inline text for an empty array: `{}` renders as `{ }`, anything else raw.
pub fn empty_array_label(raw: &str) -> String {
    if raw.trim() == "{}" {
        "{ }".to_owned()
    } else {
        raw.to_owned()
    }
}

/// Number of array elements hidden behind the `+N` badge.
pub fn array_overflow(values: &[String]) -> usize {
    values.len().saturating_sub(INLINE_ARRAY_CHIPS)
}

pub fn is_array_type(data_type: &str) -> bool {
    data_type.ends_with("[]")
        || data_type.ends_with(" array")
        || data_type.starts_with('_') && data_type.len() > 1
}

pub fn parse_pg_array(literal: &str) -> Vec<String> {
    let Some(inner) = literal
        .trim()
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
    else {
        return Vec::new();
    };
    if inner.is_empty() {
        return Vec::new();
    }
    let mut values = Vec::new();
    let (mut current, mut depth, mut quoted, mut escaped) = (String::new(), 0usize, false, false);
    for character in inner.chars() {
        if escaped {
            current.push(character);
            escaped = false;
        } else if quoted && character == '\\' {
            escaped = true;
        } else if character == '"' {
            quoted = !quoted;
        } else if !quoted && character == '{' {
            depth += 1;
            current.push(character);
        } else if !quoted && character == '}' {
            depth = depth.saturating_sub(1);
            current.push(character);
        } else if !quoted && depth == 0 && character == ',' {
            values.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(character);
        }
    }
    values.push(current.trim().to_owned());
    values
}

pub fn format_byte_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024. * 1024.))
    } else {
        format!("{:.1} GB", bytes as f64 / (1024. * 1024. * 1024.))
    }
}

pub fn hex_dump(bytes: &[u8]) -> Vec<String> {
    bytes
        .iter()
        .take(256)
        .collect::<Vec<_>>()
        .chunks(16)
        .enumerate()
        .map(|(row, chunk)| {
            let hex = chunk
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join(" ");
            let ascii = chunk
                .iter()
                .map(|byte| {
                    if byte.is_ascii_graphic() {
                        char::from(**byte)
                    } else {
                        '.'
                    }
                })
                .collect::<String>();
            format!("{:08x}  {:47}  {ascii}", row * 16, hex)
        })
        .collect()
}

pub fn is_geometry_type(data_type: &str) -> bool {
    data_type.starts_with("geometry") || data_type.starts_with("geography")
}

pub fn geometry_label(value: &str) -> String {
    value
        .trim()
        .strip_prefix("SRID=")
        .and_then(|value| value.split_once(';').map(|(_, geometry)| geometry))
        .unwrap_or(value.trim())
        .chars()
        .take_while(|character| character.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::{format_byte_size, geometry_label, hex_dump, parse_pg_array};

    #[test]
    fn rich_grid_summaries_and_expansions_match_the_classic_renderers() {
        assert_eq!(
            parse_pg_array(r#"{1,"b,c",{2,3},NULL}"#),
            ["1", "b,c", "{2,3}", "NULL"]
        );
        assert_eq!(format_byte_size(1536), "1.5 KB");
        assert_eq!(geometry_label("SRID=4326;POINT(1 2)"), "POINT");
        assert_eq!(
            hex_dump(b"Cellar")[0],
            "00000000  43 65 6c 6c 61 72                                Cellar"
        );
    }

    #[test]
    fn classifies_rich_cells_by_type() {
        use cellar_core::{
            query::{NoticeCapture, QueryResult},
            value::{CellValue, ColumnMeta},
        };
        let column = |name: &str, data_type: &str| ColumnMeta {
            name: name.into(),
            data_type: data_type.into(),
            nullable: true,
        };
        let result = QueryResult {
            columns: vec![
                column("b", "bytea"),
                column("tags", "text[]"),
                column("g", "geometry"),
            ],
            rows: vec![vec![
                CellValue::Bytes(vec![0xab; 10]),
                CellValue::Text("{a,b}".into()),
                CellValue::Text("SRID=4326;POINT(1 2)".into()),
            ]],
            notices: Vec::new(),
            notice_capture: NoticeCapture::unsupported("test"),
            rows_affected: None,
            duration_ms: 0,
            truncated: false,
            total_rows: None,
        };
        let Some(super::RichCell::Bytes { head, size, raw }) =
            super::classify_rich_cell(&result, 0, 0)
        else {
            panic!("expected bytes");
        };
        assert_eq!(head, "\\xabababababababab…");
        assert_eq!(size, "10 B");
        assert_eq!(raw.len(), 22);
        assert_eq!(
            super::classify_rich_cell(&result, 0, 1),
            Some(super::RichCell::Array {
                values: vec!["a".into(), "b".into()],
                raw: "{a,b}".into()
            })
        );
        assert_eq!(super::rich_copy_text(&result, 0, 2), "SRID=4326;POINT(1 2)");
        assert_eq!(super::rich_cell_title(&result, 1), "tags · text[]");
        assert_eq!(super::empty_array_label("{}"), "{ }");
    }
}
