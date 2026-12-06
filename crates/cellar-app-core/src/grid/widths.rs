//! Column widths: fitting a column to its content and keeping widths the user
//! chose.
use std::collections::HashSet;

use cellar_core::query::QueryResult;
use cellar_core::value::{ColumnMeta, Row};

use super::row_format::cell_edit_text;

/// Columns fit their content, but stay inside bounds that keep headers legible
/// and stop a single wide `text` value from swallowing the viewport.
pub const MIN_COLUMN_WIDTH: f32 = 64.;
pub const MAX_COLUMN_WIDTH: f32 = 600.;
/// Values considered when fitting a column: enough to settle on a width without
/// walking a whole page of rows on every reload.
const AUTOFIT_SAMPLE_ROWS: usize = 200;

/// Width that fits a header, its type, and the longest sampled value.
pub fn auto_fit_width(
    name: &str,
    data_type: &str,
    value_lengths: impl Iterator<Item = usize>,
) -> f32 {
    let header = (name.chars().count() + data_type.chars().count()) as f32 * 7.8 + 58.;
    value_lengths
        .map(|length| length as f32 * 7.8 + 32.)
        .fold(header, f32::max)
        .clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH)
}

/// Starting widths for a fresh grid: each column fits its header, type, and the
/// longest of the first [`AUTOFIT_SAMPLE_ROWS`] loaded values.
pub fn content_column_widths(result: &QueryResult) -> Vec<f32> {
    fitted_column_widths(&result.columns, &result.rows)
}

/// The same fit for a grid that keeps its columns and rows apart from the
/// `QueryResult` it renders into exports.
///
/// This is the exact GPUI `content_column_widths` rule: the header box
/// (`name + type + icon + padding`) and the longest of the first
/// [`AUTOFIT_SAMPLE_ROWS`] values, between [`MIN_COLUMN_WIDTH`] and
/// [`MAX_COLUMN_WIDTH`]. A 36-character UUID lands near 313pt and a wide JSON
/// document near 500pt, so neither is squished on load.
pub fn fitted_column_widths(columns: &[ColumnMeta], rows: &[Row]) -> Vec<f32> {
    columns
        .iter()
        .enumerate()
        .map(|(index, meta)| {
            let lengths = rows
                .iter()
                .take(AUTOFIT_SAMPLE_ROWS)
                .filter_map(|row| row.get(index))
                .map(|value| cell_edit_text(value).chars().count());
            auto_fit_width(&meta.name, &meta.data_type, lengths)
        })
        .collect()
}

/// Lengths, in characters, of the sampled values of `column`.
pub fn sampled_value_lengths(
    result: &QueryResult,
    column: usize,
) -> impl Iterator<Item = usize> + '_ {
    result
        .rows
        .iter()
        .take(AUTOFIT_SAMPLE_ROWS)
        .filter_map(move |row| row.get(column))
        .map(|value| cell_edit_text(value).chars().count())
}

/// Width that fits one column to its sampled content, or `None` when the
/// column does not exist.
pub fn fit_column_width(result: &QueryResult, column: usize) -> Option<f32> {
    let meta = result.columns.get(column)?;
    Some(auto_fit_width(
        &meta.name,
        &meta.data_type,
        sampled_value_lengths(result, column),
    ))
}

/// Keeps untouched columns sized to their content as pages arrive. Columns in
/// `user_set` keep the width the user chose. Returns whether anything changed.
pub fn refit_automatic_columns(
    result: &QueryResult,
    widths: &mut [f32],
    user_set: &HashSet<usize>,
) -> bool {
    if result.columns.is_empty() || user_set.len() >= widths.len() {
        return false;
    }
    let mut changed = false;
    for index in 0..result.columns.len().min(widths.len()) {
        if user_set.contains(&index) {
            continue;
        }
        if let Some(width) = fit_column_width(result, index) {
            if widths[index] != width {
                widths[index] = width;
                changed = true;
            }
        }
    }
    changed
}

/// Width after dragging a column edge from `start_x` to `cursor_x`.
pub fn resized_width(start_width: f32, start_x: f32, cursor_x: f32) -> f32 {
    (start_width + cursor_x - start_x).clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH)
}

#[cfg(test)]
mod tests {
    use cellar_core::{
        query::{NoticeCapture, QueryResult},
        value::{CellValue, ColumnMeta},
    };

    use super::{auto_fit_width, content_column_widths, fitted_column_widths, AUTOFIT_SAMPLE_ROWS};

    fn column(name: &str, data_type: &str) -> ColumnMeta {
        ColumnMeta {
            name: name.into(),
            data_type: data_type.into(),
            nullable: true,
        }
    }

    fn result_fixture(rows: Vec<Vec<CellValue>>) -> QueryResult {
        QueryResult {
            columns: vec![
                column("mssite", "nvarchar(64)"),
                column("Email", "nvarchar(128)"),
            ],
            rows,
            notices: Vec::new(),
            notice_capture: NoticeCapture::unsupported("test"),
            rows_affected: None,
            duration_ms: 0,
            truncated: false,
            total_rows: None,
        }
    }

    #[test]
    fn autofit_covers_headers_and_values_with_safe_bounds() {
        assert!(auto_fit_width("customer_id", "uuid", [3].into_iter()) > 150.);
        assert_eq!(auto_fit_width("x", "text", [1_000].into_iter()), 600.);
        assert!(auto_fit_width("x", "text", [].into_iter()) >= 64.);
    }

    #[test]
    fn content_widths_fit_the_longest_value_in_each_column() {
        let uuid = "2f0c0fc6-9a7c-4f3b-9d10-6d0a1f3e8b21";
        let result = result_fixture(vec![
            vec![
                CellValue::Text(uuid.into()),
                CellValue::Text("jack@epiczone.me".into()),
            ],
            vec![CellValue::Null, CellValue::Null],
        ]);
        let widths = content_column_widths(&result);
        assert_eq!(
            widths[0],
            auto_fit_width("mssite", "nvarchar(64)", [uuid.len()].into_iter())
        );
        assert!(widths[0] > widths[1]);
        assert!(widths[1] >= 64.);
    }

    #[test]
    fn content_widths_stop_at_the_cap_for_very_long_values() {
        let result = result_fixture(vec![vec![
            CellValue::Text("x".repeat(4_000)),
            CellValue::Text("a@b.c".into()),
        ]]);
        assert_eq!(content_column_widths(&result)[0], 600.);
    }

    #[test]
    fn uuid_and_json_columns_fit_their_full_values_on_load() {
        // The side-by-side shape: a 36-character UUID key set and a wide JSON
        // document, both of which were squished to ~110pt before the grid
        // fitted them the way GPUI does.
        let uuid = "41b6fb5f-905e-478f-b25f-01c73d890a07";
        assert_eq!(uuid.chars().count(), 36);
        let json = r#"{"site":"epiczone","tier":"gold","flags":["beta","eu-west"]}"#;
        let columns = vec![
            column("Id", "guid"),
            column("ExperienceId", "guid"),
            column("TenantId", "guid"),
            column("JsonData", "nvarchar"),
        ];
        let rows = vec![vec![
            CellValue::Text(uuid.into()),
            CellValue::Text(uuid.into()),
            CellValue::Text(uuid.into()),
            CellValue::Text(json.into()),
        ]];
        let widths = fitted_column_widths(&columns, &rows);
        assert!(
            widths[0] >= 240.,
            "a 36-char UUID must auto-fit past 240pt, got {}",
            widths[0]
        );
        assert!(widths[1] >= 240.);
        assert!(widths[2] >= 240.);
        assert!(
            widths[3] >= 320.,
            "a wide JSON column must auto-fit past 320pt, got {}",
            widths[3]
        );
        // Still inside GPUI's bounds, and the JSON column is the widest.
        assert!(widths.iter().all(|width| (64.0..=600.0).contains(width)));
        assert_eq!(widths[3], widths.iter().copied().fold(0.0, f32::max));
        // The retained-grid entry point and the result entry point agree.
        let result = QueryResult {
            columns: columns.clone(),
            rows: rows.clone(),
            ..result_fixture(Vec::new())
        };
        assert_eq!(content_column_widths(&result), widths);
    }

    #[test]
    fn content_widths_sample_at_most_two_hundred_rows() {
        let columns = vec![column("id", "int")];
        let rows = (0..AUTOFIT_SAMPLE_ROWS + 50)
            .map(|index| vec![CellValue::Text("x".repeat(index % 3))])
            .collect::<Vec<_>>();
        // A long value past the sample boundary does not widen the column.
        let mut rows = rows;
        rows[AUTOFIT_SAMPLE_ROWS + 5] = vec![CellValue::Text("y".repeat(400))];
        let widths = fitted_column_widths(&columns, &rows);
        assert_eq!(
            widths[0],
            auto_fit_width(
                "id",
                "int",
                [0, 1, 2].into_iter().cycle().take(AUTOFIT_SAMPLE_ROWS)
            )
        );
        assert!(widths[0] < 100.);
    }

    #[test]
    fn refit_keeps_user_widths_and_resize_clamps() {
        let result = result_fixture(vec![vec![
            CellValue::Text("x".repeat(40)),
            CellValue::Text("a@b.c".into()),
        ]]);
        let mut widths = vec![10., 99.];
        let user_set = [1].into_iter().collect();
        assert!(super::refit_automatic_columns(
            &result,
            &mut widths,
            &user_set
        ));
        assert_eq!(widths[1], 99.);
        assert_eq!(Some(widths[0]), super::fit_column_width(&result, 0));
        assert_eq!(super::resized_width(100., 10., 5_000.), 600.);
        assert_eq!(super::resized_width(100., 10., -5_000.), 64.);
    }
}
