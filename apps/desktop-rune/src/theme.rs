use rune::color::{srgb_decode, srgb_encode};
use rune::{Color, TextStyle};
use rune_kit::{Kit, Palette, PopupRowMetrics, StateColors, TextAreaMetrics};

use crate::assets;

pub const SANS_FAMILY: &str = "SF Pro Text, Inter";
pub const MONO_FAMILY: &str = "JetBrains Mono";
pub const DEFAULT_ACCENT: &str = "#a78bfa";
pub const DEFAULT_FONT_SIZE: f32 = 13.5;
pub const MIN_FONT_SIZE: f32 = 10.;
pub const MAX_FONT_SIZE: f32 = 22.;

pub struct CellarTheme {
    pub kit: Kit,
    pub palette: CellarPalette,
    pub dark: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CellarPalette {
    pub bg: Color,
    pub inset: Color,
    pub panel: Color,
    pub panel_muted: Color,
    pub panel_raised: Color,
    pub border: Color,
    pub border_strong: Color,
    pub border_divider: Color,
    pub border_separator: Color,
    pub grid_line: Color,
    pub fg: Color,
    pub fg_secondary: Color,
    pub fg_tertiary: Color,
    pub fg_muted: Color,
    pub fg_disabled: Color,
    pub insert: Color,
    pub insert_soft: Color,
    pub update_soft: Color,
    pub delete_soft: Color,
    pub accent: Color,
    pub accent_fg: Color,
    pub accent_soft: Color,
    pub prod: Color,
    pub warn: Color,
    pub warn_soft: Color,
    pub selection: Color,
    pub menu_hover: Color,
    pub overlay: Color,
    pub syntax_keyword: Color,
    pub ui_scale: f32,
    pub row_height: f32,
    pub tab_height: f32,
}

impl CellarTheme {
    pub fn new(
        dark: bool,
        accent_hex: &str,
        font_size_px: f32,
        compact: bool,
        mono_family: &str,
    ) -> Self {
        let (kit, palette) = cellar_kit(dark, accent_hex, font_size_px, compact, mono_family);
        Self { kit, palette, dark }
    }

    pub fn dark() -> Self {
        Self::new(true, DEFAULT_ACCENT, DEFAULT_FONT_SIZE, true, MONO_FAMILY)
    }

    pub fn light() -> Self {
        Self::new(false, DEFAULT_ACCENT, DEFAULT_FONT_SIZE, true, MONO_FAMILY)
    }

    /// System appearance, as reported by `Cx::system_dark()` on view construction.
    pub fn for_system(system_dark: bool) -> Self {
        Self::new(
            system_dark,
            DEFAULT_ACCENT,
            DEFAULT_FONT_SIZE,
            true,
            MONO_FAMILY,
        )
    }
}

impl Default for CellarTheme {
    fn default() -> Self {
        Self::dark()
    }
}

impl CellarPalette {
    pub fn px(&self, points: f32) -> f32 {
        points * self.ui_scale
    }
}

fn rgb(hex: u32) -> Color {
    let channel = |shift: u32| srgb_decode(((hex >> shift) & 255) as f32 / 255.);
    Color {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.,
    }
}

pub fn visible_accent(mut value: u32, dark: bool) -> Color {
    let background: f32 = if dark { 0.006 } else { 0.92 };
    let target = if dark { 255. } else { 0. };
    for _ in 0..12 {
        let luminance = rgb(value).luminance();
        if (luminance.max(background) + 0.05) / (luminance.min(background) + 0.05) >= 2.2 {
            break;
        }
        let step = |shift: u32| {
            let channel = ((value >> shift) & 255) as f32;
            (channel + (target - channel) * 0.12).round() as u32
        };
        value = step(16) << 16 | step(8) << 8 | step(0);
    }
    rgb(value)
}

pub fn opaque_over(base: Color, tint: Color) -> Color {
    let mix =
        |base, top| srgb_decode(srgb_encode(top) * tint.a + srgb_encode(base) * (1. - tint.a));
    Color {
        r: mix(base.r, tint.r),
        g: mix(base.g, tint.g),
        b: mix(base.b, tint.b),
        a: 1.,
    }
}

pub fn cellar_kit(
    dark: bool,
    accent_hex: &str,
    font_size_px: f32,
    compact: bool,
    mono_family: &str,
) -> (Kit, CellarPalette) {
    let hex = accent_hex.strip_prefix('#').unwrap_or(accent_hex);
    let accent = visible_accent(
        (hex.len() == 6)
            .then(|| u32::from_str_radix(hex, 16).ok())
            .flatten()
            .unwrap_or(0xa78bfa),
        dark,
    );
    let ui_scale = (font_size_px / 13.).clamp(MIN_FONT_SIZE / 13., MAX_FONT_SIZE / 13.);
    let pair = |d, l| rgb(if dark { d } else { l });
    let line = if dark { Color::WHITE } else { Color::BLACK };
    let fg = pair(0xeeeeee, 0x1a1a1a);
    let insert = pair(0x4ade80, 0x16a34a);
    let prod = rgb(0xf87171);
    let warn = rgb(0xfbbf24);
    let p = CellarPalette {
        bg: pair(0x0e0e0e, 0xf6f6f6),
        inset: pair(0x0a0a0a, 0xfafafa),
        panel: pair(0x161616, 0xffffff),
        panel_muted: pair(0x1a1a1a, 0xf0f0f0),
        panel_raised: pair(0x1f1f1f, 0xe8e8e8),
        border: line.alpha(if dark { 0.04 } else { 0.08 }),
        border_strong: line.alpha(if dark { 0.13 } else { 0.16 }),
        border_divider: line.alpha(if dark { 0.05 } else { 0.06 }),
        border_separator: Color::BLACK.alpha(if dark { 0.32 } else { 0.16 }),
        grid_line: line.alpha(if dark { 0.08 } else { 0.12 }),
        fg,
        fg_secondary: pair(0xcccccc, 0x444444),
        fg_tertiary: pair(0xb5b5b5, 0x6e6e6e),
        fg_muted: pair(0x6a6a6a, 0x9a9a9a),
        fg_disabled: pair(0x484848, 0xc4c4c4),
        insert,
        insert_soft: insert.alpha(if dark { 0.09 } else { 0.10 }),
        update_soft: warn.alpha(0.09),
        delete_soft: prod.alpha(0.09),
        accent,
        accent_fg: pair(0x0a0b0e, 0xffffff),
        accent_soft: accent.alpha(if dark { 0.14 } else { 0.10 }),
        prod,
        warn,
        warn_soft: pair(0x3a3018, 0xfff7df),
        selection: accent.alpha(if dark { 0.40 } else { 0.28 }),
        menu_hover: fg.alpha(if dark { 0.10 } else { 0.07 }),
        overlay: pair(0x080808, 0xf6f6f6).alpha(if dark { 0.72 } else { 0.78 }),
        syntax_keyword: pair(0xb794f6, 0x7c3aed),
        ui_scale,
        row_height: (if compact { 25. } else { 28. }) * ui_scale,
        tab_height: (if compact { 30. } else { 34. }) * ui_scale,
    };
    let mut k = Kit::neutral(dark);
    k.c = kit_palette(&p, dark);
    k.blend_over = Some(p.panel);
    k.glyph.search = &assets::SEARCH;
    k.glyph.check = &assets::CHECK;
    k.glyph.check_small = &assets::CHECK;
    k.glyph.chevron_down = &assets::CHEVRON_DOWN;
    k.glyph.caret_right = &assets::CHEVRON_RIGHT;
    k.glyph.close = &assets::CLOSE;
    k.glyph.clear = &assets::CLOSE;
    k.glyph.copy = &assets::COPY;
    k.glyph.lock = &assets::LOCK;
    k.glyph.eye = &assets::EYE;
    k.glyph.eye_off = &assets::EYE_OFF;
    rune::text::choose_families(SANS_FAMILY, mono_family);
    // GPUI's monospace surfaces (messages, history, plan, keycaps, badges) are
    // all `px(12.)`, and its data grid body is `ui_px(13.)` with a `px(10.5)`
    // type label. A 11.5pt base lands on 11.94pt at the default 13.5pt
    // preference, which is GPUI's `px(12.)` mono at the density the grid wants;
    // a 13pt base (13.5pt scaled) read a size too large against its 25pt rows.
    k.ty.mono = TextStyle::new(11.5, 400.).mono().lh(16.);
    for style in [
        &mut k.ty.ui,
        &mut k.ty.ui_medium,
        &mut k.ty.ui_compact,
        &mut k.ty.small,
        &mut k.ty.small_medium,
        &mut k.ty.body,
        &mut k.ty.body_medium,
        &mut k.ty.text_small,
        &mut k.ty.text_small_medium,
        &mut k.ty.text_xsmall,
        &mut k.ty.text_xsmall_medium,
        &mut k.ty.mono,
    ] {
        style.size *= ui_scale;
        style.line_height *= ui_scale;
        style.tracking *= ui_scale;
    }
    k.radius.sm = p.px(3.);
    k.radius.md = p.px(4.);
    k.metrics.popup_row = Some(PopupRowMetrics {
        height: p.row_height,
        radius: k.radius.sm,
    });
    k.metrics.text_area = Some(TextAreaMetrics {
        style: k.ty.mono,
        padding: p.px(8.),
    });
    (k, p)
}

fn kit_palette(p: &CellarPalette, dark: bool) -> Palette {
    let state = |fg, bg| StateColors {
        fg,
        bg,
        border: fg,
        icon: fg,
    };
    let pressed = p.fg.alpha(if dark { 0.14 } else { 0.10 });
    Palette {
        page: p.bg,
        bg_deep: p.inset,
        bg_base: p.panel,
        layer_01: p.panel,
        layer_02: p.panel_muted,
        layer_03: p.panel_raised,
        layer_04: p.panel_raised,
        bg_inverse: p.fg,
        bg_contrast: p.fg,
        bg_button_neutral: p.panel,
        bg_icon_button_contrast: p.accent,
        bg_accent: p.accent,
        submit_highlight: Color::TRANSPARENT,
        submit_hover: p.accent_fg.alpha(0.10),
        submit_fg: p.accent_fg,
        submit_icon: p.accent_fg,
        text_base: p.fg,
        text_muted: p.fg_secondary,
        text_faint: p.fg_muted,
        text_inverse: p.bg,
        text_contrast: p.bg,
        text_accent: p.accent,
        icon_base: p.fg,
        icon_muted: p.fg_secondary,
        icon_faint: p.fg_muted,
        icon_inverse: p.bg,
        icon_contrast: p.accent_fg,
        icon_accent: p.accent,
        border_muted: p.border_divider,
        border_base: p.border,
        border_strong: p.border_strong,
        border_focus: p.accent,
        hover: p.menu_hover,
        pressed,
        contrast_hover: p.menu_hover,
        contrast_pressed: pressed,
        scrim: p.overlay,
        depth_top: p.border_divider,
        depth_bottom: p.border_separator,
        white: Color::WHITE,
        black: Color::BLACK,
        knob: p.fg,
        knob_on: p.accent_fg,
        success: state(p.insert, p.insert_soft),
        warning: state(p.warn, p.warn_soft),
        danger: state(p.prod, p.delete_soft),
        info: state(p.accent, p.accent_soft),
        surface_base: p.panel,
        surface_weak: p.panel_muted,
        surface_hover: p.panel_raised,
        surface_raised: p.panel_raised,
        surface_raised_base: p.panel,
        surface_raised_hover: p.panel_raised,
        surface_float: p.panel_raised,
        surface_disabled: p.panel_muted,
        border_weak: p.border_divider,
        border_hover: p.border_strong,
        border_active: p.accent,
        border_disabled: p.border,
        text_strong: p.fg,
        text_weak: p.fg_tertiary,
        text_invert_strong: p.bg,
        icon_weaker: p.fg_disabled,
        std_border: p.border,
        std_icon: p.fg_secondary,
        std_icon_invert: p.bg,
        std_icon_strong: p.fg,
        std_text: p.fg,
    }
}
