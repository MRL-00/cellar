//! Command palette entries, built fresh from the current model on every open.

use cellar_app_core::domain::settings_search::SettingsCategory;
use cellar_app_core::model::TabKind;

use super::CellarApp;
use super::modals::{PaletteAction, PaletteEntry};
use super::workspace_ui::tab_key;

/// Everything the palette can offer right now.
pub fn palette_entries(app: &CellarApp) -> Vec<PaletteEntry> {
    let mut entries = vec![
        PaletteEntry::new(
            "Actions",
            "New connection",
            "Add a database",
            PaletteAction::NewConnection,
        )
        .with_kbd(&["⌘", "N"]),
        PaletteEntry::new(
            "Actions",
            "New query",
            "Open a SQL tab",
            PaletteAction::NewQuery,
        )
        .with_kbd(&["⌘", "T"]),
        PaletteEntry::new(
            "Actions",
            "Review changes",
            "Preview pending row edits",
            PaletteAction::ReviewPending,
        )
        .with_kbd(&["⌘", "S"]),
        PaletteEntry::new(
            "Actions",
            "Compare schemas",
            "Open the schema comparison dialog",
            PaletteAction::CompareSchemas,
        ),
        PaletteEntry::new(
            "Actions",
            "Export setup",
            "Write settings, connections, and layouts",
            PaletteAction::ExportSetup,
        ),
        PaletteEntry::new(
            "Actions",
            "Import setup",
            "Read a .cellar file",
            PaletteAction::ImportSetup,
        ),
    ];
    for category in [
        SettingsCategory::Appearance,
        SettingsCategory::Editor,
        SettingsCategory::Grid,
        SettingsCategory::Ai,
        SettingsCategory::Updates,
    ] {
        entries.push(PaletteEntry::new(
            "Settings",
            format!("Settings: {}", category.label()),
            category.label(),
            PaletteAction::Settings(category),
        ));
    }
    entries.push(PaletteEntry::new(
        "View",
        "Toggle sidebar",
        "Connections and schemas",
        PaletteAction::ToggleSidebar,
    ));
    entries.push(PaletteEntry::new(
        "View",
        "Toggle output panel",
        "Results, messages, plan, history",
        PaletteAction::ToggleBottom,
    ));
    entries.push(PaletteEntry::new(
        "View",
        "Toggle AI panel",
        "Ask the assistant",
        PaletteAction::ToggleAiPanel,
    ));

    for tab in app.model.tabs() {
        entries.push(PaletteEntry::new(
            "Tabs",
            tab.title.clone(),
            format!(
                "Switch to this {} tab",
                match &tab.kind {
                    TabKind::Table { .. } => "table",
                    TabKind::Query { .. } => "query",
                    TabKind::ErDiagram { .. } => "diagram",
                    TabKind::SchemaCompare { .. } => "compare",
                }
            ),
            PaletteAction::ActivateTab(tab.id),
        ));
    }
    for config in app.model.connections() {
        entries.push(PaletteEntry::new(
            "Connections",
            config.name.clone(),
            format!("{} · {}", config.engine.as_str(), config.database),
            PaletteAction::ToggleConnection(config.id.clone()),
        ));
        entries.push(PaletteEntry::new(
            "Connections",
            format!("Refresh {}", config.name),
            "Reload the schema tree",
            PaletteAction::RefreshConnection(config.id.clone()),
        ));
    }
    entries
}

/// The tab keys that still have retained widget state.
pub fn live_tab_keys(app: &CellarApp) -> Vec<String> {
    app.model.tabs().iter().map(|tab| tab_key(tab.id)).collect()
}
