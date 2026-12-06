//! Buttons, switches, segmented tracks, swatches, and the choice cycler.
//!
//! Split out of [`super::ui`] so the modal frame stays inside the repository's
//! file-size budget; `ui` re-exports everything here, so a dialog still writes
//! `ui::button(...)` and `ui::segments(...)`.

use rune::{El, Icon, TextStyle, col, icon, row, text};

use super::ui::FIELD_HEIGHT;
use crate::state::CellarApp;
use crate::theme::CellarPalette;

// ---------------------------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------------------------

/// Which surface a footer or inline button paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonKind {
    Primary,
    Secondary,
    Danger,
    /// A red stroke on the panel, as the AI section's Clear / Revoke controls
    /// are drawn: destructive, but not the dialog's own confirm.
    DangerOutline,
    Ghost,
}

/// A 26 pt action button. Callers attach `on_press` only when it is enabled, so
/// a disabled control can never accept a click. Secondary and ghost buttons keep
/// the panel fill transparent and lean on a `border_strong` hairline, so they
/// read the same on a panel, on a footer band, and on a raised card.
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
        ButtonKind::DangerOutline => (rune::Color::TRANSPARENT, p.prod, p.prod),
        ButtonKind::Secondary => (rune::Color::TRANSPARENT, p.fg_secondary, p.border_strong),
        ButtonKind::Ghost => (
            rune::Color::TRANSPARENT,
            p.fg_muted,
            rune::Color::TRANSPARENT,
        ),
    };
    let hover = match kind {
        // Toward the foreground: a fill that brightens on dark accents, as the
        // GPUI client's hover-bright does.
        ButtonKind::Primary | ButtonKind::Danger => p.fg.alpha(0.12),
        ButtonKind::DangerOutline => p.delete_soft,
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

/// An action button with a leading glyph, as the footers draw Test / Save /
/// Commit / Done in the GPUI client.
pub(crate) fn button_icon(
    key: impl Into<String>,
    glyph: &'static Icon,
    label_text: impl Into<String>,
    kind: ButtonKind,
    enabled: bool,
    p: &CellarPalette,
) -> El {
    let (fill, ink, border) = match kind {
        ButtonKind::Primary => (p.accent, p.accent_fg, p.accent),
        ButtonKind::Danger => (p.prod, p.accent_fg, p.prod),
        ButtonKind::DangerOutline => (rune::Color::TRANSPARENT, p.prod, p.prod),
        ButtonKind::Secondary => (rune::Color::TRANSPARENT, p.fg_secondary, p.border_strong),
        ButtonKind::Ghost => (
            rune::Color::TRANSPARENT,
            p.fg_muted,
            rune::Color::TRANSPARENT,
        ),
    };
    let hover = match kind {
        // Toward the foreground: a fill that brightens on dark accents, as the
        // GPUI client's hover-bright does.
        ButtonKind::Primary | ButtonKind::Danger => p.fg.alpha(0.12),
        ButtonKind::DangerOutline => p.delete_soft,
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
        .child(icon(glyph, p.px(11.)).color(ink).a11y_hidden())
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
        .border(1.0, p.border_strong)
        .hover_fill(p.panel_raised)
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

/// A colour swatch; the active one gets a ring in the foreground colour, and a
/// visible hairline so a swatch never floats borderless on the panel.
pub(crate) fn swatch(key: impl Into<String>, hex: &str, active: bool, p: &CellarPalette) -> El {
    let colour = parse_hex(hex).unwrap_or(p.accent);
    row()
        .key(key)
        .size(p.px(18.), p.px(18.))
        .radius(p.px(4.))
        .border(
            if active { 2.0 } else { 1.0 },
            if active { p.fg } else { p.border_strong },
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
                .border(1.0, p.border_strong)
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
