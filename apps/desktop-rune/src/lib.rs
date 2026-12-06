//! Cellar's Rune desktop shell.
//!
//! Module map:
//!
//! - [`state`] — [`CellarApp`]: domain model, retained widget state, dialogs.
//! - [`runtime_bridge`] — async completions and the `poll` that folds them in.
//! - [`shell`] — titlebar, tab strip, sidebar, status bar, layout.
//! - [`grid`] — the bounded data grid and table workspace.
//! - [`workspaces`] — query, ER, schema-compare workspaces and side panels.
//! - [`modals`] — every dialog, context menu, and toast.
//! - [`menu`] — the native menu bar and the global shortcut table.
//!
//! The view is a pure function of [`CellarApp`]; every mutation runs through the
//! bridge, so the UI never blocks on I/O.

pub mod assets;
pub mod grid;
pub mod menu;
pub mod modals;
pub mod runtime_bridge;
pub mod scenes;
pub mod shell;
pub mod state;
pub mod theme;
pub mod widgets;
pub mod workspaces;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use rune::{App, AppSpec, ColorScheme, Cx, El, KeyEvent, Titlebar, Tx, Waker};

pub use state::CellarApp;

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

/// Left padding for titlebar content: clear of the window controls, plus `gutter`.
///
/// `leading` is [`Cx::chrome_insets`]'s leading inset, which is `0` on platforms
/// and in headless runs where no controls sit in the titlebar; the shell then
/// reserves the macOS traffic lights' width so the preview matches a window.
pub fn titlebar_lead(leading: f32, gutter: f32) -> f32 {
    let controls = if leading > 0.0 {
        leading
    } else {
        TRAFFIC_LIGHTS.0 + TRAFFIC_LIGHT_RESERVE
    };
    controls + gutter
}

/// The whole view: shell body plus every overlay on the window root.
pub fn view(app: &CellarApp, cx: &mut Cx<CellarApp>) -> El {
    let mut layer = Vec::new();
    let body = shell::render(app, cx, &mut layer);
    rune_kit::root(body, layer)
}

/// `AppSpec::setup`: Rune hands us the waker background work uses.
fn setup(app: &mut CellarApp, waker: Waker) {
    app.set_waker(waker);
}

/// `AppSpec::poll`: drain async completions before the frame commits.
fn poll(app: &mut CellarApp, now: f64, tx: &mut Tx) -> bool {
    runtime_bridge::poll(app, now, tx)
}

/// `AppSpec::on_key`: global shortcuts and Escape dismissal.
fn on_key(app: &mut CellarApp, ev: &KeyEvent, tx: &mut Tx) -> bool {
    menu::on_key(app, ev, tx)
}

/// Finder Open With / double-click delivery, and files dropped on the window.
pub(crate) fn on_open_files(app: &mut CellarApp, paths: &[PathBuf], _tx: &mut Tx) {
    runtime_bridge::open_files(app, paths);
}

/// Quit: write the session synchronously so a fast exit cannot lose it.
fn on_quit(app: &mut CellarApp, _tx: &mut Tx) {
    app.write_session_now();
}

/// The flags that ask Rune for an offscreen run: a render, a tree, a scripted
/// replay, a trace, a scene listing, or help. They all mean "do not show a
/// window", so the shell must not stage or relaunch an app bundle for them.
pub const TOOLING_FLAGS: &[&str] = &[
    "--snap",
    "--tree",
    "--script",
    "--scene",
    "--list-scenes",
    "--trace",
    "--strip",
    "--video",
    "--html",
    "--help",
    "--version",
];

/// Whether this process is an offscreen tooling run rather than a windowed one.
///
/// Rune's own [`rune::is_headless`] covers the render flags; this also treats a
/// bare `--help`/`--scene` as headless, because both finish or render without a
/// window and must not pay for a bundle relaunch first.
pub fn headless_invocation() -> bool {
    if rune::is_headless() {
        return true;
    }
    std::env::args().skip(1).any(|arg| {
        TOOLING_FLAGS
            .iter()
            .any(|flag| arg == *flag || arg.starts_with(&format!("{flag}=")))
    })
}

/// `AppSpec::init`.
///
/// A windowed launch restores the user's session. An offscreen run gets an
/// in-memory app instead, and a scene replaces it entirely: booting would read
/// `~/.cellar`, start a connect, and can block on the macOS keychain, which
/// turns `cargo run -- --snap …` into a hang.
fn init() -> CellarApp {
    if headless_invocation() {
        CellarApp::in_memory(Vec::new())
    } else {
        CellarApp::boot()
    }
}

pub fn app_spec() -> AppSpec<CellarApp> {
    AppSpec {
        min_size: Some(MIN_SIZE),
        fonts: assets::BUNDLED_FONTS,
        families: (theme::SANS_FAMILY, theme::MONO_FAMILY),
        scenes: scenes::SCENES,
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Cellar", DEFAULT_SIZE, init, view)
    }
}

/// Build the app: menus, chrome, and lifecycle hooks.
pub fn app() -> App<CellarApp> {
    let app = App::new(app_spec())
        .titlebar(Titlebar::new(TITLEBAR_HEIGHT).traffic_lights(TRAFFIC_LIGHTS.0, TRAFFIC_LIGHTS.1))
        .chrome(rune::Chrome {
            full_size_content: true,
            traffic_lights: Some(TRAFFIC_LIGHTS),
            drag_regions: true,
        })
        .color_scheme(ColorScheme::System)
        .standard_menus()
        .on_open_files(on_open_files)
        .on_quit(on_quit)
        .on_file_drag(|app: &mut CellarApp, hovering: bool, _tx| {
            app.bottom.pending_file_drop = hovering;
        });
    apply_menus(app)
}

/// Installs the menu bar. Separate so tests can build an app without one.
pub fn apply_menus(app: App<CellarApp>) -> App<CellarApp> {
    menu::apply_menus(app)
}

/// Relaunch from the staged `.app` bundle so macOS treats Cellar as an app.
pub fn relaunch_from_app_bundle() {
    cellar_app_core::domain::macos_bundle::relaunch_from_app_bundle(
        include_bytes!("../macos/Info.plist"),
        include_bytes!("../assets/icon.icns"),
    );
}

/// A headless app for tests: no disk reads beyond the registry's tolerant load.
pub fn headless_app() -> CellarApp {
    CellarApp::headless(Vec::new())
}
