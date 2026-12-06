//! Headless Rune tests: theme tokens, bundled assets, shell layout, the async
//! bridge, and the global shortcut table.
//!
//! [`rune::Runtime`] exercises the retained tree, layout, and paint without
//! opening a window, so every assertion here runs in CI.

mod bridge;
mod menu;
mod parity;
mod render;
mod shell;

use rune::Color;
use rune::Icon;
use rune::color::srgb_encode;

use crate::assets::{self, BUNDLED_FONTS};
use crate::state::CellarApp;
use crate::theme::{
    CellarPalette, CellarTheme, DEFAULT_ACCENT, DEFAULT_FONT_SIZE, MAX_FONT_SIZE, MIN_FONT_SIZE,
    MONO_FAMILY, cellar_kit, opaque_over, visible_accent,
};
use cellar_app_core::session::BottomPanelTab;

/// A headless app with no saved connections and no disk-backed state.
pub fn headless() -> CellarApp {
    CellarApp::headless(Vec::new())
}

/// Every `icons/*.svg` name the GPUI client resolved, including aliases.
const GPUI_ICON_NAMES: &[&str] = &[
    "asterisk",
    "bolt",
    "book-open",
    "bookmark",
    "bot",
    "bracket",
    "cellar-mark",
    "check",
    "chevron-down",
    "chevron-left",
    "chevron-right",
    "chevrons-down",
    "close",
    "cloud",
    "commit",
    "context",
    "copy",
    "database",
    "diagram",
    "diff",
    "download",
    "edit",
    "ellipsis",
    "expand",
    "eye",
    "eye-off",
    "file-text",
    "filter",
    "folder",
    "folder-open",
    "folder-plus",
    "format",
    "gallery-vertical-end",
    "grid-check",
    "grid-search",
    "history",
    "index",
    "info",
    "layout",
    "layout-dashboard",
    "lock",
    "null",
    "panel-bottom",
    "panel-left",
    "panel-right",
    "paperclip",
    "play",
    "play-small",
    "plus",
    "power",
    "refresh",
    "schema",
    "search",
    "send",
    "settings",
    "sort-asc",
    "sort-desc",
    "sparkles",
    "spinner",
    "split-horizontal",
    "split-vertical",
    "ssh",
    "star",
    "stop",
    "table",
    "terminal",
    "trash",
    "tree",
    "triangle-alert",
    "type-bool",
    "type-calendar",
    "type-hash",
    "type-json",
    "type-key",
    "type-link",
    "type-text",
    "undo",
    "upload",
    "user",
    "wrap",
];

/// The 11 `assets/engines/*.svg` marks, in `Engine` order.
const ENGINE_ICONS: &[&Icon] = &[
    &assets::POSTGRES,
    &assets::MYSQL,
    &assets::MSSQL,
    &assets::AZURE,
    &assets::SQLITE,
    &assets::FIRESTORE,
    &assets::CONVEX,
    &assets::COSMOS,
    &assets::SUPABASE,
    &assets::NEON,
    &assets::PLANETSCALE,
];

pub(crate) fn hex(color: Color) -> u32 {
    let channel = |value: f32| (srgb_encode(value).clamp(0., 1.) * 255.).round() as u32;
    (channel(color.r) << 16) | (channel(color.g) << 8) | channel(color.b)
}

pub(crate) fn alpha(color: Color) -> f32 {
    color.a
}

pub(crate) fn dark_palette() -> CellarPalette {
    CellarTheme::dark().palette
}

pub(crate) fn light_palette() -> CellarPalette {
    CellarTheme::light().palette
}

// ---------------------------------------------------------------------------------------------
// Theme tokens: every Cellar value from `apps/desktop-rune/src/theme.rs`.
// ---------------------------------------------------------------------------------------------

#[test]
fn dark_tokens_match_cellar() {
    let p = dark_palette();
    assert_eq!(hex(p.bg), 0x0e0e0e);
    assert_eq!(hex(p.inset), 0x0a0a0a);
    assert_eq!(hex(p.panel), 0x161616);
    assert_eq!(hex(p.panel_muted), 0x1a1a1a);
    assert_eq!(hex(p.panel_raised), 0x1f1f1f);
    assert_eq!(hex(p.fg), 0xeeeeee);
    assert_eq!(hex(p.fg_secondary), 0xcccccc);
    assert_eq!(hex(p.fg_tertiary), 0xb5b5b5);
    assert_eq!(hex(p.fg_muted), 0x6a6a6a);
    assert_eq!(hex(p.fg_disabled), 0x484848);
    assert_eq!(hex(p.insert), 0x4ade80);
    assert_eq!(hex(p.prod), 0xf87171);
    assert_eq!(hex(p.warn), 0xfbbf24);
    assert_eq!(hex(p.warn_soft), 0x3a3018);
    assert_eq!(hex(p.accent), 0xa78bfa);
    assert_eq!(hex(p.accent_fg), 0x0a0b0e);
    assert_eq!(hex(p.syntax_keyword), 0xb794f6);
    assert_eq!(hex(p.overlay), 0x080808);
    // Alpha tokens: white washes over the dark page, black separators under it.
    assert!((alpha(p.border) - 0.04).abs() < 1e-6);
    assert!((alpha(p.border_strong) - 0.13).abs() < 1e-6);
    assert!((alpha(p.border_divider) - 0.05).abs() < 1e-6);
    assert!((alpha(p.border_separator) - 0.32).abs() < 1e-6);
    assert!((alpha(p.grid_line) - 0.08).abs() < 1e-6);
    assert!((alpha(p.insert_soft) - 0.09).abs() < 1e-6);
    assert!((alpha(p.update_soft) - 0.09).abs() < 1e-6);
    assert!((alpha(p.delete_soft) - 0.09).abs() < 1e-6);
    assert!((alpha(p.accent_soft) - 0.14).abs() < 1e-6);
    assert!((alpha(p.selection) - 0.40).abs() < 1e-6);
    assert!((alpha(p.menu_hover) - 0.10).abs() < 1e-6);
    assert!((alpha(p.overlay) - 0.72).abs() < 1e-6);
    assert_eq!(hex(p.insert_soft), 0x4ade80);
    assert_eq!(hex(p.update_soft), 0xfbbf24);
    assert_eq!(hex(p.delete_soft), 0xf87171);
    assert_eq!(hex(p.accent_soft), 0xa78bfa);
    assert_eq!(hex(p.menu_hover), 0xeeeeee);
}

#[test]
fn light_tokens_match_cellar() {
    let p = light_palette();
    assert_eq!(hex(p.bg), 0xf6f6f6);
    assert_eq!(hex(p.inset), 0xfafafa);
    assert_eq!(hex(p.panel), 0xffffff);
    assert_eq!(hex(p.panel_muted), 0xf0f0f0);
    assert_eq!(hex(p.panel_raised), 0xe8e8e8);
    assert_eq!(hex(p.fg), 0x1a1a1a);
    assert_eq!(hex(p.fg_secondary), 0x444444);
    assert_eq!(hex(p.fg_tertiary), 0x6e6e6e);
    assert_eq!(hex(p.fg_muted), 0x9a9a9a);
    assert_eq!(hex(p.fg_disabled), 0xc4c4c4);
    assert_eq!(hex(p.insert), 0x16a34a);
    assert_eq!(hex(p.prod), 0xf87171);
    assert_eq!(hex(p.warn), 0xfbbf24);
    assert_eq!(hex(p.warn_soft), 0xfff7df);
    assert_eq!(hex(p.accent_fg), 0xffffff);
    assert_eq!(hex(p.syntax_keyword), 0x7c3aed);
    assert_eq!(hex(p.overlay), 0xf6f6f6);
    assert!((alpha(p.border) - 0.08).abs() < 1e-6);
    assert!((alpha(p.border_strong) - 0.16).abs() < 1e-6);
    assert!((alpha(p.border_divider) - 0.06).abs() < 1e-6);
    assert!((alpha(p.border_separator) - 0.16).abs() < 1e-6);
    assert!((alpha(p.grid_line) - 0.12).abs() < 1e-6);
    assert!((alpha(p.insert_soft) - 0.10).abs() < 1e-6);
    assert!((alpha(p.accent_soft) - 0.10).abs() < 1e-6);
    assert!((alpha(p.selection) - 0.28).abs() < 1e-6);
    assert!((alpha(p.menu_hover) - 0.07).abs() < 1e-6);
    assert!((alpha(p.overlay) - 0.78).abs() < 1e-6);
}

#[test]
fn the_bottom_panel_opens_on_results_at_gpui_height() {
    use crate::state::panels::{BottomPanelUiState, PanelLayout};

    // GPUI's `CellarApp::new`: Results, and a 280pt panel before any saved shell.
    assert_eq!(BottomPanelTab::default(), BottomPanelUiState::DEFAULT_TAB);
    assert_eq!(BottomPanelUiState::DEFAULT_TAB, BottomPanelTab::Results);
    let layout = PanelLayout::default();
    assert!((layout.bottom_panel_height - 280.0).abs() < 1e-6);
    assert!(!layout.bottom_panel_open, "no saved shell opens nothing");

    // A headless app starts on Results, and GPUI labels the plan tab `Plan`.
    let app = headless();
    assert_eq!(app.bottom_panel_tab, BottomPanelTab::Results);
    assert_eq!(BottomPanelTab::Plan.label(), "Plan");
    assert!(!BottomPanelUiState::DEFAULT_TAB.label().contains("Plan"));
}

#[test]
fn typography_matches_the_gpui_default_scale() {
    // GPUI's `preferences.rs` default is 13.5pt with a 10..=22 range and a
    // `ui_scale` of `font_size / 13`; `theme.rs` clamps to that same window.
    assert!((DEFAULT_FONT_SIZE - 13.5).abs() < 1e-6);
    assert!((MIN_FONT_SIZE - 10.).abs() < 1e-6);
    assert!((MAX_FONT_SIZE - 22.).abs() < 1e-6);

    let theme = CellarTheme::dark();
    let scale = DEFAULT_FONT_SIZE / 13.;
    let k = &theme.kit;
    // The 13pt UI base becomes GPUI's `font_size_px` once scaled.
    assert!((k.ty.ui.size - 13. * scale).abs() < 1e-4);
    assert!((k.ty.small.size - 11. * scale).abs() < 1e-4);
    // GPUI's mono surfaces are `px(12.)`: an 11.5pt base is 11.94pt scaled.
    assert!((k.ty.mono.size - 11.5 * scale).abs() < 1e-4);
    assert!((k.ty.mono.size - 12.).abs() < 0.1);
    assert!(
        (k.ty.mono.line_height - 16. * scale).abs() < 1e-4,
        "mono keeps a 16pt line so 25pt rows stay crisp"
    );
    // Rows and tabs are GPUI's compact metrics, scaled.
    assert!((theme.palette.row_height - 25. * scale).abs() < 1e-4);
    assert!((theme.palette.tab_height - 30. * scale).abs() < 1e-4);
    // ~38 rows fit in a 1000pt body, the density the screenshots show.
    assert!((1000. / theme.palette.row_height).round() >= 38.);
}

#[test]
fn density_and_scale_follow_the_cellar_metrics() {
    let compact = dark_palette();
    let scale = DEFAULT_FONT_SIZE / 13.;
    assert!((compact.ui_scale - scale).abs() < 1e-6);
    assert!((compact.row_height - 25. * scale).abs() < 1e-6);
    assert!((compact.tab_height - 30. * scale).abs() < 1e-6);
    assert!((compact.px(10.) - 10. * scale).abs() < 1e-6);

    let comfortable =
        CellarTheme::new(true, DEFAULT_ACCENT, DEFAULT_FONT_SIZE, false, MONO_FAMILY).palette;
    assert!((comfortable.row_height - 28. * scale).abs() < 1e-6);
    assert!((comfortable.tab_height - 34. * scale).abs() < 1e-6);

    // Cellar clamps the user's font size to 10..=22 before scaling.
    let small = CellarTheme::new(true, DEFAULT_ACCENT, 4., true, MONO_FAMILY).palette;
    assert!((small.ui_scale - MIN_FONT_SIZE / 13.).abs() < 1e-6);
    let large = CellarTheme::new(true, DEFAULT_ACCENT, 44., true, MONO_FAMILY).palette;
    assert!((large.ui_scale - MAX_FONT_SIZE / 13.).abs() < 1e-6);
}

#[test]
fn accent_overrides_stay_visible_against_the_page() {
    for dark in [true, false] {
        let background = if dark { 0.006 } else { 0.92 };
        for candidate in [0xa78bfa, 0x101010, 0x000000, 0xffffff, 0xff0000, 0x2b3a67] {
            let accent = visible_accent(candidate, dark);
            let luminance = accent.luminance();
            let ratio = (luminance.max(background) + 0.05) / (luminance.min(background) + 0.05);
            assert!(
                ratio >= 2.2,
                "accent {candidate:#08x} (dark: {dark}) contrast {ratio}"
            );
        }
    }
    // The default accent already clears the floor, so it is untouched.
    assert_eq!(hex(visible_accent(0xa78bfa, true)), 0xa78bfa);
    // A custom accent flows through the whole palette.
    let custom = CellarTheme::new(true, "#22d3ee", DEFAULT_FONT_SIZE, true, MONO_FAMILY);
    assert_eq!(hex(custom.palette.accent), 0x22d3ee);
    assert_eq!(custom.kit.c.bg_accent, custom.palette.accent);
    // Unparseable input falls back to the Cellar default.
    let fallback = CellarTheme::new(true, "not-a-color", DEFAULT_FONT_SIZE, true, MONO_FAMILY);
    assert_eq!(hex(fallback.palette.accent), 0xa78bfa);
}

#[test]
fn opaque_over_composites_to_an_opaque_tint() {
    let p = dark_palette();
    let frozen = opaque_over(p.panel, p.panel_muted);
    assert_eq!(frozen.a, 1.);
    // The tint sits between the base and the wash in every channel.
    for (base, tint, mixed) in [
        (p.panel.r, p.panel_muted.r, frozen.r),
        (p.panel.g, p.panel_muted.g, frozen.g),
        (p.panel.b, p.panel_muted.b, frozen.b),
    ] {
        assert!(mixed >= base.min(tint) - 1e-6 && mixed <= base.max(tint) + 1e-6);
    }
    assert_eq!(opaque_over(p.panel, Color::TRANSPARENT), p.panel);
}

#[test]
fn kit_palette_mirrors_the_cellar_tokens() {
    let theme = CellarTheme::dark();
    let p = &theme.palette;
    let c = &theme.kit.c;
    assert!(theme.dark);
    assert_eq!(c.page, p.bg);
    assert_eq!(c.bg_deep, p.inset);
    assert_eq!(c.bg_base, p.panel);
    assert_eq!(c.layer_02, p.panel_muted);
    assert_eq!(c.layer_03, p.panel_raised);
    assert_eq!(c.text_base, p.fg);
    assert_eq!(c.text_muted, p.fg_secondary);
    assert_eq!(c.text_weak, p.fg_tertiary);
    assert_eq!(c.text_faint, p.fg_muted);
    assert_eq!(c.icon_weaker, p.fg_disabled);
    assert_eq!(c.text_accent, p.accent);
    assert_eq!(c.border_focus, p.accent);
    assert_eq!(c.success.fg, p.insert);
    assert_eq!(c.warning.fg, p.warn);
    assert_eq!(c.danger.fg, p.prod);
    assert_eq!(c.scrim, p.overlay);
    assert_eq!(theme.kit.blend_over, Some(p.panel));
    // Fonts scale with the UI scale, and mono keeps GPUI's `px(12.)` size and a
    // 16 point line so 25pt rows stay crisp.
    let scale = p.ui_scale;
    assert!((theme.kit.ty.ui.size - 13. * scale).abs() < 1e-6);
    assert!((theme.kit.ty.mono.size - 11.5 * scale).abs() < 1e-6);
    assert!((theme.kit.ty.mono.line_height - 16. * scale).abs() < 1e-6);
    assert!(theme.kit.ty.mono.family == rune::Family::Mono);
}

#[test]
fn light_kit_tracks_the_light_palette() {
    let theme = CellarTheme::light();
    assert!(!theme.dark);
    assert_eq!(hex(theme.palette.bg), 0xf6f6f6);
    assert_eq!(theme.kit.c.page, theme.palette.bg);
    assert_eq!(theme.kit.c.text_base, theme.palette.fg);
    assert_eq!(CellarTheme::for_system(false).palette.bg, theme.palette.bg);
}

// ---------------------------------------------------------------------------------------------
// Assets: fonts, UI icons, engine marks, and the Cellar wordmark.
// ---------------------------------------------------------------------------------------------

fn sfnt_magic(font: &[u8]) -> bool {
    matches!(
        &font[..4],
        [0x00, 0x01, 0x00, 0x00]
            | [b'O', b'T', b'T', b'O']
            | [b't', b'r', b'u', b'e']
            | [b't', b't', b'c', b'f']
    )
}

#[test]
fn every_bundled_font_is_an_sfnt_face() {
    assert_eq!(BUNDLED_FONTS.len(), 16, "Cellar bundles 16 .ttf faces");
    for (index, font) in BUNDLED_FONTS.iter().enumerate() {
        assert!(sfnt_magic(font), "font {index} is not an SFNT face");
        // Rune's Fontique scanner rejects anything it cannot parse as a face.
        assert!(font.len() > 10_000, "font {index} is suspiciously small");
    }
    // Four families, each with latin + latin-ext, roman + italic faces.
    assert_eq!(BUNDLED_FONTS.len(), 4 * 4);
    let unique: std::collections::BTreeSet<usize> = BUNDLED_FONTS
        .iter()
        .map(|font| font.as_ptr() as usize)
        .collect();
    assert_eq!(unique.len(), 16);
}

#[test]
fn ui_icon_lookup_is_complete_and_svg_backed() {
    for name in GPUI_ICON_NAMES {
        let found = assets::icon(name).unwrap_or_else(|| panic!("icon {name:?} is missing"));
        assert!(found.body.contains("<svg"), "icon {name:?} has no SVG root");
        assert!(
            found.view_box().is_some(),
            "icon {name:?} has no usable viewBox"
        );
    }
    assert_eq!(
        assets::icon("icons/search.svg").map(|icon| icon.name),
        Some("search")
    );
    assert_eq!(
        assets::icon("icons/check").map(|icon| icon.name),
        Some("check")
    );
    assert_eq!(assets::icon("asterisk").map(|icon| icon.name), Some("bot"));
    assert_eq!(
        assets::icon("book-open").map(|icon| icon.name),
        Some("history")
    );
    assert_eq!(assets::icon("sparkles").map(|icon| icon.name), Some("bot"));
    assert_eq!(
        assets::icon("icons/gallery-vertical-end.svg").map(|icon| icon.name),
        Some("cellar-mark")
    );
    assert!(assets::icon("nope").is_none());
    assert!(assets::icon("").is_none());
}

#[test]
fn cellar_mark_covers_the_wordmark() {
    let mark = assets::icon("cellar-mark").expect("Cellar mark");
    assert_eq!(mark.body.matches("<path").count(), 1);
    assert_eq!(mark.view_box(), Some([0., 0., 1024., 1024.]));
    assert!(mark.body.contains("currentColor"));
}

#[test]
fn engine_marks_are_all_present_and_distinct() {
    assert_eq!(ENGINE_ICONS.len(), 11);
    let mut names = std::collections::BTreeSet::new();
    for icon in ENGINE_ICONS {
        assert!(
            icon.body.contains("<svg"),
            "engine {} has no SVG root",
            icon.name
        );
        assert!(
            icon.view_box().is_some(),
            "engine {} has no usable viewBox",
            icon.name
        );
        assert!(
            names.insert(icon.name),
            "duplicate engine mark {}",
            icon.name
        );
    }
    assert_eq!(names.len(), 11);
    for engine in [
        cellar_core::driver::Engine::Postgres,
        cellar_core::driver::Engine::MySql,
        cellar_core::driver::Engine::Mssql,
        cellar_core::driver::Engine::Azure,
        cellar_core::driver::Engine::Sqlite,
        cellar_core::driver::Engine::Firestore,
        cellar_core::driver::Engine::Convex,
        cellar_core::driver::Engine::Cosmos,
        cellar_core::driver::Engine::Supabase,
        cellar_core::driver::Engine::Neon,
        cellar_core::driver::Engine::PlanetScale,
    ] {
        let icon = assets::engine_icon(engine);
        assert!(ENGINE_ICONS.iter().any(|known| std::ptr::eq(*known, icon)));
    }
}

// ---------------------------------------------------------------------------------------------
// Theme constructors.
// ---------------------------------------------------------------------------------------------

#[test]
fn theme_constructors_cover_both_appearances() {
    let dark = CellarTheme::new(true, DEFAULT_ACCENT, 13., true, MONO_FAMILY);
    let light = CellarTheme::new(false, DEFAULT_ACCENT, 13., true, MONO_FAMILY);
    assert!(dark.dark && !light.dark);
    assert!(dark.palette.fg.luminance() > light.palette.fg.luminance());
    assert!(dark.palette.bg.luminance() < light.palette.bg.luminance());
    // The kit palette is a complete override: no neutral default leaks through.
    assert_eq!(
        cellar_kit(true, DEFAULT_ACCENT, 13., true, MONO_FAMILY)
            .1
            .bg,
        dark.palette.bg
    );
}
