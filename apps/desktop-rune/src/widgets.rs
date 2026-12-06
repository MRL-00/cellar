use rune::{Color, El, Icon, TextEdit, TextStyle, el, icon, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, ScrollBar, ScrollBarStyle,
    Select, SelectAppearance, SplitPane, TextInput,
};

use crate::assets::CELLAR_MARK;
use crate::theme::CellarPalette;

pub fn primary_button(label: impl Into<String>) -> Button {
    compact_button(label, ButtonVariant::Submit)
}

pub fn ghost_button(label: impl Into<String>) -> Button {
    compact_button(label, ButtonVariant::Ghost)
}

pub fn danger_button(label: impl Into<String>) -> Button {
    compact_button(label, ButtonVariant::Danger)
}

fn compact_button(label: impl Into<String>, variant: ButtonVariant) -> Button {
    Button::new(label)
        .variant(variant)
        .control_size(ControlSize::Regular)
}

pub fn icon_button(label: impl Into<String>, glyph: &'static Icon) -> IconButton {
    IconButton::new(glyph)
        .label(label)
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
}

pub fn keycap(label: impl Into<String>, p: &CellarPalette) -> El {
    row()
        .min_w(p.px(16.))
        .h(p.px(16.))
        .px(p.px(4.))
        .center()
        .radius(p.px(3.))
        .border(1., p.border)
        .fill(p.panel_raised)
        .child(
            text(label)
                .font(TextStyle::new(p.px(11.), 400.).mono())
                .color(p.fg_muted),
        )
}

pub fn status_pill(label: impl Into<String>, fg: Color, bg: Color, p: &CellarPalette) -> El {
    row()
        .h(p.px(18.))
        .px(p.px(6.))
        .center()
        .radius(p.px(4.))
        .fill(bg)
        .child(text(label).font(TextStyle::new(p.px(11.), 500.)).color(fg))
}

pub fn prod_badge(p: &CellarPalette) -> El {
    status_pill("PROD", p.prod, p.delete_soft, p)
}

pub fn section_header(label: impl Into<String>, p: &CellarPalette) -> El {
    row()
        .w_full()
        .h(p.row_height)
        .items_center()
        .px(p.px(10.))
        .child(
            text(label)
                .font(TextStyle::new(p.px(11.), 600.))
                .color(p.fg_tertiary),
        )
}

pub fn divider(p: &CellarPalette) -> El {
    el().w_full().h(1.).fill(p.border_divider).a11y_hidden()
}

pub fn compact_input(edit: &TextEdit, label: impl Into<String>, p: &CellarPalette) -> TextInput {
    TextInput::new(edit)
        .label(label)
        .plain()
        .width(None)
        .height(p.row_height)
        .text_style(TextStyle::new(p.px(13.), 400.).lh(p.px(18.)))
        .selection_color(p.selection)
}

pub fn compact_select(key: impl Into<String>, options: &[impl AsRef<str>]) -> Select {
    Select::new(key, options).appearance(SelectAppearance::Inline)
}

pub fn hero_mark(p: &CellarPalette) -> El {
    icon(&CELLAR_MARK, p.px(48.)).color(p.accent).a11y_hidden()
}

pub fn scrollbar(viewport: El, p: &CellarPalette) -> El {
    viewport.scroll_bar_styled(
        ScrollBarStyle::native(p.border_strong, p.fg_muted)
            .width(p.px(4.))
            .hover_width(p.px(8.)),
    )
}

pub fn panel_resize_handle(
    split: SplitPane,
    label: impl Into<String>,
    p: &CellarPalette,
) -> SplitPane {
    split
        .label(label)
        .tab_stop(true)
        .divider_width(1.)
        .divider_color(p.border_divider)
        .active_color(p.accent)
        .handle_size(p.px(6.))
}
