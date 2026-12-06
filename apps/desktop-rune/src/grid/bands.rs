//! Horizontal column bands: which columns a wide grid mounts for the current
//! horizontal scroll position.
//!
//! Rows are virtualised vertically by [`rune::El::virtual_rows`]; this module
//! does the same for columns. A mounted band covers the viewport plus overscan,
//! and leading/trailing spacers keep every column's x-position and the total
//! scrollable width identical to an unmounted table. The pinned prefix (the
//! row-number gutter plus any frozen columns) is always mounted and held to the
//! left edge with `El::sticky_left`.

use crate::state::CellarApp;
use crate::state::workspace_ui::TableGridState;

use super::extras;
use super::util::{GUTTER_WIDTH, column_id};

/// Assumed viewport width before the first layout pass reports the real one, so
/// a very wide table does not build every column on the first frame.
pub const INITIAL_VIEW_W: f32 = 1280.0;
/// Overscan mounted on each side of the viewport, as a fraction of its width.
const OVERSCAN_RATIO: f32 = 0.5;
/// Minimum overscan on each side, in points.
const MIN_OVERSCAN: f32 = 200.0;
/// How far the view may scroll inside a mounted band before it is rebuilt.
const SLACK: f32 = 80.0;

pub const MIN_COLUMN_WIDTH: f32 = 64.0;
pub const MAX_COLUMN_WIDTH: f32 = 600.0;
pub const DEFAULT_COLUMN_WIDTH: f32 = 170.0;

/// The columns one frame draws, and the spacers that stand in for the rest.
#[derive(Clone, Debug, Default)]
pub struct Band {
    /// Data column indexes that are visible (hidden columns removed), in order.
    pub columns: Vec<usize>,
    /// The rendered width of each visible column, parallel to `columns`.
    pub widths: Vec<f32>,
    /// Gutter plus every visible column.
    pub total: f32,
    /// How many leading cells stay pinned, the gutter included (0 when the user
    /// has frozen nothing, so the gutter scrolls with the columns like GPUI's).
    pub pinned: usize,
    /// The width of that pinned prefix.
    pub frozen_w: f32,
    /// First mounted logical index, `0` being the gutter.
    pub start: usize,
    /// One past the last mounted logical index.
    pub end: usize,
    /// Spacer before the mounted band, between the pinned prefix and it.
    pub lead_w: f32,
    /// Spacer after the mounted band.
    pub tail_w: f32,
    /// The content x range the mounted band covers.
    pub start_x: f32,
    pub end_x: f32,
    pub at_start: bool,
    pub at_end: bool,
}

impl Band {
    /// The width of the logical cell at `index` (`0` is the row-number gutter).
    pub fn width(&self, index: usize) -> f32 {
        if index == 0 {
            GUTTER_WIDTH
        } else {
            self.widths[index - 1]
        }
    }

    /// The data column index of a logical cell, or `None` for the gutter.
    pub fn column(&self, index: usize) -> Option<usize> {
        index
            .checked_sub(1)
            .and_then(|at| self.columns.get(at).copied())
    }

    /// The x offset of a logical cell inside the scrolling content.
    pub fn offset(&self, index: usize) -> f32 {
        (1..=index).map(|at| self.width(at - 1)).sum::<f32>()
    }
}

/// The band state the scroll observer compares against.
#[derive(Clone, Copy, Debug)]
pub struct MountedBand {
    pub start_x: f32,
    pub end_x: f32,
    pub frozen_w: f32,
    pub at_start: bool,
    pub at_end: bool,
}

impl MountedBand {
    pub fn covers(&self, scroll_x: f32, viewport_w: f32) -> bool {
        let effective = (viewport_w - self.frozen_w).max(0.0);
        let left = scroll_x + self.frozen_w;
        let right = left + effective;
        let left_ok = self.at_start || self.start_x <= left - SLACK;
        let right_ok = self.at_end || self.end_x >= right + SLACK;
        left_ok && right_ok
    }
}

/// The rendered width of one data column: its user width, else the default.
pub fn column_width(grid: &TableGridState, index: usize) -> f32 {
    grid.table
        .column_width(&column_id(index))
        .unwrap_or(DEFAULT_COLUMN_WIDTH)
        .clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH)
}

/// The columns the grid shows, in order, honouring hidden columns.
pub fn visible_columns(grid: &TableGridState) -> Vec<usize> {
    (0..grid.columns.len())
        .filter(|index| !grid.table.is_column_hidden(&column_id(*index)))
        .collect()
}

/// Plans the band the current scroll position mounts.
pub fn band(app: &CellarApp, grid: &TableGridState, key: &str) -> Band {
    let _ = app;
    let columns = visible_columns(grid);
    let widths = columns
        .iter()
        .map(|index| column_width(grid, *index))
        .collect::<Vec<_>>();
    let (viewport_w, anchor_x, frozen) = extras::get(
        key,
        |extras| {
            (
                if extras.viewport_w > 0.0 {
                    extras.viewport_w
                } else {
                    INITIAL_VIEW_W
                },
                extras.anchor_x,
                extras.frozen,
            )
        },
        (INITIAL_VIEW_W, 0.0, 0),
    );
    let count = columns.len() + 1;
    // Prefix sums over the logical cells: the gutter, then each visible column.
    let mut prefix = vec![0.0f32; count + 1];
    prefix[0] = 0.0;
    for index in 1..=count {
        let width = if index == 1 {
            GUTTER_WIDTH
        } else {
            widths[index - 2]
        };
        prefix[index] = prefix[index - 1] + width;
    }
    let total = prefix[count];
    // The gutter always travels with the columns; it is pinned only alongside
    // user-frozen columns, which keeps sticky frames off the rows in the common
    // case and lets Rune reuse their painted subtrees while scrolling.
    let pinned = if frozen > 0 {
        (1 + frozen).min(count)
    } else {
        0
    };
    let frozen_w = prefix[pinned];
    let max_scroll = (total - viewport_w).max(0.0);
    let scroll = anchor_x.clamp(0.0, max_scroll);
    let effective = (viewport_w - frozen_w).max(0.0);
    let overscan = (effective * OVERSCAN_RATIO).max(MIN_OVERSCAN);
    let lo = scroll + frozen_w - overscan;
    let hi = scroll + frozen_w + effective + overscan;
    let mut start = pinned;
    while start < count && prefix[start + 1] <= lo {
        start += 1;
    }
    let mut end = start;
    while end < count && prefix[end] < hi {
        end += 1;
    }
    let start_x = prefix[start];
    let end_x = prefix[end];
    let band = Band {
        total,
        pinned,
        frozen_w,
        start,
        end,
        lead_w: start_x - frozen_w,
        tail_w: total - end_x,
        start_x,
        end_x,
        at_start: start == pinned,
        at_end: end == count,
        columns,
        widths,
    };
    extras::with(key, |extras| {
        extras.mounted = Some(MountedBand {
            start_x: band.start_x,
            end_x: band.end_x,
            frozen_w: band.frozen_w,
            at_start: band.at_start,
            at_end: band.at_end,
        });
    });
    band
}
