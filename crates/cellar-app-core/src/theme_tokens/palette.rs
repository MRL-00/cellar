//! Dark/light palette tokens, accent presets, density and UI-scale metrics,
//! font family lists, and engine colours.
//!
//! Theme state is process-global and lock-free so any thread (including render
//! code) can read the current palette cheaply.

use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    LazyLock, RwLock,
};

use cellar_core::driver::Engine;

use super::color::{parse_hex, rgb, rgba, visible_accent, Rgba};

/// Default accent colour (`#a78bfa`).
pub const DEFAULT_ACCENT: &str = "#a78bfa";

static LIGHT: AtomicBool = AtomicBool::new(false);
static COMFORTABLE: AtomicBool = AtomicBool::new(false);
static ACCENT_RGB: AtomicU32 = AtomicU32::new(0xa78bfa);
static UI_SCALE_BITS: AtomicU32 = AtomicU32::new(1_f32.to_bits());
static MONO_FONT: LazyLock<RwLock<String>> = LazyLock::new(|| RwLock::new("JetBrains Mono".into()));

/// A palette token resolved against the current light/dark mode on read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DynamicColor(Token);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Bg,
    Inset,
    Panel,
    PanelMuted,
    PanelRaised,
    Border,
    BorderStrong,
    BorderDivider,
    BorderSeparator,
    GridLine,
    Fg,
    FgSecondary,
    FgTertiary,
    FgMuted,
    FgDisabled,
    Insert,
    InsertSoft,
    UpdateSoft,
    DeleteSoft,
    Accent,
    AccentFg,
    Prod,
    Warn,
    WarnSoft,
}

pub const BG: DynamicColor = DynamicColor(Token::Bg);
pub const INSET: DynamicColor = DynamicColor(Token::Inset);
pub const PANEL: DynamicColor = DynamicColor(Token::Panel);
pub const PANEL_MUTED: DynamicColor = DynamicColor(Token::PanelMuted);
pub const PANEL_RAISED: DynamicColor = DynamicColor(Token::PanelRaised);
pub const BORDER: DynamicColor = DynamicColor(Token::Border);
pub const BORDER_STRONG: DynamicColor = DynamicColor(Token::BorderStrong);
pub const BORDER_DIVIDER: DynamicColor = DynamicColor(Token::BorderDivider);
pub const BORDER_SEPARATOR: DynamicColor = DynamicColor(Token::BorderSeparator);
pub const GRID_LINE: DynamicColor = DynamicColor(Token::GridLine);
pub const FG: DynamicColor = DynamicColor(Token::Fg);
pub const FG_SECONDARY: DynamicColor = DynamicColor(Token::FgSecondary);
pub const FG_TERTIARY: DynamicColor = DynamicColor(Token::FgTertiary);
pub const FG_MUTED: DynamicColor = DynamicColor(Token::FgMuted);
pub const FG_DISABLED: DynamicColor = DynamicColor(Token::FgDisabled);
pub const INSERT: DynamicColor = DynamicColor(Token::Insert);
pub const INSERT_SOFT: DynamicColor = DynamicColor(Token::InsertSoft);
pub const UPDATE_SOFT: DynamicColor = DynamicColor(Token::UpdateSoft);
pub const DELETE_SOFT: DynamicColor = DynamicColor(Token::DeleteSoft);
pub const ACCENT: DynamicColor = DynamicColor(Token::Accent);
pub const ACCENT_FG: DynamicColor = DynamicColor(Token::AccentFg);
pub const PROD: DynamicColor = DynamicColor(Token::Prod);
pub const WARN: DynamicColor = DynamicColor(Token::Warn);
pub const WARN_SOFT: DynamicColor = DynamicColor(Token::WarnSoft);

/// Accent presets offered in Appearance settings, as `(hex, 0xRRGGBBAA)`.
pub const ACCENT_PRESETS: &[(&str, u32)] = &[
    ("#4ade80", 0x4ade80ff),
    ("#60a5fa", 0x60a5faff),
    ("#a78bfa", 0xa78bfaff),
    ("#fbbf24", 0xfbbf24ff),
    ("#e3b341", 0xe3b341ff),
    ("#e07a5f", 0xe07a5fff),
    ("#b5b3e8", 0xb5b3e8ff),
    ("#b8d670", 0xb8d670ff),
    ("#d878a8", 0xd878a8ff),
    ("#4dd4d4", 0x4dd4d4ff),
    ("#c44a4a", 0xc44a4aff),
    ("#c9a86a", 0xc9a86aff),
    ("#a8475c", 0xa8475cff),
    ("#ffd60a", 0xffd60aff),
    ("#8a8a8a", 0x8a8a8aff),
];

/// Interface font families offered in settings.
pub const SANS_FONTS: &[&str] = &[
    "Geist",
    "Inter",
    "SF Pro Text",
    "Helvetica Neue",
    "Arial",
    "Roboto",
    "Segoe UI",
];

/// Monospace font families offered in settings.
pub const MONO_FONTS: &[&str] = &[
    "JetBrains Mono",
    "Geist Mono",
    "SF Mono",
    "Menlo",
    "Monaco",
    "Fira Code",
    "Cascadia Code",
    "Source Code Pro",
    "Consolas",
];

/// Connection/folder colour swatches as `(hex, name)`.
pub const CONNECTION_SWATCHES: [(&str, &str); 7] = [
    ("#4f8ff7", "Blue"),
    ("#f6a44a", "Orange"),
    ("#d97a5a", "Coral"),
    ("#5bb8e0", "Cyan"),
    ("#a78bfa", "Purple"),
    ("#4ade80", "Green"),
    ("#f87171", "Red"),
];

/// Brand colour for each database engine.
pub fn engine_color(engine: Engine) -> &'static str {
    match engine {
        Engine::Postgres => "#4f8ff7",
        Engine::MySql => "#f6a44a",
        Engine::Mssql => "#d97a5a",
        Engine::Azure => "#5bb8e0",
        Engine::Sqlite => "#a78bfa",
        Engine::Firestore => "#f4c542",
        Engine::Convex => "#f25c4d",
        Engine::Cosmos => "#6b5ce7",
        Engine::Supabase => "#3ecf8e",
        Engine::Neon => "#00e599",
        Engine::PlanetScale => "#c8ccd4",
    }
}

/// Switches light/dark mode and sets the accent, lifting it for contrast.
pub fn set_palette(light: bool, accent: &str) {
    LIGHT.store(light, Ordering::Relaxed);
    ACCENT_RGB.store(
        visible_accent(parse_hex(accent).unwrap_or(0xa78bfa), !light),
        Ordering::Relaxed,
    );
}

pub fn set_density(comfortable: bool) {
    COMFORTABLE.store(comfortable, Ordering::Relaxed);
}

pub fn set_mono_font(font: &str) {
    *MONO_FONT.write().expect("mono font lock poisoned") = font.to_owned();
}

pub fn set_ui_scale(scale: f32) {
    UI_SCALE_BITS.store(
        scale.clamp(10. / 13., 22. / 13.).to_bits(),
        Ordering::Relaxed,
    );
}

pub fn ui_scale() -> f32 {
    f32::from_bits(UI_SCALE_BITS.load(Ordering::Relaxed))
}

/// Scales a logical pixel value by the current UI scale.
pub fn ui_px(value: f32) -> f32 {
    value * ui_scale()
}

/// Whether the light palette is active.
pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

/// Whether comfortable density is active.
pub fn is_comfortable() -> bool {
    COMFORTABLE.load(Ordering::Relaxed)
}

pub fn mono_font() -> String {
    MONO_FONT.read().expect("mono font lock poisoned").clone()
}

pub fn row_height() -> f32 {
    (if COMFORTABLE.load(Ordering::Relaxed) {
        28.
    } else {
        25.
    }) * ui_scale()
}

pub fn tab_height() -> f32 {
    (if COMFORTABLE.load(Ordering::Relaxed) {
        34.
    } else {
        30.
    }) * ui_scale()
}

pub fn accent(alpha: f32) -> Rgba {
    Rgba {
        a: alpha,
        ..ACCENT.rgba()
    }
}

pub fn accent_soft() -> Rgba {
    accent(if LIGHT.load(Ordering::Relaxed) {
        0.10
    } else {
        0.14
    })
}

pub fn overlay() -> Rgba {
    if LIGHT.load(Ordering::Relaxed) {
        rgba(0xf6f6f6, 0.78)
    } else {
        rgba(0x080808, 0.72)
    }
}

pub fn syntax_keyword(alpha: f32) -> Rgba {
    rgba(
        if LIGHT.load(Ordering::Relaxed) {
            0x7c3aed
        } else {
            0xb794f6
        },
        alpha,
    )
}

impl DynamicColor {
    pub fn rgba(self) -> Rgba {
        let light = LIGHT.load(Ordering::Relaxed);
        match (self.0, light) {
            (Token::Bg, false) => rgb(0x0e0e0e),
            (Token::Bg, true) => rgb(0xf6f6f6),
            (Token::Inset, false) => rgb(0x0a0a0a),
            (Token::Inset, true) => rgb(0xfafafa),
            (Token::Panel, false) => rgb(0x161616),
            (Token::Panel, true) => rgb(0xffffff),
            (Token::PanelMuted, false) => rgb(0x1a1a1a),
            (Token::PanelMuted, true) => rgb(0xf0f0f0),
            (Token::PanelRaised, false) => rgb(0x1f1f1f),
            (Token::PanelRaised, true) => rgb(0xe8e8e8),
            (Token::Border, false) => rgba(0xffffff, 0.04),
            (Token::Border, true) => rgba(0x000000, 0.08),
            (Token::BorderStrong, false) => rgba(0xffffff, 0.13),
            (Token::BorderStrong, true) => rgba(0x000000, 0.16),
            (Token::BorderDivider, false) => rgba(0xffffff, 0.05),
            (Token::BorderDivider, true) => rgba(0x000000, 0.06),
            (Token::BorderSeparator, false) => rgba(0x000000, 0.32),
            (Token::BorderSeparator, true) => rgba(0x000000, 0.16),
            (Token::GridLine, false) => rgba(0xffffff, 0.08),
            (Token::GridLine, true) => rgba(0x000000, 0.12),
            (Token::Fg, false) => rgb(0xeeeeee),
            (Token::Fg, true) => rgb(0x1a1a1a),
            (Token::FgSecondary, false) => rgb(0xcccccc),
            (Token::FgSecondary, true) => rgb(0x444444),
            (Token::FgTertiary, false) => rgb(0xb5b5b5),
            (Token::FgTertiary, true) => rgb(0x6e6e6e),
            (Token::FgMuted, false) => rgb(0x6a6a6a),
            (Token::FgMuted, true) => rgb(0x9a9a9a),
            (Token::FgDisabled, false) => rgb(0x484848),
            (Token::FgDisabled, true) => rgb(0xc4c4c4),
            (Token::Insert, false) => rgb(0x4ade80),
            (Token::Insert, true) => rgb(0x16a34a),
            (Token::InsertSoft, false) => rgba(0x4ade80, 0.09),
            (Token::InsertSoft, true) => rgba(0x16a34a, 0.10),
            (Token::UpdateSoft, _) => rgba(0xfbbf24, 0.09),
            (Token::DeleteSoft, _) => rgba(0xf87171, 0.09),
            (Token::Accent, _) => rgb(ACCENT_RGB.load(Ordering::Relaxed)),
            (Token::AccentFg, false) => rgb(0x0a0b0e),
            (Token::AccentFg, true) => rgb(0xffffff),
            (Token::Prod, false) => rgb(0xf87171),
            (Token::Prod, true) => rgb(0xf87171),
            (Token::Warn, false) => rgb(0xfbbf24),
            (Token::Warn, true) => rgb(0xfbbf24),
            (Token::WarnSoft, false) => rgb(0x3a3018),
            (Token::WarnSoft, true) => rgb(0xfff7df),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::color::hover_bright;
    use super::*;

    #[test]
    fn palette_matches_classic_dark_and_light_tokens() {
        set_palette(false, "#a78bfa");
        assert_eq!(u32::from(BG.rgba()), 0x0e0e0eff);
        assert_eq!(u32::from(ACCENT.rgba()), 0xa78bfaff);
        assert_eq!(u32::from(FG_TERTIARY.rgba()), 0xb5b5b5ff);
        assert!((BORDER_STRONG.rgba().a - 0.13).abs() < f32::EPSILON);
        assert!((BORDER_SEPARATOR.rgba().a - 0.32).abs() < f32::EPSILON);
        assert_eq!(u32::from(accent_soft()), 0xa78bfa23);
        assert_eq!(u32::from(overlay()), 0x080808b7);
        assert_eq!(u32::from(syntax_keyword(0.1)), 0xb794f619);
        assert_eq!(u32::from(hover_bright(rgb(0x808080))), 0x888888ff);
        set_palette(true, "#a78bfa");
        assert_eq!(u32::from(BG.rgba()), 0xf6f6f6ff);
        assert_eq!(u32::from(FG.rgba()), 0x1a1a1aff);
        assert_eq!(u32::from(FG_TERTIARY.rgba()), 0x6e6e6eff);
        assert!((BORDER_STRONG.rgba().a - 0.16).abs() < f32::EPSILON);
        assert!((BORDER_DIVIDER.rgba().a - 0.06).abs() < f32::EPSILON);
        assert!((BORDER_SEPARATOR.rgba().a - 0.16).abs() < f32::EPSILON);
        assert_eq!(u32::from(WARN.rgba()), 0xfbbf24ff);
        assert_eq!(u32::from(PROD.rgba()), 0xf87171ff);
        assert_eq!(u32::from(accent_soft()), 0xa78bfa19);
        assert_eq!(u32::from(overlay()), 0xf6f6f6c6);
        assert_eq!(u32::from(syntax_keyword(0.1)), 0x7c3aed19);
    }

    #[test]
    fn presets_density_and_scale_metrics() {
        assert_eq!(ACCENT_PRESETS.len(), 15);
        assert!(ACCENT_PRESETS.iter().all(|(hex, packed)| {
            parse_hex(hex).is_some_and(|value| value << 8 | 0xff == *packed)
        }));
        assert_eq!(engine_color(Engine::Postgres), "#4f8ff7");
        assert!(MONO_FONTS.contains(&"JetBrains Mono"));
        set_ui_scale(1.);
        set_density(false);
        assert_eq!(row_height(), 25.);
        assert_eq!(tab_height(), 30.);
        set_density(true);
        assert_eq!(row_height(), 28.);
        assert_eq!(tab_height(), 34.);
        set_density(false);
        set_ui_scale(10.);
        assert!((ui_scale() - 22. / 13.).abs() < f32::EPSILON);
        set_ui_scale(1.);
        assert_eq!(ui_px(12.), 12.);
        set_mono_font("Menlo");
        assert_eq!(mono_font(), "Menlo");
        set_mono_font("JetBrains Mono");
    }
}
