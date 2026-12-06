//! Shared chrome and controls for every overlay.
//!
//! One implementation of the modal frame keeps every dialog on the same
//! metrics: a `#080808 @ 0.72` (`#f6f6f6 @ 0.78` in light) scrim, a 40 pt
//! header, a 44 pt footer band, an 8 pt radius, and a 1 pt border. Buttons,
//! toggles, segmented controls, and fields are built here too, so a control
//! looks and behaves the same in the connection editor and in Settings.

use rune::{El, Icon, ScrollSpec, TextEdit, TextStyle, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use crate::state::CellarApp;
use crate::theme::CellarPalette;

/// Height of a modal header, in points before UI scale.
pub(crate) const HEADER_HEIGHT: f32 = 40.0;
/// Height of a modal footer band, in points before UI scale.
pub(crate) const FOOTER_HEIGHT: f32 = 44.0;
/// Modal corner radius, in points before UI scale.
pub(crate) const MODAL_RADIUS: f32 = 8.0;
/// Height of a form field, in points before UI scale.
pub(crate) const FIELD_HEIGHT: f32 = 26.0;

// ---------------------------------------------------------------------------------------------
// Viewport
// ---------------------------------------------------------------------------------------------

/// The window's logical size, so overlays can top-anchor and clamp themselves
/// exactly as the GPUI client's percentages did.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Viewport {
    pub width: f32,
    pub height: f32,
}

impl Viewport {
    pub(crate) fn new(width: f32, height: f32) -> Self {
        Self {
            width: width.max(420.0),
            height: height.max(400.0),
        }
    }

    /// Distance from the window top to the panel's top edge (GPUI's 8% inset).
    pub(crate) fn top_inset(&self, p: &CellarPalette) -> f32 {
        (self.height * 0.08).max(p.px(20.))
    }

    /// The tallest a panel may grow before it must scroll internally.
    pub(crate) fn max_panel_height(&self, p: &CellarPalette) -> f32 {
        (self.height - self.top_inset(p) - p.px(24.)).max(p.px(240.))
    }

    /// Room left for a panel body once its header and footer are subtracted.
    pub(crate) fn body_height(&self, p: &CellarPalette, band: f32) -> f32 {
        (self.max_panel_height(p) - p.px(HEADER_HEIGHT + FOOTER_HEIGHT) - p.px(band))
            .max(p.px(120.))
    }
}

// ---------------------------------------------------------------------------------------------
// The modal frame
// ---------------------------------------------------------------------------------------------

/// How wide a modal is, and whether its height is pinned.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PanelSize {
    pub width: f32,
    pub height: Option<f32>,
}

impl PanelSize {
    /// Size to content, up to the window's own limit.
    pub(crate) fn auto(width: f32) -> Self {
        Self {
            width,
            height: None,
        }
    }

    /// A pinned height, as Settings and the review dialogs use.
    pub(crate) fn fixed(width: f32, height: f32) -> Self {
        Self {
            width,
            height: Some(height),
        }
    }
}

/// A centred modal: scrim, panel, header, body, footer.
pub(crate) fn panel(
    key: &str,
    p: &CellarPalette,
    vp: Viewport,
    size: PanelSize,
    header: El,
    body: El,
    footer: El,
) -> El {
    // Never let a panel outgrow the window: a narrow one scrolls instead.
    let width = size.width.min((vp.width / p.ui_scale - 32.0).max(320.0));
    let mut shell = col()
        .key(format!("dialog-{key}"))
        .w(p.px(width))
        .min_w(0.0)
        .radius(p.px(MODAL_RADIUS))
        .border(1.0, p.border)
        .border_layout()
        .fill(p.panel)
        .clip_rounded(p.px(MODAL_RADIUS))
        .shadow(p.px(14.), p.px(44.), p.overlay)
        .child(header)
        .child(
            col()
                .key(format!("dialog-{key}-body"))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(body),
        )
        .child(footer);
    if let Some(height) = size.height {
        shell = shell.h(p.px(height));
    } else {
        shell = shell.max_h(vp.max_panel_height(p));
    }
    scrim(key, p, vp, shell)
}

fn scrim(key: &str, p: &CellarPalette, vp: Viewport, shell: El) -> El {
    col()
        .key(format!("overlay-{key}"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .pt(vp.top_inset(p))
        .fill(p.overlay)
        .modal_trap()
        .child(shell)
}

/// The modal title bar: glyph, title, optional middle slot, and a close button.
pub(crate) fn header(
    key: &str,
    title: &str,
    glyph: Option<&'static Icon>,
    middle: Option<El>,
    p: &CellarPalette,
    close: impl Fn(&mut CellarApp) + 'static,
) -> El {
    let mut bar = row()
        .w_full()
        .h(p.px(HEADER_HEIGHT))
        .pl(p.px(14.))
        .pr(p.px(8.))
        .items_center()
        .gap(p.px(8.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .fill(p.panel);
    if let Some(glyph) = glyph {
        bar = bar.child(icon(glyph, p.px(14.)).color(p.accent).a11y_hidden());
    }
    bar = bar.child(
        text(title.to_owned())
            .font(TextStyle::new(p.px(13.5), 600.))
            .color(p.fg),
    );
    if let Some(middle) = middle {
        bar = bar.child(el().h(p.px(14.)).w(1.0).fill(p.border_divider));
        bar = bar.child(middle);
    }
    bar.child(el().grow(1.0)).child(
        row()
            .key(format!("{key}-close"))
            .size(p.px(24.), p.px(24.))
            .center()
            .radius(p.px(4.))
            .hover_fill(p.menu_hover)
            .on_press(move |app: &mut CellarApp| close(app))
            .child(
                icon(&crate::assets::CLOSE, p.px(13.))
                    .color(p.fg_muted)
                    .a11y_hidden(),
            ),
    )
}

/// The footer band every modal shares.
pub(crate) fn footer(actions: El, p: &CellarPalette) -> El {
    row()
        .w_full()
        .h(p.px(FOOTER_HEIGHT))
        .px(p.px(12.))
        .items_center()
        .gap(p.px(8.))
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .fill(p.panel_muted)
        .child(actions)
}

// ---------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------

/// Secondary explanatory copy.
pub(crate) fn label(value: impl Into<String>, p: &CellarPalette) -> El {
    text(value.into())
        .font(TextStyle::new(p.px(12.), 400.))
        .color(p.fg_secondary)
        .wrap()
}

/// Tertiary hint copy: field explanations and empty states.
pub(crate) fn hint(value: impl Into<String>, p: &CellarPalette) -> El {
    text(value.into())
        .font(TextStyle::new(p.px(11.), 400.))
        .color(p.fg_muted)
        .wrap()
}

/// An uppercase section eyebrow.
pub(crate) fn section_label(value: impl Into<String>, p: &CellarPalette) -> El {
    text(value.into())
        .font(TextStyle::new(p.px(10.5), 600.))
        .color(p.fg_muted)
        .text_case(rune::TextCase::Uppercase)
}

/// A sentence in a status colour, wrapped for multi-line errors.
pub(crate) fn status_line(value: impl Into<String>, color: rune::Color, p: &CellarPalette) -> El {
    text(value.into())
        .font(TextStyle::new(p.px(12.), 400.).lh(p.px(18.)))
        .color(color)
        .wrap()
}

/// A read-only value in the monospace face.
pub(crate) fn mono(value: impl Into<String>, p: &CellarPalette) -> El {
    text(value.into())
        .font(TextStyle::new(p.px(12.), 400.).mono())
        .color(p.fg)
}

pub(crate) fn divider(p: &CellarPalette) -> El {
    crate::widgets::divider(p)
}

// ---------------------------------------------------------------------------------------------
// Fields
// ---------------------------------------------------------------------------------------------

/// The `label + hint` column plus the content of one form row.
pub(crate) fn form_row(
    label_text: &'static str,
    hint_text: Option<&'static str>,
    p: &CellarPalette,
    content: El,
) -> El {
    let mut caption = col().w(p.px(110.)).gap(p.px(1.)).pt(p.px(2.)).child(
        text(label_text)
            .font(TextStyle::new(p.px(12.), 500.))
            .color(p.fg_secondary),
    );
    if let Some(hint_text) = hint_text {
        caption = caption.child(hint(hint_text, p));
    }
    row()
        .w_full()
        .min_h(p.px(24.))
        .items_center()
        .gap(p.px(12.))
        .child(caption)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .gap(p.px(6.))
                .child(content),
        )
}

/// A single-line text input with the modal metric.
pub(crate) fn input(
    edit: &TextEdit,
    placeholder: impl Into<String>,
    mono: bool,
    p: &CellarPalette,
) -> TextInput {
    let style = if mono {
        TextStyle::new(p.px(12.), 400.).mono()
    } else {
        TextStyle::new(p.px(12.5), 400.)
    };
    TextInput::new(edit)
        .placeholder(placeholder)
        .plain()
        .width(None)
        .height(p.px(FIELD_HEIGHT))
        .text_style(style)
        .selection_color(p.selection)
}

/// The bordered box a plain input sits in.
pub(crate) fn field_box(inner: El, p: &CellarPalette) -> El {
    row()
        .h(p.px(FIELD_HEIGHT))
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .radius(p.px(4.))
        .border(1.0, p.border)
        .fill(p.inset)
        .child(inner)
}

/// A read-only value that reads like a disabled field rather than a fake input.
pub(crate) fn value_box(value: impl Into<String>, p: &CellarPalette) -> El {
    let value = value.into();
    row()
        .h(p.px(FIELD_HEIGHT))
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .px(p.px(7.))
        .radius(p.px(4.))
        .border(1.0, p.border)
        .fill(p.inset)
        .child(
            text(if value.is_empty() {
                "—".to_owned()
            } else {
                value
            })
            .font(TextStyle::new(p.px(12.), 400.))
            .color(p.fg),
        )
}

/// A monospace block: SQL previews, fingerprints, and generated statements.
pub(crate) fn code_block(
    value: impl Into<String>,
    height: Option<f32>,
    p: &CellarPalette,
    k: &Kit,
) -> El {
    let mut block = col()
        .w_full()
        .padding(p.px(8.))
        .radius(p.px(4.))
        .border(1.0, p.border)
        .fill(p.inset);
    if let Some(height) = height {
        block = block.h(p.px(height));
    }
    block
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(text(value.into()).font(k.ty.mono).color(p.fg))
}

// ---------------------------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------------------------

/// Which surface a footer or inline button paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonKind {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

/// A 26 pt action button. Callers attach `on_press` only when it is enabled, so
/// a disabled control can never accept a click.
pub(crate) fn button(
    key: impl Into<String>,
    label_text: impl Into<String>,
    kind: ButtonKind,
    enabled: bool,
    p: &CellarPalette,
) -> El {
    let (fill, ink, border) = match kind {
        ButtonKind::Primary => (p.accent, p.accent_fg, p.accent),
        ButtonKind::Danger => (p.prod, p.accent_fg, p.prod),
        ButtonKind::Secondary => (p.panel, p.fg_secondary, p.border),
        ButtonKind::Ghost => (p.panel, p.fg_muted, p.panel),
    };
    let hover = match kind {
        ButtonKind::Primary | ButtonKind::Danger => p.menu_hover,
        ButtonKind::Secondary => p.panel_raised,
        ButtonKind::Ghost => p.menu_hover,
    };
    row()
        .key(key)
        .h(p.px(26.))
        .px(p.px(10.))
        .center()
        .gap(p.px(5.))
        .radius(p.px(4.))
        .border(1.0, border)
        .fill(fill)
        .hover_fill(hover)
        .opacity(if enabled { 1.0 } else { 0.4 })
        .child(
            text(label_text)
                .font(TextStyle::new(p.px(12.), 500.))
                .color(ink),
        )
}

/// Attach a press handler only when the control is enabled.
pub(crate) fn press_if(
    enabled: bool,
    element: El,
    handler: impl Fn(&mut CellarApp) + 'static,
) -> El {
    if enabled {
        element.on_press(handler)
    } else {
        element
    }
}

/// Attach a transaction handler only when the control is enabled.
pub(crate) fn press_tx_if(
    enabled: bool,
    element: El,
    handler: impl Fn(&mut CellarApp, &mut rune::Tx) + 'static,
) -> El {
    if enabled {
        element.on_press_tx(handler)
    } else {
        element
    }
}

/// A bare icon button for dense rows.
pub(crate) fn icon_action(
    key: impl Into<String>,
    glyph: &'static Icon,
    colour: rune::Color,
    p: &CellarPalette,
) -> El {
    row()
        .key(key)
        .size(p.px(22.), p.px(22.))
        .center()
        .radius(p.px(4.))
        .hover_fill(p.menu_hover)
        .child(icon(glyph, p.px(12.)).color(colour).a11y_hidden())
}

// ---------------------------------------------------------------------------------------------
// Toggles and segmented controls
// ---------------------------------------------------------------------------------------------

/// A 28 × 16 switch, matching the GPUI connection editor and Settings.
pub(crate) fn toggle(key: impl Into<String>, on: bool, p: &CellarPalette) -> El {
    row()
        .key(key)
        .w(p.px(28.))
        .h(p.px(16.))
        .radius(p.px(10.))
        .fill(if on { p.accent } else { p.panel_raised })
        .child(
            col()
                .absolute(p.px(if on { 14. } else { 2. }), p.px(2.))
                .size(p.px(12.), p.px(12.))
                .radius(p.px(6.))
                .fill(if on { p.accent_fg } else { p.fg_muted }),
        )
}

/// One option in a segmented control.
pub(crate) fn segment(
    key: impl Into<String>,
    label_text: impl Into<String>,
    active: bool,
    p: &CellarPalette,
) -> El {
    row()
        .key(key)
        .h(p.px(20.))
        .px(p.px(10.))
        .center()
        .radius(p.px(3.))
        .fill(if active { p.panel_raised } else { p.inset })
        .child(
            text(label_text)
                .font(TextStyle::new(p.px(12.), if active { 500. } else { 400. }))
                .color(if active { p.fg } else { p.fg_tertiary }),
        )
}

/// The bordered track a segmented control sits in.
pub(crate) fn segment_track(p: &CellarPalette) -> El {
    row()
        .gap(1.0)
        .radius(p.px(4.))
        .border(1.0, p.border)
        .fill(p.inset)
        .padding(p.px(2.))
}

/// A settings-style row of mutually exclusive segments.
pub(crate) fn segments(
    key: &str,
    options: &[(&'static str, &'static str)],
    current: &str,
    p: &CellarPalette,
    choose: impl Fn(&mut CellarApp, &'static str) + Clone + 'static,
) -> El {
    let mut track = segment_track(p);
    for (value, label_text) in options {
        let value = *value;
        let choose = choose.clone();
        track = track.child(
            segment(format!("{key}-{value}"), *label_text, current == value, p)
                .on_press(move |app: &mut CellarApp| choose(app, value)),
        );
    }
    track
}

/// A colour swatch; the active one gets a ring in the foreground colour.
pub(crate) fn swatch(key: impl Into<String>, hex: &str, active: bool, p: &CellarPalette) -> El {
    let colour = parse_hex(hex).unwrap_or(p.accent);
    row()
        .key(key)
        .size(p.px(18.), p.px(18.))
        .radius(p.px(4.))
        .border(
            if active { 2.0 } else { 1.0 },
            if active { p.fg } else { p.border },
        )
        .fill(colour)
}

/// A `#rrggbb` string as a colour, or `None`.
pub(crate) fn parse_hex(value: &str) -> Option<rune::Color> {
    let hex = value.strip_prefix('#')?;
    (hex.len() == 6)
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
        .map(|rgb| rune::Color {
            r: ((rgb >> 16) & 255) as f32 / 255.0,
            g: ((rgb >> 8) & 255) as f32 / 255.0,
            b: (rgb & 255) as f32 / 255.0,
            a: 1.0,
        })
}

// ---------------------------------------------------------------------------------------------
// Small composite pieces
// ---------------------------------------------------------------------------------------------

/// A tab strip: an underline marks the active tab.
pub(crate) fn tab_strip(p: &CellarPalette) -> El {
    row()
        .w_full()
        .gap(p.px(2.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
}

/// One tab: icon, label, optional accent dot.
pub(crate) fn tab(
    key: impl Into<String>,
    glyph: &'static Icon,
    label_text: &'static str,
    active: bool,
    dot: bool,
    p: &CellarPalette,
) -> El {
    let mut tab = row()
        .key(key)
        .h(p.px(26.))
        .px(p.px(10.))
        .items_center()
        .gap(p.px(6.))
        .border_sides(
            [0.0, 0.0, 1.0, 0.0],
            if active { p.accent } else { p.panel },
        )
        .child(icon(glyph, p.px(11.)).color(if active { p.accent } else { p.fg_tertiary }))
        .child(
            text(label_text)
                .font(TextStyle::new(p.px(12.), if active { 500. } else { 400. }))
                .color(if active { p.accent } else { p.fg_tertiary }),
        );
    if dot {
        tab = tab.child(
            el().size(p.px(5.), p.px(5.))
                .radius(p.px(3.))
                .fill(p.accent),
        );
    }
    tab
}

/// A keycap, for shortcut hints.
pub(crate) fn keycap(label: impl Into<String>, p: &CellarPalette) -> El {
    crate::widgets::keycap(label, p)
}

/// A compact status pill.
pub(crate) fn pill(
    value: impl Into<String>,
    fg: rune::Color,
    bg: rune::Color,
    p: &CellarPalette,
) -> El {
    crate::widgets::status_pill(value, fg, bg, p)
}

/// A row of keycaps.
pub(crate) fn keycaps(keys: &[&'static str], p: &CellarPalette) -> El {
    let mut caps = row().gap(p.px(2.));
    for key in keys {
        caps = caps.child(keycap(*key, p));
    }
    caps
}

/// An empty-state line centred in a results area.
pub(crate) fn empty_state(value: impl Into<String>, p: &CellarPalette) -> El {
    row().w_full().py(p.px(20.)).center().child(
        text(value.into())
            .font(TextStyle::new(p.px(12.), 400.))
            .color(p.fg_muted),
    )
}

/// A scrolling list viewport with the standard inset.
pub(crate) fn list(max_height: f32, p: &CellarPalette, content: El) -> El {
    col()
        .w_full()
        .max_h(p.px(max_height))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(content)
}

// ---------------------------------------------------------------------------------------------
// Choice cycler
// ---------------------------------------------------------------------------------------------

/// A cycler for a small fixed list: `‹ value ›`. It keeps a dialog dense where a
/// full menu or a grid of segments would not fit.
pub(crate) fn cycler(
    key: &'static str,
    index: usize,
    labels: &[&str],
    p: &CellarPalette,
    choose: impl Fn(&mut CellarApp, usize) + Clone + 'static,
) -> El {
    let len = labels.len();
    let display = labels
        .get(index)
        .copied()
        .or_else(|| labels.first().copied())
        .unwrap_or("—");
    let back = choose.clone();
    let forward = choose;
    row()
        .items_center()
        .gap(p.px(4.))
        .child(
            icon_action(
                format!("{key}-prev"),
                &crate::assets::CHEVRON_LEFT,
                p.fg_muted,
                p,
            )
            .on_press(move |app: &mut CellarApp| {
                back(app, (index + len.saturating_sub(1)) % len.max(1));
            }),
        )
        .child(
            row()
                .key(format!("{key}-value"))
                .min_w(p.px(150.))
                .h(p.px(FIELD_HEIGHT))
                .px(p.px(8.))
                .items_center()
                .radius(p.px(4.))
                .border(1.0, p.border)
                .fill(p.inset)
                .child(
                    text(display.to_owned())
                        .font(TextStyle::new(p.px(12.), 400.).mono())
                        .color(p.fg),
                ),
        )
        .child(
            icon_action(
                format!("{key}-next"),
                &crate::assets::CHEVRON_RIGHT,
                p.fg_muted,
                p,
            )
            .on_press(move |app: &mut CellarApp| {
                forward(app, (index + 1) % len.max(1));
            }),
        )
}
