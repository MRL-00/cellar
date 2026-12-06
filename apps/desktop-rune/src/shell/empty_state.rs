//! The workspace's centered landing surface: a welcome card on a fresh install,
//! or the "open a table" prompt once connections exist.

use rune::{El, TextStyle, col, icon, row, text};
use rune::{FileDialogOptions, Tx};

use crate::assets::CELLAR_MARK;
use crate::state::CellarApp;
use crate::theme::CellarPalette;
use crate::widgets;

pub fn render(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    let connections = app.model.connections().len();
    let card = if connections == 0 {
        welcome_card(app, p)
    } else {
        table_prompt(p)
    };
    col()
        .key("empty-state")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .center()
        .fill(p.bg)
        .child(
            col()
                .items_center()
                .gap(p.px(12.))
                .px(p.px(36.))
                .py(p.px(32.))
                .max_w(p.px(520.))
                .radius(p.px(12.))
                .border(1.0, p.border)
                .fill(p.panel)
                .child(icon(&CELLAR_MARK, p.px(44.)).color(p.accent).a11y_hidden())
                .child(card)
                // The footer hint is the card's last line, inside the border and
                // its bottom padding: below the card it would sit on the border.
                .child(
                    text(if connections == 0 {
                        "Connect to Postgres, inspect schemas, run SQL, and browse table data."
                    } else {
                        "Pick a connection in the sidebar, then double-click a table."
                    })
                    .w(p.px(400.))
                    .wrap()
                    .font(k.ty.small)
                    .color(p.fg_muted)
                    .align(rune::Align::Center),
                ),
        )
}

fn welcome_card(app: &CellarApp, p: &CellarPalette) -> El {
    let k = &app.theme.kit;
    col()
        .items_center()
        .gap(p.px(10.))
        .child(
            text("Welcome to Cellar")
                .font(TextStyle::new(p.px(20.), 600.))
                .color(p.fg)
                .align(rune::Align::Center),
        )
        .child(
            text("Cellar is a keyboard-first database workspace. Add a connection to start browsing.")
                .w(p.px(400.))
                .wrap()
                .font(k.ty.small)
                .color(p.fg_secondary)
                .align(rune::Align::Center),
        )
        .child(
            col()
                .w(p.px(300.))
                .gap(p.px(6.))
                .child(
                    widgets::primary_button("New connection")
                        .on_press(|app: &mut CellarApp| app.open_connection_editor(None))
                        .build(k)
                        .key("empty-new-connection"),
                )
                .child(
                    widgets::ghost_button("Import connections")
                        .on_press(|app: &mut CellarApp| {
                            app.modals.connection_import =
                                Some(crate::state::modals::ConnectionImportState {
                                    source: crate::state::modals::ImportSource::DataGrip,
                                    candidates: Vec::new(),
                                    skipped: Vec::new(),
                                    message: None,
                                    importing: false,
                                });
                        })
                        .build(k)
                        .key("empty-import-connections"),
                )
                .child(
                    widgets::ghost_button("Open SQLite database…")
                        .on_press_tx(|_app: &mut CellarApp, tx: &mut Tx| {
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
                        })
                        .build(k)
                        .key("empty-open-sqlite"),
                ),
        )
        .child(shortcuts(p))
}

fn table_prompt(p: &CellarPalette) -> El {
    col()
        .items_center()
        .gap(p.px(8.))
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
                .font(TextStyle::new(p.px(12.), 400.))
                .color(p.fg_muted)
                .align(rune::Align::Center),
        )
        .child(shortcuts(p))
}

fn shortcuts(p: &CellarPalette) -> El {
    row()
        .gap(p.px(12.))
        .items_center()
        .child(
            row()
                .items_center()
                .gap(p.px(4.))
                .child(widgets::keycap("⌘", p))
                .child(widgets::keycap("N", p))
                .child(
                    text("new connection")
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_muted),
                ),
        )
        .child(
            row()
                .items_center()
                .gap(p.px(4.))
                .child(widgets::keycap("⌘", p))
                .child(widgets::keycap("K", p))
                .child(
                    text("command palette")
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_muted),
                ),
        )
}
