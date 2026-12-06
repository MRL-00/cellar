pub mod assets;
pub mod theme;
pub mod widgets;

use rune::{App, AppSpec, ColorScheme, Cx, El, TextStyle, Titlebar, col, el, icon, row, text};
use rune_kit::SplitPane;

use assets::{CELLAR_MARK, PLUS};
use theme::{CellarTheme, MONO_FAMILY, SANS_FAMILY};

/// Height of the Rune-drawn titlebar, in window points.
pub const TITLEBAR_HEIGHT: f32 = 34.0;
/// Height of the status bar, in window points.
pub const STATUS_BAR_HEIGHT: f32 = 22.0;
/// Top-left corner of the macOS close button, in window points.
pub const TRAFFIC_LIGHTS: (f32, f32) = (12.0, 9.0);
/// Width the three macOS traffic lights occupy right of [`TRAFFIC_LIGHTS`].
pub const TRAFFIC_LIGHT_RESERVE: f32 = 72.0;
/// Default window size, in logical points.
pub const DEFAULT_SIZE: (f32, f32) = (1440.0, 900.0);
/// Smallest window the shell lays out in, in logical points.
pub const MIN_SIZE: (f32, f32) = (960.0, 600.0);
/// Sidebar width the shell opens at, in logical points.
pub const DEFAULT_SIDEBAR_WIDTH: f32 = 256.0;
pub const MIN_SIDEBAR_WIDTH: f32 = 160.0;
pub const MIN_MAIN_WIDTH: f32 = 420.0;

pub struct Shell {
    pub theme: CellarTheme,
    sidebar_ratio: f32,
}

impl Shell {
    pub fn new(theme: CellarTheme) -> Self {
        Self { theme, sidebar_ratio: sidebar_ratio(DEFAULT_SIDEBAR_WIDTH, DEFAULT_SIZE.0) }
    }

    /// Sidebar width in points for a window `width` points wide.
    pub fn sidebar_width(&self, width: f32) -> f32 {
        let upper = (width - MIN_MAIN_WIDTH).max(MIN_SIDEBAR_WIDTH);
        (width * self.sidebar_ratio).clamp(MIN_SIDEBAR_WIDTH, upper)
    }
}

impl Default for Shell {
    fn default() -> Self {
        Self::new(CellarTheme::dark())
    }
}

fn sidebar_ratio(width: f32, window_width: f32) -> f32 {
    (width / (window_width - 1.0).max(1.0)).clamp(0.0, 1.0)
}

/// Left padding for titlebar content: clear of the window controls, plus `gutter`.
///
/// `leading` is [`Cx::chrome_insets`]'s leading inset, which is `0` on platforms and in headless
/// runs where no controls sit in the titlebar; the shell then reserves the macOS traffic lights'
/// width so the preview matches a real window.
pub fn titlebar_lead(leading: f32, gutter: f32) -> f32 {
    let controls = if leading > 0.0 { leading } else { TRAFFIC_LIGHTS.0 + TRAFFIC_LIGHT_RESERVE };
    controls + gutter
}

pub fn view(shell: &Shell, cx: &mut Cx<Shell>) -> El {
    let k = &shell.theme.kit;
    let p = &shell.theme.palette;
    let insets = cx.chrome_insets();
    let titlebar = row().key("titlebar").w_full().h(TITLEBAR_HEIGHT).items_center()
        .pl(titlebar_lead(insets.leading, p.px(10.))).pr(insets.trailing + p.px(12.))
        .gap(p.px(8.)).fill(p.panel).window_drag()
        .child(icon(&CELLAR_MARK, p.px(14.)).color(p.accent).a11y_hidden())
        .child(text("Cellar").font(k.ty.ui_medium).color(p.fg))
        .child(text("preview").font(k.ty.small).color(p.fg_muted));
    let status = row().key("status-bar").w_full().h(STATUS_BAR_HEIGHT)
        .items_center().justify_between().px(p.px(10.)).fill(p.panel)
        .child(row().items_center().gap(p.px(6.))
            .child(el().size(p.px(6.), p.px(6.)).radius(p.px(3.)).fill(p.fg_disabled))
            .child(text("Disconnected").font(TextStyle::new(p.px(11.5), 400.)).color(p.fg_tertiary)))
        .child(row().items_center().gap(p.px(12.))
            .child(text("— rows · — ms").font(k.ty.mono).color(p.fg_muted))
            .child(text("UTF-8 · LF").font(k.ty.mono).color(p.fg_tertiary)));
    col().key("shell").w_full().h_full().fill(p.bg).pt(insets.top)
        .child(titlebar)
        .child(widgets::divider(p))
        .child(col().w_full().grow(1.).min_h(0.).child(
            widgets::panel_resize_handle(
                SplitPane::horizontal(shell.sidebar_ratio, sidebar(shell), empty_state(shell))
                    .key("workspace")
                    .min_sizes(MIN_SIDEBAR_WIDTH, MIN_MAIN_WIDTH)
                    .on_change(|shell: &mut Shell, ratio| shell.sidebar_ratio = ratio),
                "Resize connections sidebar",
                p,
            )
            .build(k)))
        .child(widgets::divider(p))
        .child(status)
}

fn sidebar(shell: &Shell) -> El {
    let k = &shell.theme.kit;
    let p = &shell.theme.palette;
    col().key("sidebar").w_full().h_full().fill(p.panel)
        .child(row().h(p.px(30.)).px(p.px(10.)).items_center().justify_between()
            .child(text("Connections").font(TextStyle::new(p.px(11.), 600.)).color(p.fg_tertiary).text_case(rune::TextCase::Uppercase))
            .child(icon(&PLUS, p.px(12.)).color(p.fg_muted).a11y_hidden()))
        .child(widgets::divider(p))
        .child(col().grow(1.).px(p.px(10.)).py(p.px(12.)).gap(p.px(4.))
            .child(text("No saved connections").font(k.ty.small).color(p.fg_secondary))
            .child(text("Add one to browse a schema").font(k.ty.small).color(p.fg_muted)))
        .child(widgets::divider(p))
        .child(row().h(p.px(30.)).px(p.px(10.)).items_center().gap(p.px(6.))
            .child(icon(&PLUS, p.px(12.)).color(p.fg_muted).a11y_hidden())
            .child(text("New connection").font(k.ty.small).color(p.fg_muted)))
}

fn empty_state(shell: &Shell) -> El {
    let k = &shell.theme.kit;
    let p = &shell.theme.palette;
    col().key("empty-state").grow(1.0).h_full().center().fill(p.bg)
        .child(col().items_center().gap(p.px(10.)).px(p.px(40.)).py(p.px(32.))
            .w(p.px(420.)).radius(p.px(12.)).border(1., p.border).fill(p.panel)
            .child(widgets::hero_mark(p))
            .child(text("Welcome to Cellar")
                .font(TextStyle::new(p.px(21.), 600.)).color(p.fg).align(rune::Align::Center))
            .child(text("Connect to a database to browse schemas, run SQL, and review changes before commit.")
                .w(p.px(340.)).wrap().font(k.ty.ui).color(p.fg_muted).align(rune::Align::Center)))
}

pub fn app_spec() -> AppSpec<Shell> {
    AppSpec {
        min_size: Some(MIN_SIZE),
        fonts: assets::BUNDLED_FONTS,
        families: (SANS_FAMILY, MONO_FAMILY),
        ..AppSpec::new("Cellar", DEFAULT_SIZE, Shell::default, view)
    }
}

pub fn app() -> App<Shell> {
    App::new(app_spec())
        .titlebar(Titlebar::new(TITLEBAR_HEIGHT).traffic_lights(TRAFFIC_LIGHTS.0, TRAFFIC_LIGHTS.1))
        .color_scheme(ColorScheme::Dark)
        .standard_menus()
}

#[cfg(test)]
mod tests;
