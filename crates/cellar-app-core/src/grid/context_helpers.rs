//! Pure decisions behind the grid's header, cell, and row context menus.

use cellar_core::value::CellValue;

/// Whether a column type is an engine-native GUID, so the cell menu offers a
/// "generate new GUID" action.
pub fn is_guid_type(data_type: &str) -> bool {
    matches!(
        data_type
            .split(['(', '['])
            .next()
            .unwrap_or(data_type)
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "uuid" | "guid" | "uniqueidentifier"
    )
}

/// Rebuilds a typed cell from a pending string so JSON and SQL exports keep the
/// original value's type instead of quoting every edit as text.
pub fn pending_cell_value(
    data_type: &str,
    original: &CellValue,
    pending: Option<String>,
) -> CellValue {
    let Some(text) = pending else {
        return CellValue::Null;
    };
    let parsed = match original {
        CellValue::Bool(_) => text.parse::<bool>().ok().map(CellValue::Bool),
        CellValue::Int(_) => text.parse::<i64>().ok().map(CellValue::Int),
        CellValue::Float(_) => text.parse::<f64>().ok().map(CellValue::Float),
        CellValue::Numeric(_) => Some(CellValue::Numeric(text.clone())),
        CellValue::Uuid(_) => uuid::Uuid::parse_str(&text).ok().map(CellValue::Uuid),
        CellValue::Json(_) => serde_json::from_str(&text).ok().map(CellValue::Json),
        CellValue::Null => typed_from_data_type(data_type, &text),
        _ => None,
    };
    parsed.unwrap_or(CellValue::Text(text))
}

/// Best-effort typed value for an edit whose previous value was NULL.
pub fn typed_from_data_type(data_type: &str, text: &str) -> Option<CellValue> {
    let kind = data_type.to_ascii_lowercase();
    if kind.contains("bool") {
        text.parse::<bool>().ok().map(CellValue::Bool)
    } else if ["int", "serial", "oid"]
        .iter()
        .any(|needle| kind.contains(needle))
        && !kind.contains("interval")
    {
        text.parse::<i64>().ok().map(CellValue::Int)
    } else if ["float", "double", "real"]
        .iter()
        .any(|needle| kind.contains(needle))
    {
        text.parse::<f64>().ok().map(CellValue::Float)
    } else if ["numeric", "decimal"]
        .iter()
        .any(|needle| kind.contains(needle))
    {
        Some(CellValue::Numeric(text.to_owned()))
    } else if kind.contains("uuid") {
        uuid::Uuid::parse_str(text).ok().map(CellValue::Uuid)
    } else if kind.contains("json") {
        serde_json::from_str(text).ok().map(CellValue::Json)
    } else {
        None
    }
}

/// "row" or "N rows", as used by the row menu labels.
pub fn rows_label(count: usize) -> String {
    if count > 1 {
        format!("{count} rows")
    } else {
        "row".to_owned()
    }
}

/// The row menu's delete entry, which also unmarks and cancels inserts.
///
/// Every selected row already marked for delete turns the entry into an
/// unmark, so a mixed selection never silently un-deletes rows.
pub fn row_delete_label(selected: &[usize], deleted: &[usize], inserted: &[usize]) -> String {
    let is_deleted = |row: &usize| deleted.contains(row);
    if selected.len() > 1 {
        if !selected.is_empty() && selected.iter().all(is_deleted) {
            format!("Unmark {} rows for delete", selected.len())
        } else {
            format!("Delete {} rows", selected.len())
        }
    } else {
        match selected.first() {
            Some(row) if is_deleted(row) => "Unmark row for delete".to_owned(),
            Some(row) if inserted.contains(row) => "Cancel insert".to_owned(),
            _ => "Delete row".to_owned(),
        }
    }
}

/// The copy entries the row menu offers: `(label, format)`.
pub fn row_copy_labels(count: usize) -> Vec<String> {
    let rows = rows_label(count);
    ["CSV", "TSV", "JSON", "SQL INSERT"]
        .into_iter()
        .map(|format| format!("Copy {rows} as {format}"))
        .collect()
}

/// The copy entries offered when the grid is read-only: `(label, format)`.
pub fn read_only_copy_labels() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Copy all rows as CSV", "csv"),
        ("Copy all rows as JSON", "json"),
        ("Copy all rows as SQL INSERT", "sql"),
    ]
}

/// Clamps a clipboard block's anchored cells to the loaded result, in paste
/// order. Values past the last row or column are dropped rather than clipped.
pub fn paste_targets(
    start: (usize, usize),
    rows: Vec<Vec<(usize, String)>>,
    row_count: usize,
    column_count: usize,
) -> Vec<(usize, usize, String)> {
    let mut targets = Vec::new();
    for (row_offset, values) in rows.into_iter().enumerate() {
        let row = start.0.saturating_add(row_offset);
        if row >= row_count {
            break;
        }
        for (column_offset, value) in values {
            let column = start.1.saturating_add(column_offset);
            if column >= column_count {
                continue;
            }
            targets.push((row, column, value));
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use cellar_core::value::CellValue;

    use super::{
        is_guid_type, paste_targets, pending_cell_value, read_only_copy_labels, row_copy_labels,
        row_delete_label, rows_label, typed_from_data_type,
    };

    #[test]
    fn guid_types_match_the_classic_grid() {
        assert!(is_guid_type("uuid"));
        assert!(is_guid_type("GUID"));
        assert!(is_guid_type("uniqueidentifier"));
        assert!(is_guid_type("uniqueidentifier(36)"));
        assert!(!is_guid_type("text"));
    }

    #[test]
    fn pending_edits_keep_the_original_column_type() {
        assert_eq!(
            pending_cell_value("int4", &CellValue::Int(1), Some("7".into())),
            CellValue::Int(7)
        );
        assert_eq!(
            pending_cell_value("bool", &CellValue::Bool(true), Some("false".into())),
            CellValue::Bool(false)
        );
        assert_eq!(
            pending_cell_value(
                "text",
                &CellValue::Text("a".into()),
                Some("notanint".into())
            ),
            CellValue::Text("notanint".into())
        );
        assert_eq!(
            pending_cell_value(
                "numeric",
                &CellValue::Numeric("1".into()),
                Some("2.5".into())
            ),
            CellValue::Numeric("2.5".into())
        );
        assert_eq!(
            pending_cell_value("jsonb", &CellValue::Null, Some("{\"a\":1}".into())),
            CellValue::Json(serde_json::json!({ "a": 1 }))
        );
        assert_eq!(
            pending_cell_value("text", &CellValue::Text("a".into()), None),
            CellValue::Null
        );
        assert_eq!(typed_from_data_type("interval", "5"), None);
        assert_eq!(typed_from_data_type("int8", "5"), Some(CellValue::Int(5)));
        assert_eq!(
            typed_from_data_type("double precision", "1.5"),
            Some(CellValue::Float(1.5))
        );
        assert_eq!(
            typed_from_data_type("decimal(10,2)", "1.25"),
            Some(CellValue::Numeric("1.25".into()))
        );
        assert_eq!(typed_from_data_type("text", "5"), None);
    }

    #[test]
    fn row_menu_labels_track_the_selection_and_pending_deletes() {
        assert_eq!(rows_label(1), "row");
        assert_eq!(rows_label(3), "3 rows");
        assert_eq!(row_delete_label(&[4], &[], &[]), "Delete row");
        assert_eq!(row_delete_label(&[4], &[4], &[]), "Unmark row for delete");
        assert_eq!(row_delete_label(&[4], &[], &[4]), "Cancel insert");
        assert_eq!(row_delete_label(&[1, 2], &[2], &[]), "Delete 2 rows");
        assert_eq!(
            row_delete_label(&[1, 2], &[1, 2], &[]),
            "Unmark 2 rows for delete"
        );
        assert_eq!(
            row_copy_labels(2),
            vec![
                "Copy 2 rows as CSV".to_owned(),
                "Copy 2 rows as TSV".to_owned(),
                "Copy 2 rows as JSON".to_owned(),
                "Copy 2 rows as SQL INSERT".to_owned(),
            ]
        );
        assert_eq!(read_only_copy_labels().len(), 3);
    }

    #[test]
    fn paste_targets_stop_at_the_loaded_bounds() {
        let rows = vec![
            vec![(0, "a".to_owned()), (1, "b".to_owned())],
            vec![(0, "c".to_owned()), (1, "d".to_owned())],
        ];
        assert_eq!(
            paste_targets((1, 1), rows.clone(), 5, 5),
            vec![
                (1, 1, "a".to_owned()),
                (1, 2, "b".to_owned()),
                (2, 1, "c".to_owned()),
                (2, 2, "d".to_owned()),
            ]
        );
        assert_eq!(
            paste_targets((0, 0), rows, 1, 2),
            vec![(0, 0, "a".to_owned()), (0, 1, "b".to_owned())]
        );
    }
}
