//! The query toolbar: run/format/wrap/explain actions, templates, and the
//! database selector chip.

use rune::{El, TextStyle, el, icon, row, text};
use rune_kit::Kit;

use super::query::QueryView;
use super::{
    action, dialect_label, engine_color, first_line, icon_action, keycap, pill, query_completion,
    query_format, text_button, view_state,
};
use crate::assets::{
    CHEVRON_DOWN, CHEVRON_RIGHT, DATABASE, FORMAT, PLAY, PLAY_SMALL, STAR, STOP, TREE, WRAP,
};
use crate::state::{BottomPanelTabChoice, CellarApp};
use cellar_core::driver::Engine;
use cellar_core::query::PlanMode;

/// The Templates dropdown's toggle name.
pub(super) const TEMPLATES_FLAG: &str = "query-templates-open";

pub(super) fn templates_open() -> bool {
    view_state::flag(TEMPLATES_FLAG)
}

pub(super) fn toggle_templates() {
    view_state::toggle_flag(TEMPLATES_FLAG);
}

pub(super) fn close_templates() {
    view_state::set_flag(TEMPLATES_FLAG, false);
}

pub(super) fn toolbar(view: &QueryView<'_>, k: &Kit) -> El {
    view.toolbar_body(k)
}

pub(super) fn database_menu(view: &QueryView<'_>, k: &Kit) -> Option<El> {
    view.database_menu_body(k)
}

impl QueryView<'_> {
    pub(super) fn toolbar_body(&self, k: &Kit) -> El {
        let p = self.p;
        let id = self.tab_id;
        let engine = self.engine();
        let running = self.running();
        let confirm = self.editor.confirm_count > 0;
        let format_enabled =
            !self.sql().trim().is_empty() && query_format::would_change(self.sql(), engine);
        let can_save = !self.sql().trim().is_empty();
        let statements = cellar_sql::split_statements(self.sql()).len();
        let wrap = self.editor.wrap;
        let explain_idle = !self.app.bottom.plan_loading;

        let mut run = row()
            .key("query-run")
            .h(p.px(22.))
            .px(p.px(8.))
            .center()
            .gap(p.px(5.))
            .radius(p.px(4.))
            .fill(if confirm { p.prod } else { p.accent })
            .border(1.0, if confirm { p.prod } else { p.accent })
            .child(
                icon(&PLAY_SMALL, p.px(11.))
                    .color(p.accent_fg)
                    .a11y_hidden(),
            )
            .child(
                text(self.run_label())
                    .font(TextStyle::new(p.px(11.5), 500.))
                    .color(p.accent_fg),
            )
            .child(keycap("⌘⏎", true, p))
            .opacity(if running { 0.45 } else { 1.0 });
        run = action(run, !running, move |app| app.spawn_run_query(id));

        let mut toolbar = row()
            .key("query-toolbar")
            .w_full()
            .h(p.px(30.))
            .items_center()
            .gap(p.px(4.))
            .px(p.px(6.))
            .fill(p.panel)
            .child(run)
            .children(running.then(|| {
                row()
                    .key("query-cancel")
                    .h(p.px(22.))
                    .px(p.px(7.))
                    .center()
                    .gap(p.px(5.))
                    .radius(p.px(4.))
                    .border(1.0, p.border)
                    .on_press(move |app: &mut CellarApp| app.spawn_cancel_query(id))
                    .child(icon(&STOP, p.px(11.)).color(p.fg_muted).a11y_hidden())
                    .child(
                        text("Cancel")
                            .font(TextStyle::new(p.px(11.5), 400.))
                            .color(p.fg_secondary),
                    )
                    .child(keycap("⌘.", false, p))
            }))
            .children((!running).then(|| {
                text_button("query-run-all", "Run all", p)
                    .gap(p.px(5.))
                    .child(icon(&PLAY, p.px(11.)).color(p.fg_muted).a11y_hidden())
                    .child(keycap("⌘⇧⏎", false, p))
                    .on_press(move |app: &mut CellarApp| app.spawn_run_query_all(id))
            }))
            .child(el().w(1.).h(p.px(16.)).mx(p.px(3.)).fill(p.border))
            .child(action(
                icon_action("query-format", &FORMAT, p),
                format_enabled,
                move |app: &mut CellarApp| {
                    let engine = query_engine(app, id);
                    let sql = app
                        .query_editor(id)
                        .map(|editor| editor.sql.text.clone())
                        .unwrap_or_default();
                    super::set_query_sql(app, id, query_format::format_sql(&sql, engine));
                    query_completion::close(app, id);
                },
            ))
            .child(
                row()
                    .key("query-wrap")
                    .size(p.px(22.), p.px(22.))
                    .center()
                    .radius(p.px(4.))
                    .fill(if wrap { p.accent_soft } else { p.panel })
                    .hover_fill(p.panel_raised)
                    .on_press(move |app: &mut CellarApp| {
                        let editor = app.query_editor_mut(id);
                        editor.wrap = !editor.wrap;
                    })
                    .child(
                        icon(&WRAP, p.px(12.))
                            .color(if wrap { p.accent } else { p.fg_muted })
                            .a11y_hidden(),
                    ),
            )
            .child(action(
                icon_action("query-explain", &TREE, p),
                explain_idle,
                move |app: &mut CellarApp| {
                    app.reveal_bottom_panel(true, BottomPanelTabChoice::Plan);
                    app.spawn_explain_query(id, PlanMode::Estimate);
                },
            ))
            .child(action(
                text_button("query-explain-analyze", "Analyze", p),
                explain_idle,
                move |app: &mut CellarApp| {
                    app.reveal_bottom_panel(true, BottomPanelTabChoice::Plan);
                    app.spawn_explain_query(id, PlanMode::Analyze);
                },
            ))
            .child(el().w(1.).h(p.px(16.)).mx(p.px(3.)).fill(p.border))
            .child(
                text_button("query-templates", "Templates", p)
                    .gap(p.px(4.))
                    .children(
                        templates_open()
                            .then(|| icon(&CHEVRON_DOWN, p.px(10.)).color(p.accent).a11y_hidden()),
                    )
                    .children((!templates_open()).then(|| {
                        icon(&CHEVRON_RIGHT, p.px(10.))
                            .color(p.fg_muted)
                            .a11y_hidden()
                    }))
                    .on_press(|_app: &mut CellarApp| toggle_templates()),
            )
            .child(action(
                icon_action("query-save-template", &STAR, p),
                can_save,
                move |app: &mut CellarApp| {
                    let sql = app
                        .query_editor(id)
                        .map(|editor| editor.sql.text.clone())
                        .unwrap_or_default();
                    app.modals.save_template =
                        Some(crate::state::modals::SaveTemplateState::new(sql));
                },
            ))
            .child(el().grow(1.0))
            .child(
                row()
                    .min_w(0.0)
                    .items_center()
                    .gap(p.px(6.))
                    .child(
                        text("statement under cursor:")
                            .font(TextStyle::new(p.px(10.5), 400.))
                            .color(p.fg_muted),
                    )
                    .child(
                        text(first_line(&self.current_statement()))
                            .font(TextStyle::new(p.px(11.), 400.).mono())
                            .color(p.fg_secondary),
                    )
                    .children((statements > 1).then(|| {
                        pill(
                            format!("{statements} statements"),
                            p.fg_muted,
                            p.panel_muted,
                            p,
                        )
                    }))
                    .child(el().w(1.).h(p.px(16.)).fill(p.border))
                    .child(
                        row()
                            .size(p.px(6.), p.px(6.))
                            .radius(p.px(3.))
                            .fill(engine_color(engine).unwrap_or(p.accent)),
                    )
                    .child(
                        text(dialect_label(engine))
                            .font(TextStyle::new(p.px(11.), 400.))
                            .color(p.fg_secondary),
                    )
                    .children(
                        self.production()
                            .then(|| pill("PROD", p.prod, p.delete_soft, p)),
                    )
                    .child(
                        text(self.summary_text())
                            .font(TextStyle::new(p.px(11.), 400.))
                            .color(p.fg_muted),
                    ),
            )
            .child(el().w(1.).h(p.px(16.)).fill(p.border))
            .child(database_chip(self));
        toolbar = toolbar.children(templates_menu(self, k));
        toolbar
    }

    /// The Templates dropdown body: saved templates plus a save shortcut.
    pub(super) fn template_menu(&self, k: &Kit) -> Option<El> {
        if !templates_open() {
            return None;
        }
        let p = self.p;
        let id = self.tab_id;
        let mut menu = rune::col()
            .key("query-templates-menu")
            .w(p.px(280.))
            .py(p.px(4.))
            .px(p.px(3.))
            .gap(p.px(1.))
            .radius(k.radius.md)
            .border(1.0, p.border_strong)
            .fill(p.panel_raised)
            .shadow(6.0, 24.0, p.overlay);
        if self.app.query_templates.is_empty() {
            menu = menu.child(
                row().h(p.px(24.)).px(p.px(8.)).items_center().child(
                    text("No saved templates yet")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                ),
            );
        }
        for template in self.app.query_templates.iter().take(12) {
            let sql = template.sql.clone();
            let name = template.name.clone();
            menu = menu.child(
                row()
                    .key(format!("query-template-{name}"))
                    .h(p.px(26.))
                    .px(p.px(8.))
                    .items_center()
                    .gap(p.px(6.))
                    .radius(p.px(3.))
                    .hover_fill(p.menu_hover)
                    .child(icon(&STAR, p.px(11.)).color(p.fg_muted).a11y_hidden())
                    .child(
                        text(name)
                            .font(TextStyle::new(p.px(11.5), 500.))
                            .color(p.fg),
                    )
                    .child(el().grow(1.0))
                    .child(
                        text(first_line(&sql))
                            .font(TextStyle::new(p.px(10.), 400.).mono())
                            .color(p.fg_muted),
                    )
                    .on_press(move |app: &mut CellarApp| {
                        super::set_query_sql(app, id, sql.clone());
                        close_templates();
                    }),
            );
        }
        Some(menu)
    }
}

impl QueryView<'_> {
    pub(super) fn database_menu_body(&self, k: &Kit) -> Option<El> {
        let menu = self.app.modals.menus.query_database.as_ref()?;
        if menu.tab_id != self.tab_id {
            return None;
        }
        let p = self.p;
        let id = self.tab_id;
        let target = self.target()?;
        let databases = self.app.model.databases(&target.connection_id);
        let mut panel = rune::col()
            .key("query-database-menu")
            .w(p.px(240.))
            .py(p.px(4.))
            .px(p.px(3.))
            .gap(p.px(1.))
            .radius(k.radius.md)
            .border(1.0, p.border_strong)
            .fill(p.panel_raised)
            .shadow(6.0, 24.0, p.overlay);
        if databases.is_empty() {
            panel = panel.child(
                row().h(p.px(26.)).px(p.px(8.)).items_center().child(
                    text("No databases loaded")
                        .font(TextStyle::new(p.px(11.), 400.))
                        .color(p.fg_muted),
                ),
            );
        }
        for database in databases.iter().take(16) {
            let name = database.name.clone();
            let active = name == target.database;
            panel = panel.child(
                row()
                    .key(format!("query-database-{name}"))
                    .h(p.px(26.))
                    .px(p.px(8.))
                    .items_center()
                    .gap(p.px(6.))
                    .radius(p.px(3.))
                    .fill(if active {
                        p.accent_soft
                    } else {
                        p.panel_raised
                    })
                    .hover_fill(p.menu_hover)
                    .child(
                        text(if active { "✓" } else { " " })
                            .font(TextStyle::new(p.px(11.), 500.))
                            .color(p.accent),
                    )
                    .child(
                        text(name.clone())
                            .font(TextStyle::new(p.px(11.5), 400.).mono())
                            .color(if active { p.fg } else { p.fg_secondary }),
                    )
                    .child(el().grow(1.0))
                    .children(database.is_default.then(|| {
                        text("default")
                            .font(TextStyle::new(p.px(10.), 400.))
                            .color(p.fg_muted)
                    }))
                    .on_press(move |app: &mut CellarApp| {
                        app.model.set_query_database(id, name.clone());
                        app.modals.menus.query_database = None;
                        query_completion::close(app, id);
                    }),
            );
        }
        Some(panel)
    }
}

/// The Templates dropdown, placed under the toolbar's Templates button.
fn templates_menu(view: &QueryView<'_>, k: &Kit) -> Option<El> {
    view.template_menu(k).map(|menu| {
        rune::row()
            .key("query-templates-row")
            .w_full()
            .fill(view.p.panel)
            .px(view.p.px(190.))
            .child(menu)
    })
}

/// Engine for a query tab, readable from inside a handler.
pub(super) fn query_engine(app: &CellarApp, tab_id: u64) -> Engine {
    app.query_context(tab_id)
        .map_or(Engine::Postgres, |(_, _, engine, _)| engine)
}

/// The dropdown trigger showing the tab's database, engine dot, and dialect.
pub(super) fn database_chip(view: &QueryView<'_>) -> El {
    let p = view.p;
    let id = view.tab_id;
    let engine = view.engine();
    let database = view
        .target()
        .map(|target| target.database.clone())
        .unwrap_or_else(|| "no database".into());
    let open = view
        .app
        .modals
        .menus
        .query_database
        .as_ref()
        .is_some_and(|menu| menu.tab_id == id);
    row()
        .key("query-database")
        .h(p.px(22.))
        .px(p.px(6.))
        .center()
        .gap(p.px(5.))
        .radius(p.px(4.))
        .border(1.0, if open { p.accent } else { p.border })
        .fill(if open { p.accent_soft } else { p.panel_raised })
        .hover_fill(p.menu_hover)
        .on_press(move |app: &mut CellarApp| {
            let menus = &mut app.modals.menus;
            let already = menus
                .query_database
                .as_ref()
                .is_some_and(|menu| menu.tab_id == id);
            menus.query_database =
                (!already).then_some(crate::state::modals::QueryDatabaseMenuState {
                    tab_id: id,
                    x: 0.0,
                    y: 0.0,
                });
        })
        .child(icon(&DATABASE, p.px(11.)).color(p.fg_muted).a11y_hidden())
        .child(
            row()
                .size(p.px(6.), p.px(6.))
                .radius(p.px(3.))
                .fill(engine_color(engine).unwrap_or(p.accent)),
        )
        .child(
            text(database)
                .font(TextStyle::new(p.px(11.), 500.).mono())
                .color(p.fg),
        )
        .child(
            icon(&CHEVRON_DOWN, p.px(10.))
                .color(p.fg_muted)
                .a11y_hidden(),
        )
}
