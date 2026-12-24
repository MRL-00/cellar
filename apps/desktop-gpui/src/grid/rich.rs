use std::{
    fmt::Write as _,
    ops::Range,
    sync::{Arc, Weak},
};

use cellar_core::{query::QueryResult, value::CellValue};
use gpui::{div, prelude::*, px, AnyElement, ClipboardItem, SharedString};
use gpui_component::{
    button::{Button, ButtonVariants},
    popover::Popover,
    scroll::ScrollableElement,
    Icon,
};

use super::json::{highlight_json, JsonLayout, JsonPalette};
use crate::theme::{
    BORDER, BORDER_DIVIDER, FG, FG_MUTED, FG_SECONDARY, INSET, PANEL, PANEL_RAISED,
};

#[derive(Clone)]
enum ExpandedValue {
    /// A shared handle to the page plus the cell position. Grid rows repaint
    /// every frame, so the JSON value is looked up only when the viewer opens
    /// instead of being deep-cloned for each painted cell.
    Json {
        result: Arc<QueryResult>,
        row: usize,
        column: usize,
    },
    Array(Vec<String>),
    Bytes(Vec<u8>),
    Geometry(String),
}

/// Values that show a summary in the grid and expand into a viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RichKind {
    Json,
    Bytes,
    Array,
    Geometry,
}

pub(super) fn kind(value: &CellValue, data_type: &str) -> Option<RichKind> {
    match value {
        CellValue::Json(_) => Some(RichKind::Json),
        CellValue::Bytes(_) => Some(RichKind::Bytes),
        CellValue::Text(_) if is_array_type(data_type) => Some(RichKind::Array),
        CellValue::Text(_) if is_geometry_type(data_type) => Some(RichKind::Geometry),
        _ => None,
    }
}

/// Writes the one-line form of a byte string or geometry, and returns the part
/// of it to set apart by color.
pub(super) fn write_summary(out: &mut String, value: &CellValue, kind: RichKind) -> Range<usize> {
    match (kind, value) {
        (RichKind::Bytes, CellValue::Bytes(bytes)) => {
            out.push_str("\\x");
            for byte in bytes.iter().take(8) {
                let _ = write!(out, "{byte:02x}");
            }
            out.push_str(if bytes.len() > 8 { "… " } else { " " });
            let start = out.len();
            out.push_str(&format_byte_size(bytes.len()));
            start..out.len()
        }
        (RichKind::Geometry, CellValue::Text(text)) => {
            out.push_str("◈ ");
            let mark = 0..out.len();
            out.push_str(&geometry_label(text));
            mark
        }
        _ => 0..0,
    }
}

/// Array items as chips, laid over the painted row.
pub(super) fn array_chips(value: &CellValue) -> Option<AnyElement> {
    match value {
        CellValue::Text(text) => Some(array_inline(&parse_pg_array(text), text)),
        _ => None,
    }
}

/// The button that opens the full value. Only the pointed-at and selected cells
/// have one, so it can stay an element with its own popover.
pub(super) fn expand_button(
    result: &Arc<QueryResult>,
    row: usize,
    column_index: usize,
    json_palette: JsonPalette,
) -> Option<AnyElement> {
    let column = result.columns.get(column_index)?;
    let value = result.rows.get(row)?.get(column_index)?;
    let title = format!("{} · {}", column.name, column.data_type);
    let kind = kind(value, &column.data_type)?;
    let result = Arc::downgrade(result);
    let popover_id = SharedString::from(format!("rich-cell:{row}:{column_index}"));
    let button_id = SharedString::from(format!("rich-cell-expand:{row}:{column_index}"));
    Some(
        Popover::new(popover_id)
            .appearance(false)
            .trigger(
                Button::new(button_id)
                    .icon(Icon::empty().path("icons/expand.svg"))
                    .tooltip("Expand cell")
                    .compact()
                    .ghost()
                    .size(px(15.))
                    .on_click(|_, _, cx| cx.stop_propagation()),
            )
            // Built only while open, from a weak handle: holding the rows here
            // would make the next edit copy all of them.
            .content(move |_, _, _| {
                div().children(viewer(
                    &result,
                    row,
                    column_index,
                    &title,
                    kind,
                    json_palette,
                ))
            })
            .into_any_element(),
    )
}

fn viewer(
    result: &Weak<QueryResult>,
    row: usize,
    column_index: usize,
    title: &str,
    kind: RichKind,
    json_palette: JsonPalette,
) -> Option<impl IntoElement> {
    let result = result.upgrade()?;
    let value = result.rows.get(row)?.get(column_index)?;
    let (raw, expanded) = match (kind, value) {
        (RichKind::Json, CellValue::Json(_)) => (
            String::new(),
            ExpandedValue::Json {
                result: Arc::clone(&result),
                row,
                column: column_index,
            },
        ),
        (RichKind::Bytes, CellValue::Bytes(bytes)) => {
            let mut raw = String::from("\\x");
            for byte in bytes {
                let _ = write!(raw, "{byte:02x}");
            }
            (raw, ExpandedValue::Bytes(bytes.clone()))
        }
        (RichKind::Array, CellValue::Text(text)) => {
            (text.clone(), ExpandedValue::Array(parse_pg_array(text)))
        }
        (_, CellValue::Text(text)) => (text.clone(), ExpandedValue::Geometry(text.clone())),
        _ => return None,
    };
    Some(rich_popover(title.to_owned(), raw, expanded, json_palette))
}

/// Upper bound for the expanded viewer; Copy still yields the full value.
const EXPANDED_JSON_LIMIT: usize = 64 * 1024;

fn rich_popover(
    title: String,
    raw: String,
    value: ExpandedValue,
    json_palette: JsonPalette,
) -> impl IntoElement {
    let (width, max_height) = match value {
        ExpandedValue::Json { .. } => (px(560.), px(520.)),
        _ => (px(420.), px(420.)),
    };
    let copy = match &value {
        ExpandedValue::Json {
            result,
            row,
            column,
        } => json_cell(result, *row, *column)
            .map(ToString::to_string)
            .unwrap_or_default(),
        _ => raw,
    };
    div()
        .w(width)
        .max_h(max_height)
        .flex()
        .flex_col()
        .rounded(px(6.))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .shadow_lg()
        .overflow_hidden()
        .text_size(px(12.))
        .text_color(FG_SECONDARY)
        .child(
            div()
                .h(px(28.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .border_b_1()
                .border_color(BORDER_DIVIDER)
                .bg(PANEL_RAISED)
                .text_size(px(11.))
                .text_color(FG_MUTED)
                .child(div().min_w_0().truncate().child(title.to_lowercase()))
                .child(
                    Button::new("copy-rich-cell")
                        .label("Copy")
                        .compact()
                        .outline()
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                        }),
                ),
        )
        .child(
            div()
                .min_h_0()
                .overflow_scrollbar()
                .p_2()
                .child(expanded_content(value, json_palette)),
        )
}

fn expanded_content(value: ExpandedValue, json_palette: JsonPalette) -> AnyElement {
    match value {
        ExpandedValue::Json {
            result,
            row,
            column,
        } => div()
            .font_family(crate::theme::mono_font())
            .text_size(px(12.5))
            .line_height(px(19.))
            .text_color(FG_SECONDARY)
            .whitespace_nowrap()
            .children(
                json_cell(&result, row, column)
                    .map(|json| {
                        highlight_json(json, JsonLayout::Pretty, EXPANDED_JSON_LIMIT)
                            .styled_lines(json_palette)
                    })
                    .unwrap_or_default()
                    .into_iter()
                    .map(|line| div().child(line)),
            )
            .into_any_element(),
        ExpandedValue::Array(values) => div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .children(values.into_iter().enumerate().map(|(index, value)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .w(px(24.))
                            .text_align(gpui::TextAlign::Right)
                            .text_size(px(11.))
                            .text_color(FG_MUTED)
                            .child(index.to_string()),
                    )
                    .child(chip(value))
            }))
            .into_any_element(),
        ExpandedValue::Bytes(bytes) => div()
            .font_family(crate::theme::mono_font())
            .line_height(px(18.))
            .children(hex_dump(&bytes).into_iter().map(|line| div().child(line)))
            .into_any_element(),
        ExpandedValue::Geometry(raw) => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .h(px(96.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(BORDER)
                    .bg(INSET)
                    .text_size(px(11.))
                    .text_color(FG_MUTED)
                    .child("Map preview not available yet"),
            )
            .child(
                div()
                    .font_family(crate::theme::mono_font())
                    .text_color(FG)
                    .child(raw),
            )
            .into_any_element(),
    }
}

fn json_cell(result: &QueryResult, row: usize, column: usize) -> Option<&serde_json::Value> {
    match result.rows.get(row)?.get(column)? {
        CellValue::Json(value) => Some(value),
        _ => None,
    }
}

fn array_inline(values: &[String], raw: &str) -> AnyElement {
    if values.is_empty() {
        return div()
            .text_color(FG_MUTED)
            .child(if raw.trim() == "{}" {
                "{ }".to_owned()
            } else {
                raw.to_owned()
            })
            .into_any_element();
    }
    let overflow = values.len().saturating_sub(8);
    div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(3.))
        .children(values.iter().take(8).cloned().map(chip))
        .when(overflow > 0, |element| {
            element.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .text_color(FG_MUTED)
                    .child(format!("+{overflow}")),
            )
        })
        .into_any_element()
}

fn chip(value: String) -> impl IntoElement {
    div()
        .max_w(px(140.))
        .truncate()
        .px(px(5.))
        .rounded(px(3.))
        .border_1()
        .border_color(BORDER_DIVIDER)
        .bg(PANEL_RAISED)
        .text_size(px(11.))
        .child(value)
}

fn is_array_type(data_type: &str) -> bool {
    let ends_with = |suffix: &str| {
        data_type
            .len()
            .checked_sub(suffix.len())
            .and_then(|start| data_type.get(start..))
            .is_some_and(|end| end.eq_ignore_ascii_case(suffix))
    };
    ends_with("[]") || ends_with(" array") || data_type.starts_with('_') && data_type.len() > 1
}

fn parse_pg_array(literal: &str) -> Vec<String> {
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

fn format_byte_size(bytes: usize) -> String {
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

fn hex_dump(bytes: &[u8]) -> Vec<String> {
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

fn is_geometry_type(data_type: &str) -> bool {
    ["geometry", "geography"].iter().any(|kind| {
        data_type
            .get(..kind.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(kind))
    })
}

fn geometry_label(value: &str) -> String {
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
}
