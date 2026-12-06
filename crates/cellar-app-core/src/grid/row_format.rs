//! Cell text formatting and per-cell presentation decisions for grid rows.

use cellar_core::value::CellValue;

use super::ColorToken;

/// Collapses line breaks so a cell always renders on one line.
pub fn inline_text(text: &str) -> String {
    if !text.contains(['\n', '\r']) {
        return text.to_owned();
    }
    let mut inline = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                // A CRLF pair is one line break.
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                inline.push('⏎');
            }
            '\n' => inline.push('⏎'),
            ch => inline.push(ch),
        }
    }
    inline
}

/// Display text for a cell, with `null_display` standing in for NULL.
pub fn cell_text(value: &CellValue, null_display: &str) -> String {
    match value {
        CellValue::Null => null_display.into(),
        CellValue::Bool(value) => value.to_string(),
        CellValue::Int(value) => value.to_string(),
        CellValue::Float(value) => value.to_string(),
        CellValue::Numeric(value) | CellValue::Text(value) => value.clone(),
        CellValue::Bytes(value) => format!("<{} bytes>", value.len()),
        CellValue::Json(value) => value.to_string(),
        CellValue::Uuid(value) => value.to_string(),
        CellValue::Date(value) => value.to_string(),
        CellValue::Time(value) => value.to_string(),
        CellValue::Timestamp(value) => value.to_string(),
        CellValue::TimestampTz(value) => value.to_rfc3339(),
    }
}

/// Text placed in a cell editor: NULL is empty and bytes are `\x` hex.
pub fn cell_edit_text(value: &CellValue) -> String {
    match value {
        CellValue::Null => String::new(),
        CellValue::Bytes(value) => {
            let mut text = String::from("\\x");
            for byte in value {
                text.push_str(&format!("{byte:02x}"));
            }
            text
        }
        value => cell_text(value, "NULL"),
    }
}

/// Row background, honouring the "stripe rows" grid preference.
pub fn row_background(stripe_rows: bool, row: usize) -> ColorToken {
    if !stripe_rows || row.is_multiple_of(2) {
        ColorToken::Panel
    } else {
        ColorToken::PanelMuted
    }
}

/// The glyph and tint a column header uses for its engine-native type. Shared
/// with the schema tree, which lists columns under a table.
pub fn column_type_icon(
    data_type: &str,
    primary_key: bool,
    foreign_key: bool,
) -> (&'static str, ColorToken) {
    if primary_key {
        return ("icons/type-key.svg", ColorToken::Warn);
    }
    if foreign_key {
        return ("icons/type-link.svg", ColorToken::Accent);
    }
    let data_type = data_type.to_ascii_lowercase();
    let icon = if [
        "int",
        "serial",
        "numeric",
        "decimal",
        "real",
        "double",
        "float",
        "money",
        "uuid",
        "uniqueidentifier",
        "guid",
    ]
    .iter()
    .any(|kind| data_type.contains(kind))
    {
        "icons/type-hash.svg"
    } else if ["date", "time"].iter().any(|kind| data_type.contains(kind)) {
        "icons/type-calendar.svg"
    } else if data_type.contains("bool")
        || data_type == "bit"
        || data_type == "bitn"
        || data_type.starts_with("bit(")
    {
        "icons/type-bool.svg"
    } else if ["json", "object", "array", "map"]
        .iter()
        .any(|kind| data_type.contains(kind))
    {
        "icons/type-json.svg"
    } else {
        "icons/type-text.svg"
    };
    (icon, ColorToken::FgMuted)
}

/// Inputs that decide how a single data cell looks.
#[derive(Clone, Copy, Debug, Default)]
pub struct CellState {
    pub selected: bool,
    /// A staged edit exists for this cell.
    pub pending: bool,
    pub inserted: bool,
    pub deleted: bool,
    pub is_null: bool,
}

/// Background for a data cell; `row_background` is the stripe colour.
pub fn cell_background(state: CellState, row_background: ColorToken) -> ColorToken {
    if state.deleted {
        ColorToken::DeleteSoft
    } else if state.inserted {
        ColorToken::InsertSoft
    } else if state.pending {
        ColorToken::UpdateSoft
    } else if state.selected {
        ColorToken::AccentSoft
    } else {
        row_background
    }
}

/// Foreground for a data cell.
pub fn cell_foreground(state: CellState) -> ColorToken {
    if state.deleted {
        ColorToken::Prod
    } else if state.is_null {
        ColorToken::FgMuted
    } else {
        ColorToken::FgSecondary
    }
}

/// Display text and NULL-ness for a cell, preferring a staged edit
/// (`Some(None)` stages NULL) over the loaded value.
pub fn displayed_cell(
    value: Option<&CellValue>,
    pending: Option<Option<String>>,
    null_display: &str,
) -> (String, bool) {
    let (text, is_null) = match pending {
        Some(Some(value)) => (value, false),
        Some(None) => (null_display.to_owned(), true),
        None => (
            value
                .map(|value| cell_text(value, null_display))
                .unwrap_or_else(|| null_display.to_owned()),
            value.is_none_or(CellValue::is_null),
        ),
    };
    (inline_text(&text), is_null)
}

#[cfg(test)]
mod tests {
    use cellar_core::value::CellValue;

    use super::{
        cell_background, cell_edit_text, cell_foreground, cell_text, column_type_icon,
        displayed_cell, inline_text, row_background, CellState,
    };
    use crate::grid::ColorToken;

    #[test]
    fn grid_display_preferences_control_nulls_and_stripes() {
        assert_eq!(cell_text(&CellValue::Null, "∅"), "∅");
        assert_eq!(row_background(false, 1), ColorToken::Panel);
        assert_eq!(row_background(true, 1), ColorToken::PanelMuted);
    }

    #[test]
    fn inline_text_keeps_cells_on_one_line() {
        assert_eq!(inline_text("plain"), "plain");
        assert_eq!(inline_text("a\nb\nc"), "a⏎b⏎c");
        assert_eq!(inline_text("a\r\nb\rc"), "a⏎b⏎c");
    }

    #[test]
    fn grid_header_uses_canonical_type_icons() {
        assert_eq!(
            column_type_icon("text", true, false).0,
            "icons/type-key.svg"
        );
        assert_eq!(
            column_type_icon("text", false, true).0,
            "icons/type-link.svg"
        );
        assert_eq!(
            column_type_icon("bigint", false, false).0,
            "icons/type-hash.svg"
        );
        assert_eq!(
            column_type_icon("timestamp", false, false).0,
            "icons/type-calendar.svg"
        );
        assert_eq!(
            column_type_icon("jsonb", false, false).0,
            "icons/type-json.svg"
        );
    }

    #[test]
    fn cell_state_drives_colours_and_text() {
        let deleted = CellState {
            deleted: true,
            pending: true,
            ..CellState::default()
        };
        assert_eq!(
            cell_background(deleted, ColorToken::Panel),
            ColorToken::DeleteSoft
        );
        assert_eq!(cell_foreground(deleted), ColorToken::Prod);
        assert_eq!(
            displayed_cell(Some(&CellValue::Int(4)), Some(None), "NULL"),
            ("NULL".into(), true)
        );
        assert_eq!(
            displayed_cell(Some(&CellValue::Text("a\nb".into())), None, "NULL"),
            ("a⏎b".into(), false)
        );
        assert_eq!(cell_edit_text(&CellValue::Bytes(vec![1, 255])), "\\x01ff");
    }
}
