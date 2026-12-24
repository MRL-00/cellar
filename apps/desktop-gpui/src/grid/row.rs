use std::fmt::Write as _;

use cellar_core::{
    query::SortDirection,
    value::{CellValue, ColumnMeta},
};
use gpui::{
    div, prelude::*, px, Context, IntoElement, MouseButton, Pixels, Point, Render, SharedString,
    WeakEntity, Window,
};
use gpui_component::menu::ContextMenuExt;
use gpui_component::Icon;

use super::{DataGrid, DragColumn};
use crate::theme::{accent, ACCENT, FG, FG_MUTED, GRID_LINE, PANEL, PANEL_RAISED, WARN};

struct DragPreview {
    label: String,
    position: Point<Pixels>,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pl(self.position.x).pt(self.position.y).child(
            div()
                .px_2()
                .py_1()
                .bg(PANEL_RAISED)
                .border_1()
                .border_color(ACCENT)
                .child(self.label.clone()),
        )
    }
}

pub(super) fn header_cell(
    column: &ColumnMeta,
    index: usize,
    width: f32,
    sort: Option<(usize, SortDirection)>,
    primary_key: bool,
    foreign_key: bool,
    grid: WeakEntity<DataGrid>,
) -> impl IntoElement {
    let sorted = sort.is_some_and(|(sorted, _)| sorted == index);
    let sort_icon = if matches!(sort, Some((sorted, SortDirection::Desc)) if sorted == index) {
        "icons/sort-desc.svg"
    } else {
        "icons/sort-asc.svg"
    };
    let (type_icon, type_color) = column_type_icon(&column.data_type, primary_key, foreign_key);
    let resize_grid = grid.clone();
    let drop_grid = grid.clone();
    let menu_grid = grid.clone();
    let drag_label = column.name.clone();
    div()
        .id(SharedString::from(format!("header:{index}")))
        .cursor_pointer()
        .relative()
        .w(px(width))
        .h_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(8.))
        .border_l_1()
        .border_color(GRID_LINE)
        .bg(if sorted { accent(0.06) } else { PANEL.rgba() })
        .text_color(FG)
        .font_weight(gpui::FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(
            div()
                .flex_shrink_0()
                .text_color(type_color)
                .child(Icon::empty().path(type_icon).size(px(10.))),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .child(column.name.clone()),
        )
        .child(
            div()
                .flex_shrink_0()
                .ml_auto()
                .text_size(px(10.5))
                .font_weight(gpui::FontWeight::NORMAL)
                .text_color(FG_MUTED)
                .child(column.data_type.to_lowercase()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_color(if sorted { ACCENT } else { FG_MUTED })
                .opacity(if sorted { 1. } else { 0.35 })
                .child(Icon::empty().path(sort_icon).size(px(10.))),
        )
        .child(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(6.))
                .cursor_col_resize()
                .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                    cx.stop_propagation();
                    resize_grid
                        .update(cx, |grid, cx| {
                            if event.click_count >= 2 {
                                grid.auto_fit_column(index, cx);
                            } else {
                                grid.begin_resize(index, f32::from(event.position.x), cx);
                            }
                        })
                        .ok();
                }),
        )
        .on_drag(DragColumn(index), move |_, position, _, cx| {
            cx.new(|_| DragPreview {
                label: drag_label.clone(),
                position,
            })
        })
        .drag_over::<DragColumn>(|style, _, _, _| style.border_l_2().border_color(ACCENT))
        .on_drop(move |drag: &DragColumn, _, cx| {
            drop_grid
                .update(cx, |grid, cx| grid.move_column(drag.0, index, cx))
                .ok();
        })
        .on_click(move |_, _, cx| {
            grid.update(cx, |grid, cx| grid.toggle_sort(index, cx)).ok();
        })
        .context_menu(move |menu, _, cx| {
            let Some(entity) = menu_grid.upgrade() else {
                return menu;
            };
            entity.update(cx, |this, _| {
                this.header_context_menu(menu, index, menu_grid.clone())
            })
        })
}

/// The glyph and tint a column header uses for its engine-native type. Shared
/// with the schema tree, which lists columns under a table.
pub fn column_type_icon(
    data_type: &str,
    primary_key: bool,
    foreign_key: bool,
) -> (&'static str, crate::theme::DynamicColor) {
    if primary_key {
        return ("icons/type-key.svg", WARN);
    }
    if foreign_key {
        return ("icons/type-link.svg", ACCENT);
    }
    let data_type = data_type.to_ascii_lowercase();
    if [
        "int", "serial", "numeric", "decimal", "real", "double", "float", "uuid",
    ]
    .iter()
    .any(|kind| data_type.contains(kind))
    {
        ("icons/type-hash.svg", FG_MUTED)
    } else if ["date", "time"].iter().any(|kind| data_type.contains(kind)) {
        ("icons/type-calendar.svg", FG_MUTED)
    } else if data_type.contains("bool") {
        ("icons/type-bool.svg", FG_MUTED)
    } else if ["json", "object", "array", "map"]
        .iter()
        .any(|kind| data_type.contains(kind))
    {
        ("icons/type-json.svg", FG_MUTED)
    } else {
        ("icons/type-text.svg", FG_MUTED)
    }
}

/// Appends what a cell shows for `value`.
pub(super) fn write_cell(out: &mut String, value: &CellValue, null_display: &str) {
    let written = match value {
        CellValue::Null => out.write_str(null_display),
        CellValue::Bool(value) => write!(out, "{value}"),
        CellValue::Int(value) => write!(out, "{value}"),
        CellValue::Float(value) => write!(out, "{value}"),
        CellValue::Numeric(value) | CellValue::Text(value) => out.write_str(value),
        CellValue::Bytes(value) => write!(out, "<{} bytes>", value.len()),
        CellValue::Json(value) => write!(out, "{value}"),
        CellValue::Uuid(value) => write!(out, "{value}"),
        CellValue::Date(value) => write!(out, "{value}"),
        CellValue::Time(value) => write!(out, "{value}"),
        CellValue::Timestamp(value) => write!(out, "{value}"),
        CellValue::TimestampTz(value) => out.write_str(&value.to_rfc3339()),
    };
    debug_assert!(written.is_ok(), "writing to a String cannot fail");
}

/// Numbers line up on the right so their magnitudes compare at a glance.
pub(super) fn is_numeric_type(data_type: &str) -> bool {
    let data_type = data_type.to_ascii_lowercase();
    !data_type.ends_with("[]")
        && !["interval", "point"]
            .iter()
            .any(|kind| data_type.contains(kind))
        && [
            "int", "serial", "numeric", "decimal", "real", "double", "float", "money", "number",
        ]
        .iter()
        .any(|kind| data_type.contains(kind))
}

pub(super) fn cell_edit_text(value: &CellValue) -> String {
    match value {
        CellValue::Null => String::new(),
        CellValue::Bytes(value) => {
            let mut text = String::from("\\x");
            for byte in value {
                text.push_str(&format!("{byte:02x}"));
            }
            text
        }
        value => {
            let mut text = String::new();
            write_cell(&mut text, value, "NULL");
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use cellar_core::value::CellValue;

    use super::{column_type_icon, is_numeric_type, write_cell};

    #[test]
    fn the_null_preference_controls_what_null_cells_show() {
        let mut text = String::new();
        write_cell(&mut text, &CellValue::Null, "∅");
        assert_eq!(text, "∅");
    }

    #[test]
    fn only_numbers_align_right() {
        for number in ["int8", "NUMERIC(10,2)", "double precision", "bigserial"] {
            assert!(is_numeric_type(number), "{number}");
        }
        for other in ["interval", "int4[]", "text", "uuid", "point"] {
            assert!(!is_numeric_type(other), "{other}");
        }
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
}
