//! The SQL autocomplete popover.
//!
//! Candidates come from [`cellar_app_core::domain::sql_completion`], which knows
//! relations, aliases, columns, schemas, keywords, and snippets for the tab's
//! loaded database. This module owns only the UI: when to open, where the caret
//! is, how Up/Down/Tab/Enter/Escape behave, and how an item renders.

#[cfg(test)]
use cellar_app_core::domain::sql_completion::replacement_start;
use cellar_app_core::domain::sql_completion::{
    CompletionItem, CompletionKind, SqlCompletionProvider,
};
use rune::{Align, Cx, El, Key, KeyEvent, Side, TextStyle, anchor_rect, col, row, text};
use rune_kit::Kit;

use crate::state::CellarApp;
use crate::state::workspace_ui::tab_key;
use crate::theme::CellarPalette;
use cellar_app_core::model::TabKind;

/// Rows the menu renders before it becomes a scroll-free jump list.
const MAX_ITEMS: usize = 12;
/// Menu width, in points before UI scaling.
const MENU_WIDTH: f32 = 300.0;
const ROW_HEIGHT: f32 = 22.0;

/// The editor's Rune key, used for `Cx::caret` and focus requests.
pub fn editor_key(tab_id: &str) -> String {
    format!("sql-editor-{tab_id}")
}

/// `(connection id, database)` for a query tab.
fn target_of(app: &CellarApp, tab_id: u64) -> Option<(String, String)> {
    app.model
        .tabs()
        .iter()
        .find(|tab| tab.id == tab_id)
        .and_then(|tab| match &tab.kind {
            TabKind::Query { target, .. } => {
                Some((target.connection_id.clone(), target.database.clone()))
            }
            _ => None,
        })
}

/// Recompute the candidate list for a caret move or an edit.
pub fn refresh(app: &mut CellarApp, tab_id: u64) {
    let key = tab_key(tab_id);
    let Some(editor) = app.query_editors.get(&key) else {
        return;
    };
    let sql = editor.sql.text.clone();
    let offset = editor.sql.focus.min(sql.len());
    let was_open = editor.completion_open;
    let last = sql[..offset].chars().next_back();
    let (start, items) = match target_of(app, tab_id) {
        Some((connection_id, database)) => {
            let provider =
                SqlCompletionProvider::new(app.model.databases(&connection_id), &database);
            let (start, mut items) = provider.completions(&sql, offset);
            items.truncate(MAX_ITEMS);
            (start, items)
        }
        None => (offset, Vec::new()),
    };
    let triggered =
        last.is_some_and(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$' | '.'));
    let open = !items.is_empty() && (triggered || (was_open && offset > start));
    if let Some(editor) = app.query_editors.get_mut(&key) {
        if open {
            let index = editor.completion_index.min(items.len().saturating_sub(1));
            editor.completions = items;
            editor.completion_index = index;
            editor.completion_start = start;
            editor.completion_open = true;
        } else {
            editor.completions.clear();
            editor.completion_index = 0;
            editor.completion_open = false;
        }
    }
}

/// Drop the menu without touching the text.
pub fn close(app: &mut CellarApp, tab_id: u64) {
    if let Some(editor) = app.query_editors.get_mut(&tab_key(tab_id)) {
        editor.completions.clear();
        editor.completion_index = 0;
        editor.completion_open = false;
    }
}

/// Move the highlight by `delta`, wrapping at both ends.
pub fn move_selection(app: &mut CellarApp, tab_id: u64, delta: isize) -> bool {
    let key = tab_key(tab_id);
    let Some(editor) = app.query_editors.get_mut(&key) else {
        return false;
    };
    if !editor.completion_open || editor.completions.is_empty() {
        return false;
    }
    let len = editor.completions.len() as isize;
    let index = (editor.completion_index as isize + delta).rem_euclid(len);
    editor.completion_index = index as usize;
    true
}

/// Accept the highlighted candidate, replacing the typed prefix.
pub fn accept(app: &mut CellarApp, tab_id: u64) -> bool {
    let key = tab_key(tab_id);
    let Some(editor) = app.query_editors.get_mut(&key) else {
        return false;
    };
    if !editor.completion_open {
        return false;
    }
    let Some(item) = editor.completions.get(editor.completion_index) else {
        return false;
    };
    let insert = item
        .insert_text
        .clone()
        .unwrap_or_else(|| item.label.clone());
    let start = editor.completion_start.min(editor.sql.text.len());
    let caret = editor.sql.focus.min(editor.sql.text.len());
    editor.sql.set_selection(start, caret.max(start));
    editor.sql.insert(&insert);
    editor.completions.clear();
    editor.completion_index = 0;
    editor.completion_open = false;
    true
}

/// Handle one key while the menu is open. Returns whether it was consumed.
pub fn handle_key(app: &mut CellarApp, tab_id: u64, event: &KeyEvent) -> bool {
    let open = app
        .query_editors
        .get(&tab_key(tab_id))
        .is_some_and(|editor| editor.completion_open);
    if !open {
        return false;
    }
    match event.key {
        Key::Up => move_selection(app, tab_id, -1),
        Key::Down => move_selection(app, tab_id, 1),
        Key::Enter | Key::Tab => accept(app, tab_id),
        Key::Escape => {
            close(app, tab_id);
            true
        }
        _ => false,
    }
}

/// The kind badge: three letters and the tint the menu uses.
fn kind_badge(kind: Option<CompletionKind>) -> (&'static str, fn(&CellarPalette) -> rune::Color) {
    match kind {
        Some(CompletionKind::Table) => ("TBL", |p| p.accent),
        Some(CompletionKind::View) => ("VEW", |p| p.insert),
        Some(CompletionKind::Column) => ("COL", |p| p.fg_secondary),
        Some(CompletionKind::Schema) => ("SCH", |p| p.fg_tertiary),
        Some(CompletionKind::Keyword) => ("KEY", |p| p.syntax_keyword),
        Some(CompletionKind::Snippet) => ("SNP", |p| p.warn),
        None => ("···", |p| p.fg_muted),
    }
}

/// One menu row: badge, label prefix highlight, and the detail text.
fn item_row(index: usize, item: &CompletionItem, selected: bool, p: &CellarPalette, k: &Kit) -> El {
    let (badge, tint) = kind_badge(item.kind);
    let mut row = row()
        .key(format!("completion-{index}"))
        .w_full()
        .h(p.px(ROW_HEIGHT))
        .items_center()
        .gap(p.px(6.))
        .px(p.px(6.))
        .radius(p.px(3.))
        .fill(if selected {
            p.accent_soft
        } else {
            p.panel_raised
        })
        .hover_fill(p.menu_hover)
        .child(
            row()
                .w(p.px(26.))
                .h(p.px(14.))
                .center()
                .radius(p.px(2.))
                .fill(p.panel_muted)
                .child(
                    text(badge)
                        .font(TextStyle::new(p.px(9.), 600.).mono())
                        .color(tint(p)),
                ),
        );
    let prefix = item.filter_text.as_deref().unwrap_or_default();
    if prefix.is_empty() {
        row = row.child(text(item.label.clone()).font(k.ty.mono).color(if selected {
            p.fg
        } else {
            p.fg_secondary
        }));
    } else {
        let rest = item
            .label
            .get(prefix.len()..)
            .unwrap_or_default()
            .to_owned();
        row = row
            .child(
                text(prefix.to_owned())
                    .font(TextStyle::new(p.px(12.), 600.).mono())
                    .color(p.fg),
            )
            .child(text(rest).font(k.ty.mono).color(if selected {
                p.fg_secondary
            } else {
                p.fg_muted
            }));
    }
    row.child(rune::el().grow(1.0))
        .children(item.detail.as_ref().map(|detail| {
            text(detail.clone())
                .font(TextStyle::new(p.px(10.5), 400.))
                .color(p.fg_muted)
        }))
}

/// Build the popover into `layer`, anchored under the editor's caret.
pub fn popover(
    app: &CellarApp,
    tab_id: u64,
    cx: &Cx<CellarApp>,
    p: &CellarPalette,
    k: &Kit,
    layer: &mut Vec<El>,
) {
    let Some(editor) = app.query_editors.get(&tab_key(tab_id)) else {
        return;
    };
    if !editor.completion_open || editor.completions.is_empty() {
        return;
    }
    let rows = editor.completions.len();
    let width = p.px(MENU_WIDTH);
    let height = p.px(ROW_HEIGHT) * rows as f32 + p.px(8.);
    let caret =
        cx.caret(&editor_key(&tab_key(tab_id)))
            .unwrap_or([p.px(28.), p.px(150.), 2.0, p.px(16.)]);
    let [left, top, _, _] = anchor_rect(
        [caret[0], caret[1], caret[0] + caret[2], caret[1] + caret[3]],
        (width, height),
        Side::Bottom,
        Align::Start,
        3.0,
        cx.window_size(),
    );
    let mut menu = col()
        .key("completion-menu")
        .w(width)
        .py(p.px(4.))
        .px(p.px(3.))
        .gap(p.px(1.))
        .radius(p.px(6.))
        .border(1.0, p.border_strong)
        .fill(p.panel_raised)
        .shadow(6.0, 24.0, p.overlay);
    for (index, item) in editor.completions.iter().enumerate() {
        let selected = index == editor.completion_index;
        let mut element = item_row(index, item, selected, p, k);
        element = element.on_press(move |app: &mut CellarApp| {
            if let Some(editor) = app.query_editors.get_mut(&tab_key(tab_id)) {
                editor.completion_index = index;
            }
            accept(app, tab_id);
        });
        menu = menu.child(element);
    }
    menu = menu.child(
        row()
            .w_full()
            .h(p.px(16.))
            .items_center()
            .gap(p.px(4.))
            .px(p.px(4.))
            .child(
                text("↑↓ move · ⏎/⇥ accept · esc close")
                    .font(TextStyle::new(p.px(9.5), 400.))
                    .color(p.fg_muted),
            ),
    );
    layer.push(menu.absolute(left, top));
}

/// The typed word a completion would replace.
#[cfg(test)]
fn typed_prefix(sql: &str, offset: usize) -> &str {
    let start = replacement_start(sql, offset);
    &sql[start.min(sql.len())..offset.min(sql.len())]
}

#[cfg(test)]
mod tests {
    use super::{editor_key, kind_badge, typed_prefix};
    use cellar_app_core::domain::sql_completion::CompletionKind;

    #[test]
    fn editor_keys_are_per_tab() {
        assert_eq!(editor_key("7"), "sql-editor-7");
        assert_ne!(editor_key("7"), editor_key("8"));
    }

    #[test]
    fn kind_badges_name_every_completion_kind() {
        assert_eq!(kind_badge(Some(CompletionKind::Table)).0, "TBL");
        assert_eq!(kind_badge(Some(CompletionKind::Column)).0, "COL");
        assert_eq!(kind_badge(Some(CompletionKind::Snippet)).0, "SNP");
        assert_eq!(kind_badge(None).0, "···");
    }

    #[test]
    fn typed_prefix_is_only_the_partial_token() {
        assert_eq!(typed_prefix("select public.cust", 18), "cust");
        assert_eq!(typed_prefix("select ", 7), "");
    }
}
