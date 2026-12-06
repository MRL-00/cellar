//! Rich cell viewers: the JSON syntax-highlighted tree, the bytea hex dump, the
//! Postgres array list, and the geometry summary. Each is anchored to the cell
//! that opened it through a Rune popover.

use rune::{El, ScrollSpec, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Placement, Popover, body_text};

use cellar_app_core::grid::json::{JsonLayout, highlight_json};
use cellar_app_core::grid::rich_format::{
    EXPANDED_JSON_LIMIT, format_byte_size, hex_dump, parse_pg_array,
};
use cellar_app_core::grid::selection_helpers::CellPosition;
use cellar_core::value::CellValue;

use crate::assets::{CLOSE, COPY};
use crate::state::CellarApp;
use crate::theme::CellarPalette;

use super::cell::{CellCtx, RichKind, classify, json_color};
use super::extras;
use super::util::grid_mut;

/// Wraps a cell's content in its rich viewer when the state says it is open.
pub fn attach(ctx: &CellCtx<'_>, position: CellPosition, trigger: El, open: bool) -> El {
    if !open {
        return trigger;
    }
    let p = ctx.palette();
    let key = ctx.key.to_owned();
    let spec = format!("{}-rich-{}-{}", ctx.key, position.row, position.column);
    let title = format!(
        "{} · {}",
        ctx.grid
            .columns
            .get(position.column)
            .map_or("", |column| column.name.as_str()),
        ctx.data_type(position.column)
    )
    .to_lowercase();
    let copy = copy_text(ctx, position);
    let close_key = format!("{spec}-close");
    let body = body(ctx, position, p);
    let mut layers = Vec::new();
    let title_key = key.clone();
    let popover = Popover::new(spec)
        .trigger(trigger)
        .open(true)
        .placement(Placement::BottomStart)
        .min_width(p.px(380.))
        .max_width(p.px(620.))
        .padding(0.0)
        .on_close_tx(move |app: &mut CellarApp, _tx| {
            if let Some(grid) = grid_mut(app, &title_key) {
                grid.rich_popover = None;
            }
        })
        .child(header(ctx, position, &title, &copy, &close_key, p))
        .child(body);
    let trigger = popover.build(ctx.kit(), &mut layers);
    for layer in layers {
        extras::push_layer(ctx.key, layer);
    }
    trigger
}

fn header(
    ctx: &CellCtx<'_>,
    position: CellPosition,
    title: &str,
    copy: &str,
    close_key: &str,
    p: &CellarPalette,
) -> El {
    let copy_text = copy.to_owned();
    let close_id = close_key.to_owned();
    let close_action = close_key.to_owned();
    let edit_key = ctx.key.to_owned();
    let edit_close = ctx.key.to_owned();
    row()
        .key("header")
        .w_full()
        .h(p.px(28.))
        .items_center()
        .justify_between()
        .gap(p.px(6.))
        .px(p.px(8.))
        .fill(p.panel_raised)
        .border(1.0, p.border_divider)
        .child(
            text(title.to_owned())
                .font(TextStyle::new(p.px(11.), 500.))
                .color(p.fg_muted)
                .truncate(),
        )
        .child(
            row()
                .items_center()
                .gap(p.px(4.))
                .child(
                    row()
                        .key("rich-copy")
                        .h(p.px(18.))
                        .px(p.px(6.))
                        .items_center()
                        .gap(p.px(4.))
                        .radius(p.px(3.))
                        .border(1.0, p.border)
                        .hover_fill(p.menu_hover)
                        .cursor(rune::Cursor::Pointer)
                        .on_press_tx(move |_app: &mut CellarApp, tx: &mut Tx| {
                            tx.copy(copy_text.clone());
                        })
                        .child(icon(&COPY, p.px(10.)).color(p.fg_muted).a11y_hidden())
                        .child(
                            text("Copy")
                                .font(TextStyle::new(p.px(11.), 400.))
                                .color(p.fg_secondary),
                        ),
                )
                .children(ctx.editable.then(|| {
                    row()
                        .key("rich-edit")
                        .h(p.px(18.))
                        .px(p.px(6.))
                        .items_center()
                        .gap(p.px(4.))
                        .radius(p.px(3.))
                        .border(1.0, p.border)
                        .hover_fill(p.menu_hover)
                        .cursor(rune::Cursor::Pointer)
                        .on_press_tx(move |app: &mut CellarApp, tx: &mut Tx| {
                            if let Some(grid) = grid_mut(app, &edit_close) {
                                grid.rich_popover = None;
                            }
                            super::editing::begin_edit(app, &edit_key, position, None, tx);
                        })
                        .child(
                            text("Edit")
                                .font(TextStyle::new(p.px(11.), 400.))
                                .color(p.fg_secondary),
                        )
                }))
                .child(
                    row()
                        .key(close_id)
                        .size(p.px(18.), p.px(18.))
                        .center()
                        .radius(p.px(3.))
                        .hover_fill(p.menu_hover)
                        .on_press_tx(move |app: &mut CellarApp, _tx| {
                            if let Some(grid) = grid_mut(app, &close_action) {
                                grid.rich_popover = None;
                            }
                        })
                        .child(icon(&CLOSE, p.px(10.)).color(p.fg_muted).a11y_hidden()),
                ),
        )
}

fn copy_text(ctx: &CellCtx<'_>, position: CellPosition) -> String {
    match ctx.value(position.row, position.column) {
        Some(CellValue::Json(value)) => value.to_string(),
        Some(CellValue::Bytes(bytes)) => bytes.iter().map(|byte| format!("{byte:02x}")).fold(
            String::from("\\x"),
            |mut text, byte| {
                text.push_str(&byte);
                text
            },
        ),
        Some(CellValue::Text(text)) => text.clone(),
        Some(value) => cellar_app_core::grid::row_format::cell_text(value, "NULL"),
        None => String::new(),
    }
}

fn body(ctx: &CellCtx<'_>, position: CellPosition, p: &CellarPalette) -> El {
    let mono = TextStyle::new(p.px(12.), 400.).mono().lh(p.px(18.));
    let value = ctx.value(position.row, position.column);
    let kind = value.and_then(|value| classify(value, ctx.data_type(position.column)));
    let inner = match (kind, value) {
        (Some(RichKind::Json), Some(CellValue::Json(value))) => {
            let highlighted = highlight_json(value, JsonLayout::Pretty, EXPANDED_JSON_LIMIT);
            let mut lines = col().key("json").gap(0.0).w_full();
            for (index, (line, spans)) in highlighted.lines().into_iter().enumerate() {
                let mut line_el = row()
                    .key(format!("json-line-{index}"))
                    .h(p.px(18.))
                    .w_full()
                    .items_center();
                if spans.is_empty() {
                    line_el = line_el.child(
                        text(if line.is_empty() {
                            " ".to_owned()
                        } else {
                            line
                        })
                        .font(mono)
                        .color(p.fg_secondary)
                        .nowrap(),
                    );
                } else {
                    let mut spans_row = row().items_center().gap(0.0);
                    for (range, token) in spans {
                        let slice = line.get(range.clone()).unwrap_or_default().to_owned();
                        if slice.is_empty() {
                            continue;
                        }
                        spans_row = spans_row
                            .child(text(slice).font(mono).color(json_color(token, p)).nowrap());
                    }
                    line_el = line_el.child(spans_row);
                }
                lines = lines.child(line_el);
            }
            lines
        }
        (Some(RichKind::Bytes { .. }), Some(CellValue::Bytes(bytes))) => {
            let mut dump = col().key("dump").gap(0.0).w_full();
            for (index, line) in hex_dump(bytes).into_iter().enumerate() {
                dump = dump.child(
                    row()
                        .key(format!("dump-{index}"))
                        .h(p.px(18.))
                        .items_center()
                        .child(text(line).font(mono).color(p.fg_secondary).nowrap()),
                );
            }
            dump.child(
                row().h(p.px(22.)).items_center().child(
                    text(format!("{} bytes", format_byte_size(bytes.len())))
                        .font(TextStyle::new(p.px(11.), 400.).mono())
                        .color(p.fg_muted),
                ),
            )
        }
        (Some(RichKind::Array { raw, .. }), _) => {
            let values = parse_pg_array(&raw);
            if values.is_empty() {
                col().child(body_text(ctx.kit(), raw))
            } else {
                let mut list = col().key("array").gap(p.px(3.)).w_full();
                for (index, value) in values.into_iter().enumerate() {
                    list = list.child(
                        row()
                            .key(format!("array-{index}"))
                            .items_center()
                            .gap(p.px(6.))
                            .child(
                                el().w(p.px(28.)).child(
                                    text(index.to_string())
                                        .font(mono)
                                        .color(p.fg_muted)
                                        .align(rune::Align::End),
                                ),
                            )
                            .child(array_chip(value, p)),
                    );
                }
                list
            }
        }
        (Some(RichKind::Geometry { .. }), Some(CellValue::Text(raw))) => col()
            .key("geometry")
            .gap(p.px(8.))
            .w_full()
            .child(
                row()
                    .h(p.px(96.))
                    .w_full()
                    .center()
                    .radius(p.px(4.))
                    .border(1.0, p.border)
                    .fill(p.inset)
                    .child(
                        text("Map preview not available yet")
                            .font(TextStyle::new(p.px(11.), 400.))
                            .color(p.fg_muted),
                    ),
            )
            .child(text(raw).font(mono).color(p.fg).wrap()),
        (_, Some(value)) => col().child(
            text(cellar_app_core::grid::row_format::cell_text(value, "NULL"))
                .font(mono)
                .color(p.fg_secondary)
                .wrap(),
        ),
        (_, None) => el(),
    };
    let _ = p;
    col()
        .key("body")
        .w_full()
        .max_h(p.px(420.))
        .padding(p.px(10.))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(inner)
}

fn array_chip(value: String, p: &CellarPalette) -> El {
    row()
        .max_w(p.px(360.))
        .px(p.px(5.))
        .py(p.px(1.))
        .radius(p.px(3.))
        .border(1.0, p.border_divider)
        .fill(p.panel_raised)
        .child(
            text(value)
                .font(TextStyle::new(p.px(11.), 400.).mono())
                .color(p.fg_secondary)
                .truncate(),
        )
}
