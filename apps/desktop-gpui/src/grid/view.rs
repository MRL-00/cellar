use std::{cell::RefCell, collections::BTreeSet, ops::Range, rc::Rc, sync::Arc};

use gpui::{
    canvas, div, point, prelude::*, px, uniform_list, AnyElement, Context, DispatchPhase,
    HitboxBehavior, IntoElement, MouseButton, MouseDownEvent, Render, ScrollWheelEvent,
    SharedString, WeakEntity, Window,
};
use gpui_component::{
    input::SelectAll,
    menu::{ContextMenuExt, PopupMenu},
    scroll::{Scrollbar, ScrollbarShow},
    Icon,
};

use super::{
    date_picker,
    json::JsonPalette,
    paint::{text_sizes, GridPainter, LinkState, PaintColumn, CELL_PADDING},
    pointer::GridHit,
    rich::{self, RichKind},
    row::{header_cell, is_numeric_type},
    text::GridText,
    width_sum, CellPosition, CellRange, DataGrid, EditableGrid, ROW_NUMBER_WIDTH,
};
use crate::theme::{ui_px, ui_scale, ACCENT, FG, FG_MUTED, GRID_LINE, PANEL, PANEL_RAISED};

const GRID_HEADER_HEIGHT: f32 = 26.;
pub(super) const SCROLLBAR_SIZE: f32 = 16.;

impl DataGrid {
    fn painter(
        &mut self,
        columns: Range<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Rc<GridPainter> {
        let editable = self.editable.as_ref();
        let pending = editable
            .map(EditableGrid::display_values)
            .unwrap_or_default();
        let rows = |rows: Vec<usize>| rows.into_iter().collect::<BTreeSet<_>>();
        let deleted = editable.map(EditableGrid::deleted_rows).unwrap_or_default();
        let inserted = editable
            .map(EditableGrid::inserted_rows)
            .unwrap_or_default();
        let links = editable
            .map(|editable| editable.foreign_key_columns(&self.result))
            .unwrap_or_default();
        let unavailable = editable
            .map(|editable| editable.foreign_key_unavailable_columns(&self.result))
            .unwrap_or_default();
        self.refresh_find(&pending, cx);
        let mut left = ROW_NUMBER_WIDTH + width_sum(&self.column_widths, 0..columns.start);
        let columns = columns
            .map(|index| {
                let width = self.column_widths[index];
                let column = PaintColumn {
                    index,
                    left,
                    width,
                    numeric: is_numeric_type(&self.result.columns[index].data_type),
                    link: links.contains(&index).then(|| {
                        if unavailable.contains(&index) {
                            LinkState::Unavailable
                        } else {
                            LinkState::Available
                        }
                    }),
                };
                left += width;
                column
            })
            .collect();
        let (cell_size, gutter_size) = text_sizes();
        // An open editor draws its own outline over its cell.
        let edited = self
            .active_editor
            .as_ref()
            .map(|editor| CellRange::between(editor.position, editor.position));
        Rc::new(GridPainter {
            result: Arc::clone(&self.result),
            columns,
            pending,
            inserted: rows(inserted),
            deleted: rows(deleted),
            cell_selection: self
                .cell_selection()
                .filter(|range| self.selected_rows.is_empty() && Some(*range) != edited),
            hovered_row: self.hovered.map(|hit| match hit {
                GridHit::RowNumber(row) => row,
                GridHit::Cell(position) => position.row,
            }),
            highlights: self.highlights(),
            null_display: Arc::clone(&self.null_display),
            stripe_rows: self.stripe_rows,
            json_palette: JsonPalette::from_theme(cx),
            text: GridText::get(cell_size, window, cx),
            gutter_text: GridText::get(gutter_size, window, cx),
            row_height: crate::theme::row_height(),
            scratch: RefCell::default(),
        })
    }

    /// A painted row, plus elements for the few cells that need them.
    fn row(&self, row: usize, painter: Rc<GridPainter>) -> AnyElement {
        let selected = self.selected_rows.contains(&row);
        let height = px(painter.row_height);
        let mut overlays = Vec::new();
        for column in &painter.columns {
            let position = CellPosition {
                row,
                column: column.index,
            };
            let Some(value) = self
                .result
                .rows
                .get(row)
                .and_then(|row| row.get(column.index))
            else {
                continue;
            };
            let place = |element: AnyElement| {
                div()
                    .absolute()
                    .top_0()
                    .h(height)
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(element)
            };
            let data_type = &self.result.columns[column.index].data_type;
            let edited = painter.pending.contains_key(&(row, column.index));
            if !edited && rich::kind(value, data_type) == Some(RichKind::Array) {
                overlays.extend(rich::array_chips(value).map(|chips| {
                    place(chips)
                        .left(px(column.left + CELL_PADDING))
                        .w(px(column.width - 2. * CELL_PADDING))
                }));
            }
            let pointed = [self.hovered, self.selection.map(GridHit::Cell)]
                .into_iter()
                .any(|hit| hit == Some(GridHit::Cell(position)));
            if pointed && self.expandable(Some(GridHit::Cell(position))).is_some() {
                overlays.extend(
                    rich::expand_button(&self.result, row, column.index, painter.json_palette).map(
                        |button| {
                            place(button)
                                .left(px(column.left + column.width - 21.))
                                .top(px(4.))
                                .h(height - px(8.))
                                .rounded(ui_px(3.))
                                .bg(PANEL_RAISED)
                        },
                    ),
                );
            }
        }
        let paint = canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                // One layer per row: GPUI then orders the row as a whole and
                // skips a depth lookup for every glyph.
                window.paint_layer(bounds, |window| {
                    painter.paint_row(row, selected, bounds, window, cx)
                });
            },
        );
        if overlays.is_empty() {
            return paint.w_full().h(height).into_any_element();
        }
        div()
            .relative()
            .w_full()
            .h(height)
            .child(paint.size_full())
            .children(overlays)
            .into_any_element()
    }

    fn body_context_menu(
        &mut self,
        menu: PopupMenu,
        grid: WeakEntity<Self>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        match self.menu_hit.take() {
            Some(GridHit::RowNumber(row)) => {
                if !self.selected_rows.contains(&row) {
                    self.select_row(row, false, false, window, cx);
                }
                self.row_context_menu(menu, row, grid)
            }
            Some(GridHit::Cell(position)) => {
                self.cell_context_menu(menu, position.row, position.column, grid)
            }
            None => menu,
        }
    }

    /// Header cells for the visible portion of the horizontally scrolling grid.
    fn header(&self, columns: Range<usize>, grid: WeakEntity<DataGrid>) -> impl IntoElement {
        let total_columns = self.result.columns.len();
        let total_width = ROW_NUMBER_WIDTH + width_sum(&self.column_widths, 0..total_columns);
        div()
            .flex()
            .h(ui_px(GRID_HEADER_HEIGHT))
            .w(px(total_width))
            .bg(PANEL)
            .border_t_1()
            .border_b_1()
            .border_color(GRID_LINE)
            .child(div().w(px(ROW_NUMBER_WIDTH)).flex_shrink_0())
            .child(
                div()
                    .w(px(width_sum(&self.column_widths, 0..columns.start)))
                    .flex_shrink_0(),
            )
            .children(
                self.result
                    .columns
                    .iter()
                    .skip(columns.start)
                    .take(columns.end.saturating_sub(columns.start))
                    .enumerate()
                    .map(|(offset, column)| {
                        let index = columns.start + offset;
                        let (primary_key, foreign_key) = self
                            .editable
                            .as_ref()
                            .map(|editable| editable.column_flags(&column.name))
                            .unwrap_or_default();
                        header_cell(
                            column,
                            index,
                            self.column_widths[index],
                            self.sort,
                            primary_key,
                            foreign_key,
                            grid.clone(),
                        )
                    }),
            )
            .child(
                div()
                    .w(px(width_sum(
                        &self.column_widths,
                        columns.end..total_columns,
                    )))
                    .flex_shrink_0(),
            )
    }
}

/// Covers the header where columns scroll under the frozen row numbers.
fn gutter_header() -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .w(px(ROW_NUMBER_WIDTH))
        .h(ui_px(GRID_HEADER_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .bg(PANEL)
        .border_t_1()
        .border_b_1()
        .border_color(GRID_LINE)
        .text_color(FG_MUTED)
        .child(Icon::empty().path("icons/type-hash.svg").size(ui_px(9.)))
}

impl Render for DataGrid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let columns = self.visible_columns();
        let horizontal_offset = (-f32::from(self.horizontal_scroll.offset().x)).max(0.);
        let grid = cx.weak_entity();
        let foreign_key_picker = self.foreign_key_picker.as_ref().map(|picker| {
            let options = picker.options.clone();
            let close_grid = grid.clone();
            let source_grid = grid.clone();
            let picker_id = SharedString::from(format!(
                "foreign-key-picker:{}:{}",
                picker.row, picker.column
            ));
            div()
                .id("foreign-key-picker-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x00000059))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    close_grid
                        .update(cx, |grid, cx| {
                            grid.foreign_key_picker = None;
                            cx.notify();
                        })
                        .ok();
                })
                .child(
                    div()
                        .id(picker_id)
                        .min_w(px(320.))
                        .max_w(px(560.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(ACCENT)
                        .bg(PANEL_RAISED)
                        .shadow_lg()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .px_3()
                                .py_2()
                                .border_b_1()
                                .border_color(GRID_LINE)
                                .text_color(FG)
                                .child("Choose a foreign-key relationship"),
                        )
                        .children(options.into_iter().enumerate().map(|(index, option)| {
                            let option_id =
                                SharedString::from(format!("foreign-key-option:{index}"));
                            let item_grid = source_grid.clone();
                            let label = option.label.clone();
                            match option.lookup {
                                Ok((lookup, focus_column)) => div()
                                    .id(option_id)
                                    .tab_index(0)
                                    .cursor_pointer()
                                    .px_3()
                                    .py_2()
                                    .text_color(FG)
                                    .hover(|style| style.bg(PANEL))
                                    .child(label)
                                    .on_click(move |_, _, cx| {
                                        item_grid
                                            .update(cx, |grid, cx| {
                                                grid.select_foreign_key_option(
                                                    Ok((lookup.clone(), focus_column.clone())),
                                                    cx,
                                                );
                                            })
                                            .ok();
                                    })
                                    .into_any_element(),
                                Err(reason) => div()
                                    .id(option_id)
                                    .px_3()
                                    .py_2()
                                    .text_color(FG_MUTED)
                                    .child(label)
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .child(format!("Unavailable: {reason}")),
                                    )
                                    .into_any_element(),
                            }
                        })),
                )
                .into_any_element()
        });
        let resize_grid = grid.clone();
        let wheel_grid = grid.clone();
        let column_widths = Arc::clone(&self.column_widths);
        let painter = self.painter(columns.clone(), window, cx);
        let row_painter = Rc::clone(&painter);
        let total_width =
            ROW_NUMBER_WIDTH + width_sum(&column_widths, 0..self.result.columns.len());
        let selected_row = self.selection.map(|selection| selection.row);
        let selected_rows = self.selected_rows.clone();
        let ring = Rc::clone(&self.ring);
        let scroll = (
            self.horizontal_scroll.clone(),
            self.vertical_scroll.0.borrow().base_handle.clone(),
        );
        let find_bar = self.find_bar(cx);
        let menu_grid = grid.clone();
        let hover_grid = grid.clone();
        let editor = self.active_editor.as_ref().map(|editor| {
            let column_left =
                ROW_NUMBER_WIDTH + width_sum(&column_widths, 0..editor.position.column);
            let left = column_left - horizontal_offset;
            let vertical_offset = f32::from(self.vertical_scroll.0.borrow().base_handle.offset().y);
            let top = GRID_HEADER_HEIGHT * ui_scale()
                + editor.position.row as f32 * crate::theme::row_height()
                + vertical_offset;
            (
                editor.state.clone(),
                left,
                top,
                column_widths[editor.position.column],
                editor.date.clone(),
                editor.time.clone(),
            )
        });

        let body = div()
            .id("native-data-grid")
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(PANEL)
            .on_mouse_move(cx.listener(Self::resize_column))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_resize(cx);
                    this.finish_cell_selection(cx);
                }),
            )
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                resize_grid
                    .update(cx, |grid, cx| {
                        grid.finish_resize(cx);
                        grid.finish_cell_selection(cx);
                    })
                    .ok();
            })
            .child(
                div()
                    .id("native-grid-scroller")
                    .flex_1()
                    .min_h_0()
                    .mb(ui_px(SCROLLBAR_SIZE))
                    .flex()
                    .flex_col()
                    .overflow_x_hidden()
                    .track_scroll(&self.horizontal_scroll)
                    // Widens the scroll range so the last column clears the
                    // vertical scrollbar.
                    .child(
                        div()
                            .w(px(total_width) + ui_px(SCROLLBAR_SIZE))
                            .flex_shrink_0(),
                    )
                    .child(self.header(columns.clone(), grid.clone()))
                    .child(
                        div()
                            .id("native-grid-body")
                            .flex_1()
                            .min_h_0()
                            .w(px(total_width))
                            .flex()
                            .flex_col()
                            .cursor_default()
                            .on_mouse_down(MouseButton::Left, cx.listener(Self::body_mouse_down))
                            .on_click(cx.listener(Self::body_click))
                            .on_mouse_move(cx.listener(Self::body_mouse_move))
                            .on_hover(move |inside, _, cx| {
                                if !inside {
                                    hover_grid
                                        .update(cx, |grid, cx| grid.set_hovered(None, cx))
                                        .ok();
                                }
                            })
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|this, event: &MouseDownEvent, _, _| {
                                    this.menu_hit = this.hit(event.position);
                                }),
                            )
                            .child(
                                uniform_list(
                                    "native-grid-rows",
                                    self.result.rows.len(),
                                    cx.processor(move |this, range: Range<usize>, _, _| {
                                        this.visible_rows = range.clone();
                                        range
                                            .map(|row| this.row(row, Rc::clone(&row_painter)))
                                            .collect::<Vec<_>>()
                                    }),
                                )
                                .size_full()
                                .track_scroll(self.vertical_scroll.clone()),
                            )
                            .context_menu(move |menu, window, cx| {
                                let Some(entity) = menu_grid.upgrade() else {
                                    return menu;
                                };
                                entity.update(cx, |this, cx| {
                                    this.body_context_menu(menu, menu_grid.clone(), window, cx)
                                })
                            }),
                    ),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        let (horizontal, vertical) = &scroll;
                        painter.paint_overlay(
                            bounds,
                            point(horizontal.offset().x, vertical.offset().y),
                            |row| selected_rows.contains(&row),
                            selected_row,
                            &ring,
                            window,
                            cx,
                        );
                    },
                )
                .absolute()
                .top(ui_px(GRID_HEADER_HEIGHT))
                .left_0()
                .right_0()
                .bottom(ui_px(SCROLLBAR_SIZE)),
            )
            .child(gutter_header())
            // Outside the scroller: its children move with the horizontal
            // offset, which would slide this wheel catcher off the viewport.
            .child(
                canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                    move |_, hitbox, window, _| {
                        window.on_mouse_event(
                            move |event: &ScrollWheelEvent, phase, window, cx| {
                                // Respect occluding overlays such as modal backdrops.
                                if phase != DispatchPhase::Capture
                                    || !hitbox.should_handle_scroll(window)
                                {
                                    return;
                                }
                                wheel_grid
                                    .update(cx, |grid, cx| {
                                        if super::wheel::apply_horizontal_wheel(
                                            &grid.horizontal_scroll,
                                            event,
                                            window.line_height(),
                                        ) {
                                            cx.stop_propagation();
                                            cx.notify();
                                        }
                                    })
                                    .ok();
                            },
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .top(ui_px(GRID_HEADER_HEIGHT))
                    .right_0()
                    .bottom(ui_px(SCROLLBAR_SIZE))
                    .w(ui_px(SCROLLBAR_SIZE))
                    .child(
                        Scrollbar::vertical(&self.vertical_scroll)
                            .scrollbar_show(ScrollbarShow::Always),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right(ui_px(SCROLLBAR_SIZE))
                    .bottom_0()
                    .h(ui_px(SCROLLBAR_SIZE))
                    .child(
                        Scrollbar::horizontal(&self.horizontal_scroll)
                            .scrollbar_show(ScrollbarShow::Always),
                    ),
            )
            .when_some(editor, |element, (state, left, top, width, date, time)| {
                let viewport_width =
                    f32::from(self.horizontal_scroll.bounds().size.width).max(300.);
                let viewport_height = f32::from(
                    self.vertical_scroll
                        .0
                        .borrow()
                        .base_handle
                        .bounds()
                        .size
                        .height,
                )
                .max(330.);
                element
                    .child(
                        div()
                            // Clicks inside the editor must not reach the cell
                            // beneath it, whose mouse-down selects the cell and
                            // refocuses the grid, blurring and committing the edit.
                            .occlude()
                            .absolute()
                            .left(px(left))
                            .top(px(top))
                            .w(px(width))
                            .h(px(crate::theme::row_height()))
                            .flex()
                            .items_center()
                            .bg(PANEL_RAISED)
                            .border_1()
                            .border_color(ACCENT)
                            // Runs after the input's own double-click word
                            // selection; a cell value is selected as a whole.
                            .on_mouse_down(MouseButton::Left, |event, window, cx| {
                                if event.click_count >= 2 {
                                    window.dispatch_action(Box::new(SelectAll), cx);
                                }
                            })
                            .child(crate::widgets::compact_input(&state).flex_1()),
                    )
                    .when_some(date, |element, date| {
                        let picker_height = date.picker_height();
                        let picker_top = if top + crate::theme::row_height() + picker_height
                            <= viewport_height
                        {
                            top + crate::theme::row_height()
                        } else {
                            (top - picker_height).max(GRID_HEADER_HEIGHT * ui_scale())
                        };
                        element.child(date_picker::picker(
                            date,
                            time,
                            left.min((viewport_width - 300.).max(0.)),
                            picker_top,
                            grid.clone(),
                        ))
                    })
            })
            .when_some(foreign_key_picker, |element, picker| element.child(picker));
        // The find bar sits above the header so it never hides a match.
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .font_family(crate::theme::mono_font())
            .text_size(ui_px(13.))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::key_down))
            .on_action(cx.listener(Self::copy_action))
            .children(find_bar)
            .child(body)
    }
}
