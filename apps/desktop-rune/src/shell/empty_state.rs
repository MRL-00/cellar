//! The workspace's centered landing surface: a welcome card on a fresh install,
//! or the "open a table" prompt once connections exist. Both mirror the GPUI
//! shell's spacing: a 540 point card with 36 point padding on a fresh install,
//! and an unframed prompt once there is something to open.

use rune::{El, TextStyle, col, icon, row, text};
use rune::{FileDialogOptions, Tx};

use crate::assets::{CELLAR_MARK, DATABASE, PLUS, UPLOAD};
use crate::state::CellarApp;
use crate::theme::CellarPalette;
use crate::widgets;

pub fn render(app: &CellarApp, p: &CellarPalette) -> El {
    let connections = app.model.connections().len();
    let body = if connections == 0 {
        welcome_card(app, p)
    } else {
        table_prompt(app, p)
    };
    col()
        .key("empty-state")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .center()
        .fill(p.bg)
        .child(body)
}

fn welcome_card(app: &CellarApp, p: &CellarPalette) -> El {
    col()
        .key("empty-welcome-card")
        .items_center()
        .w_full()
        .max_w(p.px(540.))
        .px(p.px(36.))
        .pt(p.px(36.))
        .pb(p.px(28.))
        .radius(p.px(12.))
        .border(1.0, p.border)
        .fill(p.panel)
        .child(
            row().mb(p.px(18.)).center().child(
                row()
                    .size(p.px(76.), p.px(76.))
                    .center()
                    .radius(p.px(38.))
                    .fill(p.accent.alpha(0.10))
                    .child(icon(&CELLAR_MARK, p.px(48.)).color(p.accent).a11y_hidden()),
            ),
        )
        .child(
            text("Welcome to Cellar")
                .mb(p.px(4.))
                .font(TextStyle::new(p.px(21.), 600.))
                .color(p.fg)
                .align(rune::Align::Center),
        )
        .child(
            text("Connect to Postgres, inspect schemas, run SQL, and browse table data.")
                .mb(p.px(22.))
                .wrap()
                .font(TextStyle::new(p.px(13.), 400.))
                .color(p.fg_secondary)
                .align(rune::Align::Center),
        )
        .child(actions(p))
        .child(shortcuts(app, p))
        .child(
            row()
                .w_full()
                .mt(p.px(20.))
                .pt(p.px(14.))
                .center()
                .gap(p.px(4.))
                .border_sides([1.0, 0.0, 0.0, 0.0], p.border_divider)
                .child(
                    text("v0.1.0 · MIT licensed · no telemetry")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                ),
        )
}

fn actions(p: &CellarPalette) -> El {
    col()
        .w_full()
        .gap(p.px(6.))
        .mb(p.px(22.))
        .child(
            row()
                .key("empty-new-connection")
                .w_full()
                .h(p.px(32.))
                .center()
                .gap(p.px(8.))
                .radius(p.px(6.))
                .fill(p.accent)
                .cursor(rune::Cursor::Pointer)
                .help("New connection (⌘N)")
                .on_press(|app: &mut CellarApp| app.open_connection_editor(None))
                .child(icon(&PLUS, p.px(12.)).color(p.accent_fg).a11y_hidden())
                .child(
                    text("New connection")
                        .font(TextStyle::new(p.px(13.), 500.))
                        .color(p.accent_fg),
                ),
        )
        .child(
            ghost_shell("empty-import-connections", &UPLOAD, "Import connections", p).on_press(
                |app: &mut CellarApp| {
                    app.modals.connection_import =
                        Some(crate::state::modals::ConnectionImportState {
                            source: crate::state::modals::ImportSource::DataGrip,
                            candidates: Vec::new(),
                            skipped: Vec::new(),
                            message: None,
                            importing: false,
                        });
                },
            ),
        )
        .child(
            ghost_shell("empty-open-sqlite", &DATABASE, "Open SQLite database…", p).on_press_tx(
                |_app: &mut CellarApp, tx: &mut Tx| {
                    let options = FileDialogOptions {
                        title: "Open SQLite database".into(),
                        ..FileDialogOptions::new()
                    }
                    .filter("SQLite", &["db", "sqlite", "sqlite3"]);
                    tx.open_file(options, |app: &mut CellarApp, result, _tx| {
                        if let Ok(Some(path)) = result {
                            app.open_sqlite_files(&[path]);
                        }
                    });
                },
            ),
        )
}

/// A 32 point secondary action: a hairline box on the muted panel, brightening
/// on hover. The caller attaches its press handler.
fn ghost_shell(
    key: &'static str,
    glyph: &'static rune::Icon,
    label: &'static str,
    p: &CellarPalette,
) -> El {
    row()
        .key(key)
        .w_full()
        .h(p.px(32.))
        .center()
        .gap(p.px(8.))
        .radius(p.px(6.))
        .border(1.0, p.border)
        .fill(p.panel_muted)
        .hover_fill(p.panel_raised)
        .hover_border(p.border_strong)
        .cursor(rune::Cursor::Pointer)
        .help(label)
        .child(icon(glyph, p.px(12.)).color(p.fg_tertiary).a11y_hidden())
        .child(
            text(label)
                .font(TextStyle::new(p.px(13.), 400.))
                .color(p.fg_secondary),
        )
}

fn table_prompt(app: &CellarApp, p: &CellarPalette) -> El {
    col()
        .items_center()
        .gap(p.px(8.))
        .child(icon(&CELLAR_MARK, p.px(44.)).color(p.accent).a11y_hidden())
        .child(
            text("Open a table to begin")
                .font(TextStyle::new(p.px(15.), 600.))
                .color(p.fg)
                .align(rune::Align::Center),
        )
        .child(
            text("Expand a connection, then click a table to load rows — or press ⌘T for a new SQL editor.")
                .w(p.px(360.))
                .wrap()
                .mb(p.px(6.))
                .font(TextStyle::new(p.px(12.5), 400.).lh(p.px(18.75)))
                .color(p.fg_muted)
                .align(rune::Align::Center),
        )
        .child(shortcuts(app, p))
}

fn shortcuts(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let shortcut = |keys: [&'static str; 2], label: &'static str| {
        row()
            .items_center()
            .gap(p.px(4.))
            .child(widgets::keycap(keys[0], p))
            .child(widgets::keycap(keys[1], p))
            .child(text(label).font(k.ty.small).color(p.fg_muted))
    };
    row()
        .justify_center()
        .gap(p.px(16.))
        .child(shortcut(["⌘", "K"], "command palette"))
        .child(shortcut(["⌘", "N"], "new connection"))
        .child(shortcut(["⌘", ","], "settings"))
}
