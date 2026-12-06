//! Column widths: the GPUI 1.0.14 fit-to-content sizing, kept off the frame.
//!
//! A fresh grid fits every column to its header and the longest of the first
//! [`AUTOFIT_SAMPLE_ROWS`] loaded values, so identifiers are never chopped and a
//! single wide `nvarchar` cannot swallow the viewport. A width the user dragged
//! or auto-fit lives in the retained table state and always wins; the content
//! widths are cached per grid, keyed by a cheap signature of the loaded page, so
//! painting a frame never re-measures a page.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use cellar_app_core::grid::row_format::cell_edit_text;
use cellar_app_core::grid::widths::{MAX_COLUMN_WIDTH, MIN_COLUMN_WIDTH, auto_fit_width};
use cellar_core::value::CellValue;

use crate::state::workspace_ui::TableGridState;

use super::extras;
use super::util::column_id;

/// Values considered when fitting a column: enough to settle on a width without
/// walking a whole page of rows on every reload.
pub const AUTOFIT_SAMPLE_ROWS: usize = 200;

/// The compact engine-type label a header shows: `nvarchar(max)` reads as
/// `nvarchar`, `datetime2(7)` as `datetime2`, and `uniqueidentifier` as `guid`,
/// so a type never crowds a column name out of its header.
pub fn display_type(data_type: &str) -> String {
    let lower = data_type.to_ascii_lowercase();
    let base = lower.split('(').next().unwrap_or(&lower).trim();
    match base {
        "uniqueidentifier" => "guid".to_owned(),
        other => other.to_owned(),
    }
}

/// The rendered width of every column in `columns`: the width the user chose,
/// else the column fitted to its content.
pub fn column_widths(key: &str, grid: &TableGridState, columns: &[usize]) -> Vec<f32> {
    let fitted = fitted_widths(key, grid);
    columns
        .iter()
        .map(|index| {
            grid.table
                .column_width(&column_id(*index))
                .unwrap_or_else(|| fitted.get(*index).copied().unwrap_or(MAX_COLUMN_WIDTH))
                .clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH)
        })
        .collect()
}

/// Every column fitted to its header and its sampled values, cached until the
/// loaded page changes.
fn fitted_widths(key: &str, grid: &TableGridState) -> Vec<f32> {
    let signature = signature(grid);
    if let Some(widths) = extras::get(
        key,
        |extras| {
            extras
                .auto_widths
                .as_ref()
                .filter(|cached| cached.signature == signature)
                .map(|cached| cached.widths.clone())
        },
        None,
    ) {
        return widths;
    }
    let widths = (0..grid.columns.len())
        .map(|index| fit_column(grid, index))
        .collect::<Vec<_>>();
    let cached = widths.clone();
    extras::with(key, |extras| {
        extras.auto_widths = Some(extras::AutoWidths {
            signature,
            widths: cached,
        });
    });
    widths
}

/// One column's width: its header, its type, and its longest sampled value.
fn fit_column(grid: &TableGridState, index: usize) -> f32 {
    let Some(meta) = grid.columns.get(index) else {
        return MAX_COLUMN_WIDTH;
    };
    auto_fit_width(
        &meta.name,
        &meta.data_type,
        grid.rows
            .iter()
            .take(AUTOFIT_SAMPLE_ROWS)
            .filter_map(|row| row.get(index))
            .map(|value| cell_edit_text(value).chars().count()),
    )
}

/// A cheap identity for the loaded page: the columns, the row count, and the
/// allocations the page holds. A reload, a sort, a filter, or paging replaces
/// the rows, so the next frame refits; painting the same page does not.
fn signature(grid: &TableGridState) -> u64 {
    let mut hasher = DefaultHasher::new();
    grid.columns.len().hash(&mut hasher);
    for column in &grid.columns {
        column.name.hash(&mut hasher);
        column.data_type.hash(&mut hasher);
    }
    grid.rows.len().hash(&mut hasher);
    for row in grid.rows.iter().take(AUTOFIT_SAMPLE_ROWS) {
        // A row's allocation and its end values identify the page it came from
        // without touching every cell of a 500-column grid on every frame.
        row.as_ptr().hash(&mut hasher);
        row.len().hash(&mut hasher);
        for value in row.first().into_iter().chain(row.last()) {
            cell_key(value).hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// A cell's identity without formatting it: the value's discriminant plus the
/// bits or the text allocation that distinguish one page's value from another's.
fn cell_key(value: &CellValue) -> (u8, u64) {
    match value {
        CellValue::Null => (0, 0),
        CellValue::Bool(value) => (1, u64::from(*value)),
        CellValue::Int(value) => (2, *value as u64),
        CellValue::Float(value) => (3, value.to_bits()),
        CellValue::Numeric(value) | CellValue::Text(value) => (
            4,
            (value.len() as u64) << 32 | (value.as_ptr() as u64 & 0xffff_ffff),
        ),
        CellValue::Bytes(value) => (
            5,
            (value.len() as u64) << 32 | (value.as_ptr() as u64 & 0xffff_ffff),
        ),
        CellValue::Json(_) => (6, 0),
        CellValue::Uuid(_) => (7, 0),
        CellValue::Date(_) => (8, 0),
        CellValue::Time(_) => (9, 0),
        CellValue::Timestamp(_) => (10, 0),
        CellValue::TimestampTz(_) => (11, 0),
    }
}

#[cfg(test)]
mod tests {
    use cellar_app_core::grid::widths::{MAX_COLUMN_WIDTH, auto_fit_width};
    use cellar_core::value::CellValue;

    use super::display_type;

    #[test]
    fn header_types_shorten_to_their_engine_name() {
        assert_eq!(display_type("uniqueidentifier"), "guid");
        assert_eq!(display_type("uuid"), "uuid");
        assert_eq!(display_type("nvarchar(max)"), "nvarchar");
        assert_eq!(display_type("datetime2"), "datetime2");
        assert_eq!(display_type("bit"), "bit");
    }

    #[test]
    fn a_fitted_uuid_column_shows_the_whole_value() {
        let uuid = "41b6fb5f-905e-478f-b25f-01c73d890a07";
        let width = auto_fit_width("ExperienceId", "uniqueidentifier", [uuid.len()].into_iter());
        assert!(width > 270., "a 36-char uuid needs room, got {width}");
        assert!(width <= MAX_COLUMN_WIDTH);
        assert!(
            width > auto_fit_width("Enabled", "bit", [CellValue::Bool(true)].iter().map(|_| 4))
        );
    }
}
