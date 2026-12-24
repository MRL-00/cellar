//! Paints grid rows straight into the scene.
//!
//! A frame shows hundreds of cells. Giving each its own elements, handlers, and
//! menu made layout the largest cost of a scroll, so rows paint their cells
//! themselves and `pointer` works out which cell the mouse is over.
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use cellar_core::{query::QueryResult, value::CellValue};
use gpui::{
    fill, point, px, quad, size, App, BorderStyle, Bounds, ContentMask, Hsla, Pixels, Point,
    TransformationMatrix, Window,
};

use super::{
    find::Highlights,
    json::{highlight_json, JsonLayout, JsonPalette},
    rich::{self, RichKind},
    row::write_cell,
    text::{Align, GridText, LineBox},
    CellPosition, CellRange, ROW_NUMBER_WIDTH,
};
use crate::theme::{self, ui_px, DynamicColor};

pub(super) const CELL_PADDING: f32 = 10.;
const LINK_ICON: f32 = 9.;
/// Room a foreign-key arrow takes before the value.
pub(super) const LINK_WIDTH: f32 = LINK_ICON + 5.;
/// Enough JSON to fill the widest column.
const INLINE_JSON_LIMIT: usize = 512;
const RING_GLIDE: Duration = Duration::from_millis(90);

pub(super) struct PaintColumn {
    pub index: usize,
    /// Distance from the grid's left edge, gutter included.
    pub left: f32,
    pub width: f32,
    pub numeric: bool,
    pub link: Option<LinkState>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LinkState {
    Available,
    Unavailable,
}

/// Everything one frame needs to paint, shared by its rows.
pub(super) struct GridPainter {
    pub result: Arc<QueryResult>,
    pub columns: Vec<PaintColumn>,
    pub pending: BTreeMap<(usize, usize), Option<String>>,
    pub inserted: BTreeSet<usize>,
    pub deleted: BTreeSet<usize>,
    pub cell_selection: Option<CellRange>,
    pub hovered_row: Option<usize>,
    pub highlights: Option<Highlights>,
    pub null_display: Arc<str>,
    pub stripe_rows: bool,
    pub json_palette: JsonPalette,
    pub text: Rc<GridText>,
    pub gutter_text: Rc<GridText>,
    pub row_height: f32,
    pub scratch: RefCell<String>,
}

impl GridPainter {
    pub fn paint_row(
        &self,
        row: usize,
        selected: bool,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_row_background(row, selected, bounds, window);
        let Some(values) = self.result.rows.get(row) else {
            return;
        };
        let clip = window.content_mask().bounds;
        for column in &self.columns {
            let cell = Bounds::new(
                point(bounds.left() + px(column.left), bounds.top()),
                size(px(column.width), bounds.size.height),
            );
            if cell.right() < clip.left() || cell.left() > clip.right() {
                continue;
            }
            let position = CellPosition {
                row,
                column: column.index,
            };
            let pending = self.pending.get(&(row, column.index));
            if pending.is_some() && !self.deleted.contains(&row) {
                window.paint_quad(fill(cell, theme::UPDATE_SOFT));
            }
            if self
                .cell_selection
                .is_some_and(|selection| selection.contains(position))
            {
                window.paint_quad(fill(cell, theme::accent_soft()));
            }
            self.paint_cell(
                position,
                values.get(column.index),
                pending,
                column,
                cell,
                window,
                cx,
            );
        }
    }

    fn paint_row_background(
        &self,
        row: usize,
        selected: bool,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) {
        let tint = if self.deleted.contains(&row) {
            Some(theme::DELETE_SOFT.rgba())
        } else if self.inserted.contains(&row) {
            Some(theme::INSERT_SOFT.rgba())
        } else if selected {
            Some(theme::accent_soft())
        } else {
            (self.stripe_rows && !row.is_multiple_of(2)).then(|| theme::PANEL_MUTED.rgba())
        };
        if let Some(tint) = tint {
            window.paint_quad(fill(bounds, tint));
        }
        if self.hovered_row == Some(row) {
            window.paint_quad(fill(bounds, theme::row_hover()));
        }
        let divider = Bounds::new(
            point(bounds.left(), bounds.bottom() - px(1.)),
            size(bounds.size.width, px(1.)),
        );
        window.paint_quad(fill(divider, theme::BORDER_DIVIDER));
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_cell(
        &self,
        position: CellPosition,
        value: Option<&CellValue>,
        pending: Option<&Option<String>>,
        column: &PaintColumn,
        cell: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let is_null = match pending {
            Some(edit) => edit.is_none(),
            None => value.is_none_or(CellValue::is_null),
        };
        let deleted = self.deleted.contains(&position.row);
        let color: Hsla = if deleted {
            theme::PROD
        } else if is_null {
            theme::FG_MUTED
        } else {
            theme::FG_SECONDARY
        }
        .into();
        let mut inset = CELL_PADDING;
        if let Some(link) = column.link {
            let icon = Bounds::new(
                point(
                    cell.left() + px(inset),
                    cell.center().y - px(LINK_ICON / 2.),
                ),
                size(px(LINK_ICON), px(LINK_ICON)),
            );
            let tint: DynamicColor = if is_null || link == LinkState::Unavailable {
                theme::FG_MUTED
            } else {
                theme::ACCENT
            };
            let _ = window.paint_svg(
                icon,
                "icons/type-link.svg".into(),
                TransformationMatrix::unit(),
                tint.into(),
                cx,
            );
            inset += LINK_WIDTH;
        }
        // SQLite and expressions often have no declared type, so the value
        // counts too. A key stays beside its arrow.
        let number = column.numeric
            || matches!(
                value,
                Some(CellValue::Int(_) | CellValue::Float(_) | CellValue::Numeric(_))
            );
        let align = if number && column.link.is_none() {
            Align::Right
        } else {
            Align::Left
        };
        let line = LineBox {
            origin: point(cell.left() + px(inset), cell.top()),
            width: column.width - inset - CELL_PADDING,
            height: cell.size.height,
            align,
        };

        let mut text = self.scratch.borrow_mut();
        text.clear();
        let mut spans = Vec::new();
        match (pending, value) {
            (Some(Some(edit)), _) => text.push_str(edit),
            (Some(None), _) | (None, None) => text.push_str(&self.null_display),
            (None, Some(value)) => match rich::kind(value, self.data_type(column.index)) {
                // Chips are elements laid over the row.
                Some(RichKind::Array) => return,
                Some(RichKind::Json) => {
                    if let CellValue::Json(json) = value {
                        let output = highlight_json(json, JsonLayout::Inline, INLINE_JSON_LIMIT);
                        if !deleted {
                            spans = output.colors(&self.json_palette);
                        }
                        text.push_str(&output.text);
                    }
                }
                Some(kind) => {
                    let accent = rich::write_summary(&mut text, value, kind);
                    if !deleted {
                        spans.push(match kind {
                            RichKind::Geometry => (accent, theme::ACCENT.into()),
                            _ => (accent, theme::FG_MUTED.into()),
                        });
                    }
                }
                None => write_cell(&mut text, value, &self.null_display),
            },
        }
        if let Some(highlights) = &self.highlights {
            self.paint_match(highlights, position, &text, line, cell, window);
        }
        let (left, width) = self.text.paint(&text, line, color, &spans, window, cx);
        if deleted && width > 0. {
            let strike = Bounds::new(point(left, cell.center().y), size(px(width), px(1.)));
            window.paint_quad(fill(strike, theme::PROD));
        }
    }

    /// Marks a found cell, and the found text itself when it is on screen.
    fn paint_match(
        &self,
        highlights: &Highlights,
        position: CellPosition,
        text: &str,
        line: LineBox,
        cell: Bounds<Pixels>,
        window: &mut Window,
    ) {
        if !highlights.contains(position) {
            return;
        }
        let current = highlights.current == Some(position);
        window.paint_quad(fill(cell, theme::warn(if current { 0.16 } else { 0.06 })));
        let advance = self.text.advance();
        let fits = (line.width / advance + 0.01) as usize;
        let length = text.len();
        // Byte offsets are columns only in ASCII text.
        if !text.is_ascii() || !highlights.query.is_ascii() {
            return;
        }
        let Some(start) = find_ignoring_case(text, &highlights.query) else {
            return;
        };
        let end = start + highlights.query.len();
        let room = if length > fits {
            fits.saturating_sub(1)
        } else {
            fits
        };
        if start >= room {
            return;
        }
        let shift = match line.align {
            Align::Right if length <= fits => line.width - length as f32 * advance,
            _ => 0.,
        };
        let mark = Bounds::new(
            point(
                line.origin.x + px(shift + start as f32 * advance - 1.),
                cell.top() + px(3.),
            ),
            size(
                px((end.min(room) - start) as f32 * advance + 2.),
                cell.size.height - px(7.),
            ),
        );
        window.paint_quad(quad(
            mark,
            px(2.),
            theme::warn(if current { 0.55 } else { 0.28 }),
            px(0.),
            gpui::transparent_black(),
            BorderStyle::default(),
        ));
    }

    fn data_type(&self, column: usize) -> &str {
        self.result
            .columns
            .get(column)
            .map_or("", |column| column.data_type.as_str())
    }

    /// Grid lines, the selection ring, and the frozen row-number gutter. They
    /// go over the rows, once per frame rather than once per cell.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_overlay(
        &self,
        viewport: Bounds<Pixels>,
        scroll: Point<Pixels>,
        row_selected: impl Fn(usize) -> bool,
        selected_row: Option<usize>,
        ring: &SelectionRing,
        window: &mut Window,
        cx: &mut App,
    ) {
        let rows = self.result.rows.len();
        let gutter_right = viewport.left() + px(ROW_NUMBER_WIDTH);
        let content_top = viewport.top() + scroll.y;
        let bottom = viewport
            .bottom()
            .min(content_top + px(rows as f32 * self.row_height));
        if bottom <= viewport.top() {
            return;
        }
        let cells = Bounds::from_corners(
            point(gutter_right, viewport.top()),
            point(viewport.right(), viewport.bottom()),
        );
        window.with_content_mask(Some(ContentMask { bounds: cells }), |window| {
            window.paint_layer(cells, |window| {
                for column in &self.columns {
                    let left = viewport.left() + scroll.x + px(column.left);
                    let line = Bounds::from_corners(
                        point(left, viewport.top()),
                        point(left + px(1.), bottom),
                    );
                    window.paint_quad(fill(line, theme::GRID_LINE));
                }
                if let Some(target) = self
                    .cell_selection
                    .and_then(|range| self.content_rect(range))
                {
                    let area = ring.advance(target, window);
                    let area = Bounds::new(
                        point(
                            viewport.left() + scroll.x + px(area[0]),
                            content_top + px(area[1]),
                        ),
                        size(px(area[2] + 1.), px(area[3])),
                    );
                    window.paint_quad(quad(
                        area,
                        px(2.),
                        gpui::transparent_black(),
                        px(1.5),
                        theme::ACCENT,
                        BorderStyle::Solid,
                    ));
                }
            });
        });
        let gutter = Bounds::from_corners(viewport.origin, point(gutter_right, viewport.bottom()));
        window.with_content_mask(Some(ContentMask { bounds: gutter }), |window| {
            window.paint_layer(gutter, |window| {
                window.paint_quad(fill(
                    Bounds::from_corners(viewport.origin, point(gutter_right, bottom)),
                    theme::PANEL,
                ));
                for row in self.rows_in(viewport, scroll) {
                    self.paint_row_number(
                        row,
                        row_selected(row),
                        selected_row == Some(row),
                        point(
                            viewport.left(),
                            content_top + px(row as f32 * self.row_height),
                        ),
                        window,
                        cx,
                    );
                }
                // Stronger once columns are hidden behind the gutter.
                let edge = if scroll.x < px(0.) {
                    theme::BORDER_STRONG
                } else {
                    theme::GRID_LINE
                };
                let edge_line = Bounds::from_corners(
                    point(gutter_right - px(1.), viewport.top()),
                    point(gutter_right, bottom),
                );
                window.paint_quad(fill(edge_line, edge));
            });
        });
    }

    fn rows_in(&self, viewport: Bounds<Pixels>, scroll: Point<Pixels>) -> Range<usize> {
        let first = (-f32::from(scroll.y) / self.row_height).max(0.) as usize;
        let shown = (f32::from(viewport.size.height) / self.row_height) as usize + 2;
        first..(first + shown).min(self.result.rows.len())
    }

    fn paint_row_number(
        &self,
        row: usize,
        selected: bool,
        active: bool,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let bounds = Bounds::new(origin, size(px(ROW_NUMBER_WIDTH), px(self.row_height)));
        let color = if selected {
            window.paint_quad(fill(bounds, theme::ACCENT));
            theme::ACCENT_FG
        } else if active {
            window.paint_quad(fill(bounds, theme::accent_soft()));
            theme::ACCENT
        } else if self.hovered_row == Some(row) {
            theme::FG_SECONDARY
        } else {
            theme::FG_MUTED
        };
        let mut text = self.scratch.borrow_mut();
        text.clear();
        let _ = std::fmt::Write::write_fmt(&mut *text, format_args!("{}", row + 1));
        let line = LineBox {
            origin,
            width: ROW_NUMBER_WIDTH,
            height: px(self.row_height),
            align: Align::Center,
        };
        self.gutter_text
            .paint(&text, line, color.into(), &[], window, cx);
    }

    /// `[left, top, width, height]` of a cell range in scrolled content. `None`
    /// while no part of the range is among the visible columns.
    fn content_rect(&self, range: CellRange) -> Option<[f32; 4]> {
        let mut inside = self
            .columns
            .iter()
            .filter(|column| (range.start.column..=range.end.column).contains(&column.index));
        let first = inside.next()?;
        let last = inside.next_back().unwrap_or(first);
        let top = range.start.row as f32 * self.row_height;
        Some([
            first.left,
            top,
            last.left + last.width - first.left,
            (range.end.row + 1) as f32 * self.row_height - top - 1.,
        ])
    }
}

fn find_ignoring_case(text: &str, query: &str) -> Option<usize> {
    text.as_bytes()
        .windows(query.len().max(1))
        .position(|window| window.eq_ignore_ascii_case(query.as_bytes()))
}

/// Glides the selection outline to a new cell instead of jumping. Input is
/// never delayed: the selection has already moved, only its outline follows.
#[derive(Default)]
pub(super) struct SelectionRing(Cell<Option<Glide>>);

#[derive(Clone, Copy)]
struct Glide {
    from: [f32; 4],
    to: [f32; 4],
    started: Instant,
}

impl Glide {
    fn at(&self, now: Instant) -> ([f32; 4], bool) {
        let elapsed = now.duration_since(self.started).as_secs_f32();
        let progress = (elapsed / RING_GLIDE.as_secs_f32()).min(1.);
        let eased = 1. - (1. - progress).powi(3);
        let area =
            std::array::from_fn(|side| self.from[side] + (self.to[side] - self.from[side]) * eased);
        (area, progress < 1.)
    }
}

impl SelectionRing {
    /// The next move lands at once, for changes that are not a selection move,
    /// such as a column resize.
    pub fn settle(&self) {
        self.0.set(None);
    }

    fn advance(&self, target: [f32; 4], window: &Window) -> [f32; 4] {
        let now = Instant::now();
        let glide = match self.0.get() {
            Some(glide) if glide.to == target => glide,
            Some(glide) => {
                let from = glide.at(now).0;
                // A long trip reads as a jump anyway; do not streak across it.
                let far = (from[1] - target[1]).abs() > 400. || (from[0] - target[0]).abs() > 900.;
                Glide {
                    from: if far { target } else { from },
                    to: target,
                    started: now,
                }
            }
            None => Glide {
                from: target,
                to: target,
                started: now,
            },
        };
        self.0.set(Some(glide));
        let (area, moving) = glide.at(now);
        if moving && glide.from != glide.to {
            window.request_animation_frame();
        }
        area
    }
}

/// Font sizes for cells and row numbers.
pub(super) fn text_sizes() -> (Pixels, Pixels) {
    (ui_px(13.), px(11.))
}
