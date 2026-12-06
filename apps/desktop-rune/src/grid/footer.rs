//! The table footer: exports, row mutation and pending-review controls on the
//! left, status and paging on the right — the GPUI 1.0.14 layout.

use cellar_app_core::domain::table_helpers::page_label;
use cellar_runtime::csv_import::{default_config, parse_csv};
use cellar_runtime::export::ExportFormat;
use rune::{Align as MenuAlign, El, FileDialogOptions, Side, TextStyle, Tx, el, icon, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, Menu, MenuItem,
};

use crate::assets::{
    CHEVRON_DOWN, CHEVRON_LEFT, CHEVRON_RIGHT, COMMIT, DOWNLOAD, NULL, PLUS, REFRESH, SPINNER,
    TRASH, TYPE_BOOL, UNDO, UPLOAD,
};
use crate::state::CellarApp;
use crate::state::modals::CsvImportState;
use crate::state::workspace_ui::tab_key;
use crate::theme::CellarPalette;

use super::extras;
use super::util::grid_by_key;

/// The footer button the export menu anchors to.
const EXPORT_TRIGGER: &str = "grid-export";

/// The whole footer for a table tab.
pub fn table_footer(
    app: &CellarApp,
    key: &str,
    tab_id: u64,
    p: &CellarPalette,
    layer: &mut Vec<El>,
) -> El {
    let k = &app.theme.kit;
    let Some(grid) = grid_by_key(app, key) else {
        return el();
    };
    let page = app.model.table_page(tab_id);
    let label = page.map_or_else(|| format!("{} rows", grid.rows.len()), page_label);
    let editable = grid
        .grid
        .as_ref()
        .is_some_and(|editable| editable.can_edit());
    let pending = grid
        .grid
        .as_ref()
        .map_or(0, |editable| editable.pending_count());
    let reloading = grid.loading;
    let has_previous = page.is_some_and(|page| page.has_previous());
    let has_next = page.is_some_and(|page| page.has_next());
    let status = extras::footer_message(key);
    let page_key = key.to_owned();
    let menu_key = key.to_owned();

    let mut bar = row()
        .key("table-footer")
        .w_full()
        .h(p.px(36.))
        .shrink()
        .items_center()
        .gap(p.px(2.))
        .px(p.px(12.))
        .fill(p.panel_raised)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.grid_line)
        .child(
            row()
                .key(EXPORT_TRIGGER)
                .h(p.px(20.))
                .shrink()
                .items_center()
                .gap(p.px(4.))
                .px(p.px(6.))
                .radius(p.px(4.))
                .cursor(rune::Cursor::Pointer)
                .hover_fill(p.menu_hover)
                .on_press(move |_app: &mut CellarApp| {
                    extras::with(&page_key, |extras| {
                        extras.export_menu_open = !extras.export_menu_open;
                    });
                })
                .child(icon(&DOWNLOAD, p.px(13.)).color(p.fg).a11y_hidden())
                .child(
                    text("Export")
                        .font(TextStyle::new(p.px(11.5), 400.))
                        .color(p.fg_secondary),
                )
                .child(
                    icon(&CHEVRON_DOWN, p.px(9.))
                        .color(p.fg_muted)
                        .a11y_hidden(),
                ),
        );
    if editable {
        bar = bar
            .child(
                IconButton::new(&UPLOAD)
                    .label("Import CSV")
                    .variant(IconButtonVariant::Ghost)
                    .control_size(ControlSize::Small)
                    .disabled(reloading)
                    .build(k)
                    .key("grid-import")
                    .on_press_tx(move |_app: &mut CellarApp, tx: &mut Tx| {
                        let options = FileDialogOptions::new().filter("CSV", &["csv"]);
                        tx.open_file(options, move |app: &mut CellarApp, result, _tx| {
                            if let Ok(Some(path)) = result {
                                import_csv(app, tab_id, path);
                            }
                        });
                    }),
            )
            .child(divider(p))
            .child(
                row()
                    .h(p.px(18.))
                    .shrink()
                    .items_center()
                    .px(p.px(6.))
                    .radius(p.px(4.))
                    .fill(if pending > 0 { p.warn_soft } else { p.panel })
                    .child(
                        text(format!("{pending} pending"))
                            .font(TextStyle::new(p.px(11.), 500.))
                            .color(if pending > 0 { p.warn } else { p.fg_muted }),
                    ),
            )
            .child(footer_action(
                &PLUS,
                "grid-add",
                "Add row",
                p.fg,
                reloading,
                k,
                p,
                move |app: &mut CellarApp, tx: &mut Tx| {
                    super::editing::add_row(app, &tab_key(tab_id), tx);
                },
            ))
            .child(footer_action(
                &NULL,
                "grid-null",
                "Set NULL",
                p.fg,
                reloading,
                k,
                p,
                move |app: &mut CellarApp, _tx: &mut Tx| {
                    super::editing::set_selected_null(app, &tab_key(tab_id));
                },
            ))
            .child(footer_action(
                &TYPE_BOOL,
                "grid-bool",
                "Toggle boolean",
                p.fg,
                reloading,
                k,
                p,
                move |app: &mut CellarApp, _tx: &mut Tx| {
                    super::editing::toggle_selected_bool(app, &tab_key(tab_id));
                },
            ))
            .child(footer_action(
                &TRASH,
                "grid-delete",
                "Delete row",
                p.warn,
                reloading,
                k,
                p,
                move |app: &mut CellarApp, _tx: &mut Tx| {
                    super::editing::delete_selected_rows(app, &tab_key(tab_id));
                },
            ))
            .child(footer_action(
                &UNDO,
                "grid-revert",
                "Revert pending edits",
                p.fg,
                reloading,
                k,
                p,
                move |app: &mut CellarApp, _tx: &mut Tx| {
                    super::editing::revert_all(app, &tab_key(tab_id));
                },
            ))
            .child(
                Button::new("Review & Commit")
                    .variant(if pending > 0 {
                        ButtonVariant::Submit
                    } else {
                        ButtonVariant::Ghost
                    })
                    .control_size(ControlSize::Small)
                    .icon(&COMMIT)
                    .disabled(reloading || pending == 0)
                    .build(k)
                    .key("grid-review")
                    .on_press(move |app: &mut CellarApp| app.build_commit_preview(tab_id)),
            );
    }
    bar = bar
        .child(el().grow(1.0))
        .children(status.map(|(message, error)| {
            text(message)
                .font(TextStyle::new(p.px(11.), 400.))
                .color(if error { p.prod } else { p.accent })
                .truncate()
        }))
        .children(reloading.then(|| icon(&SPINNER, p.px(12.)).color(p.accent).a11y_hidden()))
        .child(
            text(label)
                .font(TextStyle::new(p.px(11.5), 400.).mono())
                .color(p.fg_secondary),
        )
        .child(footer_icon_button(
            "grid-prev",
            &CHEVRON_LEFT,
            "Previous page",
            !has_previous || reloading,
            k,
            move |app: &mut CellarApp| app.spawn_change_table_page(tab_id, false),
        ))
        .child(footer_icon_button(
            "grid-next",
            &CHEVRON_RIGHT,
            "Next page",
            !has_next || reloading,
            k,
            move |app: &mut CellarApp| app.spawn_change_table_page(tab_id, true),
        ))
        .child(divider(p))
        .child(footer_icon_button(
            "grid-reload",
            &REFRESH,
            "Reload page",
            reloading,
            k,
            move |app: &mut CellarApp| app.spawn_reload_table(tab_id),
        ));

    if extras::get(key, |extras| extras.export_menu_open, false) {
        export_menu(&menu_key, p, k, layer);
    }
    bar
}

/// The `Export ▾` dropdown: CSV, TSV, JSON, SQL, anchored under the button.
fn export_menu(key: &str, p: &CellarPalette, k: &Kit, layer: &mut Vec<El>) {
    let anchor = el()
        .key(format!("{key}-export-anchor"))
        .size(0.0, 0.0)
        .anchored(EXPORT_TRIGGER, Side::Bottom, MenuAlign::Start, 3.0);
    let mut menu = Menu::new(format!("{key}-export-menu"))
        .open(true)
        .trigger(anchor)
        .min_width(p.px(180.));
    for (label, format) in [
        ("CSV", ExportFormat::Csv),
        ("TSV", ExportFormat::Tsv),
        ("JSON", ExportFormat::Json),
        ("SQL", ExportFormat::Sql),
    ] {
        let target = key.to_owned();
        menu = menu.item(MenuItem::new(label).on_select_tx(
            move |app: &mut CellarApp, tx: &mut Tx| {
                extras::with(&target, |extras| extras.export_menu_open = false);
                super::export::begin_export(app, &target, format, tx);
            },
        ));
    }
    let closing = key.to_owned();
    menu = menu.on_close(move |app: &mut CellarApp| {
        let _ = app;
        extras::with(&closing, |extras| extras.export_menu_open = false);
    });
    menu.build(k, layer);
}

#[allow(clippy::too_many_arguments)]
fn footer_action(
    glyph: &'static rune::Icon,
    key: &'static str,
    label: &'static str,
    color: rune::Color,
    disabled: bool,
    k: &Kit,
    _p: &CellarPalette,
    action: impl Fn(&mut CellarApp, &mut Tx) + 'static,
) -> El {
    IconButton::new(glyph)
        .label(label)
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .disabled(disabled)
        .build(k)
        .key(key.to_owned())
        .color(color)
        .on_press_tx(move |app: &mut CellarApp, tx: &mut Tx| action(app, tx))
}

fn footer_icon_button(
    key: &'static str,
    glyph: &'static rune::Icon,
    label: &'static str,
    disabled: bool,
    k: &Kit,
    action: impl Fn(&mut CellarApp) + 'static,
) -> El {
    IconButton::new(glyph)
        .label(label)
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .disabled(disabled)
        .build(k)
        .key(key.to_owned())
        .on_press(action)
}

fn import_csv(app: &mut CellarApp, tab_id: u64, path: std::path::PathBuf) {
    let Some(target) = app.table_target(tab_id) else {
        return;
    };
    let Some(table) = app.model.table(&target).cloned() else {
        return;
    };
    let fail = |app: &mut CellarApp, error: String| {
        app.modals.csv_import = Some(CsvImportState {
            tab_id,
            target: target.clone(),
            path: Some(path.clone()),
            csv: None,
            config: None,
            loading: false,
            error: Some(error),
        });
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            fail(app, error.to_string());
            return;
        }
    };
    match parse_csv(&text) {
        Ok(csv) => {
            let config = default_config(&csv, &table);
            app.modals.csv_import = Some(CsvImportState {
                tab_id,
                target,
                path: Some(path),
                csv: Some(csv),
                config: Some(config),
                loading: false,
                error: None,
            });
        }
        Err(error) => fail(app, error),
    }
}

fn divider(p: &CellarPalette) -> El {
    el().w(1.0)
        .h(p.px(14.))
        .mx(p.px(4.))
        .fill(p.border_divider)
        .a11y_hidden()
}
