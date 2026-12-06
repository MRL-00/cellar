//! The 34 point title bar: window drag region, connection breadcrumbs, the
//! query-database popover, the command-palette pill, and the panel toggles.

use rune::{Color, Cx, El, TextStyle, el, icon, row, text};
use rune_kit::{Menu, MenuItem};

use crate::assets::{
    CHEVRON_DOWN, CHEVRON_RIGHT, DATABASE, DIAGRAM, DIFF, PANEL_BOTTOM, PANEL_LEFT, PANEL_RIGHT,
    SCHEMA, SEARCH, SETTINGS, TERMINAL,
};
use crate::state::workspace_ui::tab_key;
use crate::state::{CellarApp, modals};
use crate::theme::CellarPalette;
use crate::{TITLEBAR_HEIGHT, titlebar_lead};

/// What the breadcrumbs describe for the active tab.
struct Crumbs {
    connection_id: String,
    connection: String,
    database: String,
    context: String,
    context_icon: &'static rune::Icon,
    query_tab: Option<u64>,
}

pub fn render(app: &CellarApp, cx: &mut Cx<CellarApp>, layer: &mut Vec<El>) -> El {
    let p = &app.theme.palette;
    let k = &app.theme.kit;
    let insets = cx.chrome_insets();
    let width = cx.window_size().0;

    let mut bar = row()
        .key("titlebar")
        .w_full()
        .h(TITLEBAR_HEIGHT)
        .items_center()
        .gap(p.px(6.))
        .pl(titlebar_lead(insets.leading, p.px(10.)))
        .pr(insets.trailing + p.px(10.))
        .fill(p.panel)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.grid_line)
        .window_drag()
        .on_double_press_tx(|_app: &mut CellarApp, tx: &mut rune::Tx| tx.toggle_maximized());

    if let Some(crumbs) = crumbs(app) {
        bar = bar
            .child(
                el().mx(p.px(4.))
                    .h(p.px(16.))
                    .w(1.0)
                    .fill(p.border)
                    .a11y_hidden(),
            )
            .child(connection_crumb(&crumbs.connection, p))
            .child(separator(p))
            .child(database_crumb(app, &crumbs, layer))
            .child(separator(p))
            .child(context_crumb(&crumbs, p));
    } else {
        bar = bar.child(text("Cellar").font(k.ty.small).color(p.fg_secondary));
    }

    // GPUI centres the palette pill on the bar itself: `left: 50%`, `ml(-160)`.
    let pill_left = ((width - p.px(320.)) / 2.0).max(0.0);
    bar = bar
        .child(el().grow(1.0))
        .child(command_pill(p, pill_left))
        .child(el().grow(1.0))
        .child(toggle(
            app,
            "toggle-left-panel",
            &PANEL_LEFT,
            "Toggle sidebar",
            "Toggle sidebar (⌘B)",
            app.panels.sidebar_open,
            |app: &mut CellarApp| {
                app.toggle_sidebar();
            },
        ))
        .child(toggle(
            app,
            "toggle-bottom-panel",
            &PANEL_BOTTOM,
            "Toggle bottom panel",
            "Toggle bottom panel (⌘J)",
            app.panels.bottom_panel_open,
            |app: &mut CellarApp| {
                app.toggle_bottom_panel();
            },
        ))
        .child(toggle(
            app,
            "toggle-right-panel",
            &PANEL_RIGHT,
            "Toggle AI drawer",
            "Toggle AI drawer (⌘L)",
            app.panels.ai_panel_open,
            |app: &mut CellarApp| {
                app.toggle_ai_panel();
            },
        ))
        .child(
            el().mx(p.px(2.))
                .h(p.px(16.))
                .w(1.0)
                .fill(p.border)
                .a11y_hidden(),
        )
        .child(toggle(
            app,
            "toggle-settings",
            &SETTINGS,
            "Settings",
            "Settings (⌘,)",
            app.modals.settings.is_some(),
            |app: &mut CellarApp| {
                app.open_settings(
                    cellar_app_core::domain::settings_search::SettingsCategory::Appearance,
                );
            },
        ));
    bar
}

fn crumbs(app: &CellarApp) -> Option<Crumbs> {
    use cellar_app_core::model::TabKind;
    let tab = app.model.active_tab()?;
    let (connection_id, database, context, context_icon, query_tab) = match &tab.kind {
        TabKind::Table { target, .. } => (
            target.connection_id.as_str(),
            target.database.as_str(),
            target.schema.as_str(),
            &SCHEMA,
            None,
        ),
        TabKind::Query { target, .. } => (
            target.connection_id.as_str(),
            target.database.as_str(),
            tab.title.as_str(),
            &TERMINAL,
            Some(tab.id),
        ),
        TabKind::ErDiagram { target, .. } => (
            target.connection_id.as_str(),
            target.database.as_str(),
            tab.title.as_str(),
            &DIAGRAM,
            None,
        ),
        TabKind::SchemaCompare { config, .. } => {
            let connection_id = config
                .source
                .live_connection_id()
                .or_else(|| config.target.live_connection_id())?;
            let database = config
                .source
                .database()
                .or_else(|| config.target.database())
                .unwrap_or("snapshot");
            (connection_id, database, tab.title.as_str(), &DIFF, None)
        }
    };
    let config = app
        .model
        .connections()
        .iter()
        .find(|config| config.id == connection_id)?;
    Some(Crumbs {
        connection_id: config.id.clone(),
        connection: config.name.clone(),
        database: database.to_owned(),
        context: context.to_owned(),
        context_icon,
        query_tab,
    })
}

fn crumb(label: &str, glyph: Option<&'static rune::Icon>, p: &CellarPalette) -> El {
    let mut item = row()
        .max_w(p.px(130.))
        .items_center()
        .gap(p.px(5.))
        .px(p.px(6.))
        .py(p.px(3.))
        .radius(p.px(4.));
    if let Some(glyph) = glyph {
        item = item.child(icon(glyph, p.px(12.)).color(p.fg_tertiary).a11y_hidden());
    }
    item.child(
        text(label)
            .font(TextStyle::new(p.px(12.), 400.))
            .color(p.fg_secondary)
            .truncate(),
    )
}

fn connection_crumb(connection: &str, p: &CellarPalette) -> El {
    crumb(connection, Some(&DATABASE), p).key("titlebar-connection")
}

fn database_crumb(app: &CellarApp, crumbs: &Crumbs, layer: &mut Vec<El>) -> El {
    let p = &app.theme.palette;
    let engine = app
        .model
        .connections()
        .iter()
        .find(|config| config.id == crumbs.connection_id)
        .map(|config| config.engine);
    let dot = engine
        .and_then(|engine| rune::color::hex(cellar_app_core::theme_tokens::engine_color(engine)))
        .unwrap_or(p.accent);
    let mut crumb = row()
        .max_w(p.px(130.))
        .items_center()
        .gap(p.px(5.))
        .px(p.px(6.))
        .py(p.px(3.))
        .radius(p.px(4.))
        .child(
            el().size(p.px(6.), p.px(6.))
                .radius(p.px(3.))
                .fill(dot)
                .a11y_hidden(),
        );

    let Some(tab_id) = crumbs.query_tab else {
        return crumb.child(
            text(&crumbs.database)
                .font(TextStyle::new(p.px(12.), 400.))
                .color(p.fg_secondary)
                .truncate(),
        );
    };

    crumb = crumb
        .key("switch-query-database")
        .cursor(rune::Cursor::Pointer)
        .hover_fill(p.panel_raised)
        .help("Switch database")
        .on_any_press(move |app: &mut CellarApp, button, point, _tx| {
            if button != rune::PointerButton::Primary
                || point.x < 0.0
                || point.y < 0.0
                || point.x > point.w
                || point.y > point.h
            {
                return;
            }
            app.modals.menus.query_database = Some(modals::QueryDatabaseMenuState {
                tab_id,
                x: point.window_x,
                y: point.window_y,
            });
        })
        .no_window_drag()
        .child(
            text(&crumbs.database)
                .font(TextStyle::new(p.px(12.), 400.))
                .color(p.fg_secondary)
                .truncate(),
        )
        .child(
            icon(&CHEVRON_DOWN, p.px(10.))
                .color(p.fg_tertiary)
                .a11y_hidden(),
        );

    let open = app
        .modals
        .menus
        .query_database
        .as_ref()
        .is_some_and(|menu| menu.tab_id == tab_id);
    let selected = crumbs.database.clone();
    let mut menu = Menu::new("query-database")
        .label("Query database")
        .trigger(crumb)
        .open(open)
        .on_close(|app: &mut CellarApp| app.modals.menus.query_database = None);
    for database in app.model.databases(&crumbs.connection_id) {
        let name = database.name.clone();
        let checked = name == selected;
        menu = menu.item(MenuItem::new(name.clone()).checked(checked).on_select_tx(
            move |app: &mut CellarApp, _tx| {
                app.modals.menus.query_database = None;
                switch_database(app, tab_id, name.clone());
            },
        ));
    }
    if app.model.databases(&crumbs.connection_id).is_empty() {
        menu = menu.item(MenuItem::new("No schemas loaded").badge("—"));
    }
    menu.build(&app.theme.kit, layer)
}

fn context_crumb(crumbs: &Crumbs, p: &CellarPalette) -> El {
    crumb(&crumbs.context, Some(crumbs.context_icon), p).key("titlebar-context")
}

fn separator(p: &CellarPalette) -> El {
    icon(&CHEVRON_RIGHT, p.px(11.))
        .color(p.fg_disabled)
        .a11y_hidden()
}

fn command_pill(p: &CellarPalette, left: f32) -> El {
    row()
        .key("open-command-palette")
        .absolute(left, p.px(5.))
        .w(p.px(320.))
        .h(p.px(24.))
        .items_center()
        .gap(p.px(8.))
        .px(p.px(8.))
        .radius(p.px(5.))
        .border(1.0, p.border)
        .fill(p.inset)
        .hover_border(p.border_strong)
        .no_window_drag()
        .cursor(rune::Cursor::Pointer)
        .help("Search tables, columns, and queries (⌘K)")
        .on_press(|app: &mut CellarApp| app.toggle_command_palette())
        .child(icon(&SEARCH, p.px(12.)).color(p.fg_muted).a11y_hidden())
        .child(
            text("Search tables, columns, queries…")
                .font(TextStyle::new(p.px(12.), 400.))
                .color(p.fg_muted)
                .grow(1.0)
                .truncate(),
        )
        .child(crate::widgets::keycap("⌘", p))
        .child(crate::widgets::keycap("K", p))
}

fn toggle(
    app: &CellarApp,
    key: &'static str,
    glyph: &'static rune::Icon,
    label: &'static str,
    tooltip: &'static str,
    active: bool,
    on_press: impl Fn(&mut CellarApp) + 'static,
) -> El {
    let p = &app.theme.palette;
    // A borderless ghost toggle, as GPUI renders the panel buttons: a soft accent
    // wash while the panel is open, a raised wash on hover, and no box of any kind.
    row()
        .key(key)
        .size(p.px(22.), p.px(22.))
        .center()
        .radius(p.px(4.))
        .no_window_drag()
        .hover_group()
        .fill(if active {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(p.panel_raised)
        .cursor(rune::Cursor::Pointer)
        .help(tooltip)
        .on_press(on_press)
        .child(
            icon(glyph, p.px(12.))
                .color(if active { p.accent } else { p.fg_tertiary })
                .group_color(p.fg)
                .label(label),
        )
}

/// Point a query tab at another database and drop the results it can no longer
/// claim.
fn switch_database(app: &mut CellarApp, tab_id: u64, database: String) {
    if !app.model.set_query_database(tab_id, database) {
        return;
    }
    if let Some(editor) = app.query_editors.get_mut(&tab_key(tab_id)) {
        editor.result.clear();
        editor.completions.clear();
        editor.completion_open = false;
        editor.running = false;
        editor.cancel_token = None;
        editor.clear_diagnostics();
    }
}
