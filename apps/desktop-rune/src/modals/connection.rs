//! The connection editor: engine picker, General, SSH, SSL, and Options tabs,
//! plus the footer that tests, duplicates, deletes, cancels, and saves.

use super::connection_actions::{
    can_save, delete_connection, duplicate_connection, save_connection, test_connection,
};
use super::connection_labels::{
    ENGINES, database_label, engine_color, engine_label, env_label, host_label, password_label,
    select_engine, ssl_mode_label, user_label,
};
use super::*;
use crate::assets::DATABASE;
use crate::state::modals::{ConnectionEditorState, ConnectionEditorTab, EditorBusy};
use cellar_app_core::domain::connection_helpers;
use cellar_core::driver::{Engine, EnvTag, SslMode};

/// Connection accent swatches offered inline.
const SWATCHES: [&str; 7] = [
    "#4f8ff7", "#f6a44a", "#d97a5a", "#5bb8e0", "#a78bfa", "#4ade80", "#f87171",
];

/// The open editor, for lenses and handlers.
pub(super) fn editor_mut(app: &mut CellarApp) -> &mut ConnectionEditorState {
    app.modals
        .connection_editor
        .as_mut()
        .expect("connection editor open")
}

pub(super) fn connection_editor(app: &CellarApp, p: &CellarPalette, vp: Viewport) -> Option<El> {
    let editor = app.modals.connection_editor.as_ref()?;
    let k = &app.theme.kit;
    let existing = editor.original.is_some();
    let busy = editor.busy.is_some();
    let can_save = can_save(editor) && !busy;

    let tabs = ui::tab_strip(p)
        .key("editor-tabs")
        .child(tab_tabs(editor, p));
    let contents = match editor.tab {
        ConnectionEditorTab::General => general_panel(editor, p, k),
        ConnectionEditorTab::Ssh => connection_ssh::ssh_panel(editor, p, k),
        ConnectionEditorTab::Ssl => ssl_panel(editor, p),
        ConnectionEditorTab::Options => options_panel(editor, p, k),
    };
    let body = col()
        .w_full()
        .min_h(0.0)
        .max_h(vp.body_height(p, 130.))
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .padding(p.px(14.))
        .gap(p.px(14.))
        .child(engine_picker(editor, p))
        .child(tabs)
        .child(contents);

    let close = |app: &mut CellarApp| dismiss(app, Dialog::ConnectionEditor);
    Some(ui::panel(
        "connection-editor",
        p,
        vp,
        PanelSize::auto(760.0),
        ui::header(
            "connection-editor",
            editor.title(),
            Some(&DATABASE),
            None,
            p,
            close,
        ),
        body,
        footer(editor, existing, can_save, p),
    ))
}

fn tab_tabs(editor: &ConnectionEditorState, p: &CellarPalette) -> El {
    let mut strip = row().gap(p.px(2.));
    for (value, glyph, label, dot) in [
        (ConnectionEditorTab::General, &DATABASE, "General", false),
        (
            ConnectionEditorTab::Ssh,
            &crate::assets::SSH,
            "SSH tunnel",
            editor.ssh_enabled,
        ),
        (
            ConnectionEditorTab::Ssl,
            &crate::assets::LOCK,
            "SSL / TLS",
            editor.ssl_mode != SslMode::Disable,
        ),
        (
            ConnectionEditorTab::Options,
            &crate::assets::SETTINGS,
            "Options",
            false,
        ),
    ] {
        strip = strip.child(
            ui::tab(
                format!("editor-tab-{}", value.label()),
                glyph,
                label,
                editor.tab == value,
                dot,
                p,
            )
            .on_press(move |app: &mut CellarApp| {
                editor_mut(app).tab = value;
            }),
        );
    }
    strip
}

/// Every engine, with its brand mark and display name.
fn engine_picker(editor: &ConnectionEditorState, p: &CellarPalette) -> El {
    let mut grid = row()
        .w_full()
        .flex_wrap()
        .gap(p.px(6.))
        .key("editor-engines");
    for engine in ENGINES {
        let active = editor.engine == engine;
        let brand = ui::parse_hex(engine_color(engine)).unwrap_or(p.accent);
        grid = grid.child(
            col()
                .key(format!("editor-engine-{}", engine.as_str()))
                .w(p.px(98.))
                .h(p.px(62.))
                .center()
                .gap(p.px(6.))
                .radius(p.px(6.))
                .border(
                    if active { 1.5 } else { 1.0 },
                    if active { p.accent } else { p.border },
                )
                .fill(p.panel_muted)
                .hover_fill(p.panel_raised)
                .on_press(move |app: &mut CellarApp| select_engine(app, engine))
                .child(
                    row()
                        .size(p.px(26.), p.px(26.))
                        .center()
                        .radius(p.px(6.))
                        .border(1.0, brand.alpha(0.24))
                        .fill(brand.alpha(0.08))
                        .child(icon(crate::assets::engine_icon(engine), p.px(17.)).color(brand)),
                )
                .child(
                    text(engine_label(engine))
                        .font(TextStyle::new(p.px(11.5), if active { 500. } else { 400. }))
                        .color(if active { p.fg } else { p.fg_secondary }),
                ),
        );
    }
    grid
}

fn general_panel(editor: &ConnectionEditorState, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    let engine = editor.engine;
    let sqlite = engine == Engine::Sqlite;
    let convex = engine == Engine::Convex;
    let cosmos = engine == Engine::Cosmos;

    let mut form = col().w_full().gap(p.px(10.)).key("editor-general");
    form = form.child(ui::form_row(
        "Name",
        Some("Shown in the sidebar"),
        p,
        ui::field_box(
            ui::input(
                &editor.name,
                connection_helpers::name_placeholder(engine),
                false,
                p,
            )
            .on_edit(|app: &mut CellarApp| &mut editor_mut(app).name)
            .build(k)
            .key("editor-name")
            .grow(1.0),
            p,
        ),
    ));
    if !sqlite {
        let host_placeholder = connection_helpers::host_placeholder(engine);
        form = form.child(ui::form_row(
            host_label(engine),
            None,
            p,
            row()
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .gap(p.px(6.))
                .child(ui::field_box(
                    ui::input(&editor.host, host_placeholder, true, p)
                        .on_edit(|app: &mut CellarApp| &mut editor_mut(app).host)
                        .build(k)
                        .key("editor-host")
                        .grow(1.0),
                    p,
                ))
                .child(
                    text(":")
                        .font(TextStyle::new(p.px(12.), 400.))
                        .color(p.fg_muted),
                )
                .child(
                    row().w(p.px(70.)).child(ui::field_box(
                        ui::input(&editor.port, "0", true, p)
                            .on_edit(|app: &mut CellarApp| &mut editor_mut(app).port)
                            .build(k)
                            .key("editor-port")
                            .grow(1.0),
                        p,
                    )),
                ),
        ));
    }
    if !convex {
        form = form.child(ui::form_row(
            database_label(engine),
            cosmos.then_some("Optional — leave blank to list every database"),
            p,
            if sqlite {
                sqlite_picker(editor, p, k)
            } else {
                ui::field_box(
                    ui::input(
                        &editor.database,
                        connection_helpers::database_placeholder(engine),
                        true,
                        p,
                    )
                    .on_edit(|app: &mut CellarApp| &mut editor_mut(app).database)
                    .build(k)
                    .key("editor-database")
                    .grow(1.0),
                    p,
                )
            },
        ));
    }
    if !sqlite && !convex && !cosmos {
        form = form.child(ui::form_row(
            user_label(engine),
            None,
            p,
            ui::field_box(
                ui::input(
                    &editor.user,
                    connection_helpers::user_placeholder(engine),
                    true,
                    p,
                )
                .on_edit(|app: &mut CellarApp| &mut editor_mut(app).user)
                .build(k)
                .key("editor-user")
                .grow(1.0),
                p,
            ),
        ));
    }
    if !sqlite {
        form = form.child(ui::form_row(
            password_label(engine),
            Some(password_hint(editor)),
            p,
            ui::field_box(
                ui::input(
                    &editor.password,
                    connection_helpers::password_placeholder(engine, editor.original.is_some()),
                    true,
                    p,
                )
                .secure()
                .on_edit(|app: &mut CellarApp| &mut editor_mut(app).password)
                .build(k)
                .key("editor-password")
                .grow(1.0),
                p,
            ),
        ));
    }
    form.child(ui::divider(p))
        .child(ui::form_row(
            "Accent",
            Some("Visual marker — protects against running on prod by mistake"),
            p,
            swatches(editor, p, k),
        ))
        .child(ui::form_row("Environment", None, p, environment(editor, p)))
}

/// SQLite's database field is a real file picker, not a typed path.
fn sqlite_picker(editor: &ConnectionEditorState, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    row()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .gap(p.px(6.))
        .child(ui::field_box(
            ui::input(&editor.database, "/path/to/database.sqlite", true, p)
                .on_edit(|app: &mut CellarApp| &mut editor_mut(app).database)
                .build(k)
                .key("editor-database")
                .grow(1.0),
            p,
        ))
        .child(
            ui::button(
                "editor-pick-file",
                "Choose…",
                ButtonKind::Secondary,
                true,
                p,
            )
            .on_press_tx(|_: &mut CellarApp, tx: &mut rune::Tx| {
                tx.open_file(
                    rune::FileDialogOptions::new().filter("SQLite", &["sqlite", "db", "sqlite3"]),
                    |app: &mut CellarApp, result, _| {
                        let Ok(Some(path)) = result else {
                            return;
                        };
                        let name = path
                            .file_stem()
                            .and_then(|stem| stem.to_str())
                            .unwrap_or("SQLite database")
                            .to_owned();
                        let editor = editor_mut(app);
                        if editor.name.text.trim().is_empty() {
                            editor.name.replace_text(name);
                        }
                        editor
                            .database
                            .replace_text(path.to_string_lossy().into_owned());
                    },
                );
            }),
        )
}

fn password_hint(editor: &ConnectionEditorState) -> &'static str {
    match (editor.original.is_some(), editor.engine) {
        (true, _) => "Leave blank to keep the saved secret",
        (false, Engine::Firestore) => "JSON/token; stored in the OS keychain",
        (false, Engine::Convex) => "Stored in the OS keychain",
        (false, Engine::Cosmos) => "Primary key from the Azure portal",
        (false, _) => "Stored in the OS keychain",
    }
}

fn swatches(editor: &ConnectionEditorState, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    let current = editor.color.text.trim().to_owned();
    let mut swatches = row().gap(p.px(4.)).key("editor-swatches");
    for hex in SWATCHES {
        swatches = swatches.child(
            ui::swatch(
                format!("editor-color-{hex}"),
                hex,
                current.eq_ignore_ascii_case(hex),
                p,
            )
            .on_press(move |app: &mut CellarApp| {
                editor_mut(app).color.replace_text(hex);
            }),
        );
    }
    swatches.child(
        ui::field_box(
            ui::input(&editor.color, "#a78bfa", true, p)
                .on_edit(|app: &mut CellarApp| &mut editor_mut(app).color)
                .build(k)
                .key("editor-color")
                .w(p.px(96.)),
            p,
        )
        .w(p.px(104.))
        .grow(0.0),
    )
}

fn environment(editor: &ConnectionEditorState, p: &CellarPalette) -> El {
    let mut track = ui::segment_track(p).key("editor-environment");
    for env in [EnvTag::Prod, EnvTag::Staging, EnvTag::Dev, EnvTag::Local] {
        track = track.child(
            ui::segment(
                format!("editor-env-{}", env_label(env)),
                env_label(env),
                editor.env_tag == env,
                p,
            )
            .on_press(move |app: &mut CellarApp| {
                editor_mut(app).env_tag = env;
            }),
        );
    }
    let mut line = row().items_center().child(track);
    if editor.env_tag == EnvTag::Prod {
        line = line.child(
            row()
                .ml(p.px(8.))
                .items_center()
                .gap(p.px(4.))
                .child(
                    icon(&crate::assets::TRIANGLE_ALERT, p.px(10.))
                        .color(p.prod)
                        .a11y_hidden(),
                )
                .child(
                    text("prod asks you to confirm before changing data")
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.prod),
                ),
        );
    }
    line
}

fn ssl_panel(editor: &ConnectionEditorState, p: &CellarPalette) -> El {
    let enabled = editor.ssl_mode != SslMode::Disable;
    let mut form = col().w_full().gap(p.px(10.)).key("editor-ssl");
    form = form.child(ui::form_row(
        "Use SSL / TLS",
        None,
        p,
        ui::toggle("editor-ssl-toggle", enabled, p).on_press(|app: &mut CellarApp| {
            let editor = editor_mut(app);
            editor.ssl_mode = if editor.ssl_mode == SslMode::Disable {
                connection_helpers::default_ssl(editor.engine)
            } else {
                SslMode::Disable
            };
        }),
    ));
    if enabled {
        let mut track = ui::segment_track(p).key("editor-ssl-modes");
        for mode in [
            SslMode::Disable,
            SslMode::Prefer,
            SslMode::Require,
            SslMode::VerifyCa,
            SslMode::VerifyFull,
        ] {
            track = track.child(
                ui::segment(
                    format!("editor-ssl-{}", ssl_mode_label(mode)),
                    ssl_mode_label(mode),
                    editor.ssl_mode == mode,
                    p,
                )
                .on_press(move |app: &mut CellarApp| {
                    editor_mut(app).ssl_mode = mode;
                }),
            );
        }
        form = form.child(ui::form_row("SSL mode", None, p, track));
        form = form.child(ui::hint(
            "Certificate, CA, and client-key files are read from the connection's saved \
             settings; a new certificate pair is not collected by this dialog yet.",
            p,
        ));
    }
    form
}

fn options_panel(editor: &ConnectionEditorState, p: &CellarPalette, k: &rune_kit::Kit) -> El {
    col()
        .w_full()
        .gap(p.px(10.))
        .key("editor-options")
        .child(ui::form_row(
            "Application name",
            Some("Sent to the server so your session is identifiable"),
            p,
            ui::field_box(
                ui::input(&editor.application_name, "Cellar", true, p)
                    .on_edit(|app: &mut CellarApp| &mut editor_mut(app).application_name)
                    .build(k)
                    .key("editor-application-name")
                    .grow(1.0),
                p,
            ),
        ))
        .child(ui::form_row(
            "Read only",
            None,
            p,
            row()
                .items_center()
                .gap(p.px(8.))
                .child(ui::toggle("editor-read-only", false, p).opacity(0.4))
                .child(ui::hint("Session read-only is not persisted yet", p)),
        ))
        .child(ui::form_row(
            "Statement timeout",
            None,
            p,
            ui::value_box("Not configured per connection", p).opacity(0.7),
        ))
}

// ---------------------------------------------------------------------------------------------
// Footer
// ---------------------------------------------------------------------------------------------

fn footer(editor: &ConnectionEditorState, existing: bool, can_save: bool, p: &CellarPalette) -> El {
    let busy = editor.busy;
    let testing = busy == Some(EditorBusy::Testing);
    let saving = busy == Some(EditorBusy::Saving);
    let idle = busy.is_none();

    let mut band = col()
        .w_full()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .fill(p.panel_muted);
    if idle && let Some(message) = editor.message.as_ref() {
        band = band.child(feedback(message, p));
    }
    band.child(
        row()
            .w_full()
            .h(p.px(FOOTER_HEIGHT))
            .px(p.px(12.))
            .items_center()
            .gap(p.px(8.))
            .child(ui::press_if(
                idle,
                ui::button(
                    "editor-test",
                    if testing {
                        "Testing…"
                    } else {
                        "Test connection"
                    },
                    ButtonKind::Secondary,
                    idle,
                    p,
                ),
                test_connection,
            ))
            .child(el().grow(1.0))
            .child(ui::press_if(
                idle,
                ui::button("editor-duplicate", "Duplicate", ButtonKind::Ghost, idle, p),
                duplicate_connection,
            ))
            .child(ui::press_if(
                idle && existing,
                ui::button(
                    "editor-delete",
                    "Delete",
                    ButtonKind::Ghost,
                    idle && existing,
                    p,
                ),
                delete_connection,
            ))
            .child(
                ui::button("editor-cancel", "Cancel", ButtonKind::Secondary, idle, p)
                    .on_press(|app: &mut CellarApp| dismiss(app, Dialog::ConnectionEditor)),
            )
            .child(ui::press_if(
                can_save,
                ui::button(
                    "editor-save",
                    if saving {
                        "Saving…"
                    } else if existing {
                        "Save changes"
                    } else {
                        "Save"
                    },
                    ButtonKind::Primary,
                    can_save,
                    p,
                ),
                save_connection,
            )),
    )
}

/// The multi-line status banner stays inside the dialog: a failed test never
/// closes the editor, and a long server error is scrollable rather than clipped.
fn feedback(message: &Result<String, String>, p: &CellarPalette) -> El {
    let (body, colour, glyph) = match message {
        Ok(body) => (body, p.fg_secondary, &crate::assets::CHECK),
        Err(body) => (body, p.warn, &crate::assets::TRIANGLE_ALERT),
    };
    col()
        .key("editor-feedback")
        .w_full()
        .max_h(p.px(144.))
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_divider)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .px(p.px(12.))
        .py(p.px(8.))
        .child(
            row()
                .w_full()
                .items_center()
                .gap(p.px(6.))
                .child(icon(glyph, p.px(12.)).color(colour).a11y_hidden())
                .child(ui::status_line(body.clone(), colour, p).grow(1.0)),
        )
}
