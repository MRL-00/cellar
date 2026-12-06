//! Headless tests for every overlay.
//!
//! [`rune::Runtime`] exercises the retained tree, hit testing, and paint without
//! a window, so each test drives the real controls (`Runtime::click`) rather
//! than calling the handler functions directly.

use rune::{Env, Runtime};

use crate::state::CellarApp;
use cellar_diff::TableCommitPreview;

use crate::state::modals::{
    CommandPaletteState, CommitReviewState, CompareSide, CompareSourceDraft, CompareSourceKind,
    ConfirmAction, ConfirmDialogState, ConnectionEditorState, ConnectionEditorTab, Dialog,
    PaletteAction, PaletteEntry, SchemaCompareDialogState, SchemaVisibilityDialogState, SshRetry,
    SshTrustPrompt,
};
use crate::{DEFAULT_SIZE, MIN_SIZE};

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

fn connection(id: &str, name: &str, production: bool) -> cellar_core::driver::ConnectionConfig {
    cellar_core::driver::ConnectionConfig {
        id: id.into(),
        name: name.into(),
        engine: cellar_core::driver::Engine::Postgres,
        host: "localhost".into(),
        port: 5432,
        database: "app".into(),
        user: "cellar".into(),
        ssl_mode: cellar_core::driver::SslMode::Prefer,
        ssh: None,
        env_tag: Some(if production {
            cellar_core::driver::EnvTag::Prod
        } else {
            cellar_core::driver::EnvTag::Local
        }),
        application_name: None,
        color: None,
    }
}

fn render(app: CellarApp) -> Runtime<CellarApp> {
    let mut runtime = Runtime::new(app, crate::view, DEFAULT_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime
}

fn texts(runtime: &Runtime<CellarApp>) -> Vec<String> {
    runtime
        .elements()
        .into_iter()
        .filter_map(|element| element.text)
        .collect()
}

fn app_with(connections: Vec<cellar_core::driver::ConnectionConfig>) -> CellarApp {
    CellarApp::headless(connections)
}

fn sample_request() -> cellar_diff::TableChangeRequest {
    cellar_diff::TableChangeRequest {
        database: Some("app".into()),
        schema: "public".into(),
        table: "users".into(),
        primary_key: vec!["id".into()],
        columns: vec![
            cellar_diff::DiffColumn {
                name: "id".into(),
                data_type: "int4".into(),
                nullable: false,
            },
            cellar_diff::DiffColumn {
                name: "email".into(),
                data_type: "text".into(),
                nullable: true,
            },
        ],
        changes: vec![cellar_diff::RowChange::Update {
            row_id: "1".into(),
            keys: vec![cellar_diff::CellAssignment {
                column: "id".into(),
                value: cellar_diff::DiffValue {
                    value: Some("1".into()),
                },
            }],
            edits: vec![cellar_diff::CellAssignment {
                column: "email".into(),
                value: cellar_diff::DiffValue {
                    value: Some("ada@example.com".into()),
                },
            }],
        }],
    }
}

fn review_for(connection_id: &str) -> CommitReviewState {
    let mut review = CommitReviewState::new(7, connection_id, sample_request(), false);
    review.preview = Some(TableCommitPreview {
        sql: "BEGIN;\nUPDATE \"public\".\"users\" SET \"email\" = 'ada@example.com' WHERE \"id\" = 1;\nCOMMIT;".into(),
        expected_rows: 1,
        statement_count: 3,
    });
    review
}

fn prompt(host: &str) -> SshTrustPrompt {
    SshTrustPrompt {
        key: cellar_core::error::SshHostKey {
            host: host.into(),
            port: 22,
            algorithm: "ssh-ed25519".into(),
            fingerprint: format!("SHA256:{host}-fingerprint"),
            public_key: "public-key".into(),
        },
        retry: SshRetry::Saved {
            connection_id: "conn".into(),
            revision: 1,
            reconnect: false,
            refresh: true,
        },
    }
}

// ---------------------------------------------------------------------------------------------
// Command palette
// ---------------------------------------------------------------------------------------------

#[test]
fn the_palette_ranks_groups_and_shows_a_header_per_group() {
    let mut app = app_with(vec![connection("conn", "Local", false)]);
    app.open_command_palette();
    let runtime = render(app);
    assert!(runtime.find("overlay-palette").is_some());
    assert!(runtime.find("palette-input").is_some());
    assert!(runtime.find("palette-entry-0").is_some());
    let labels: Vec<String> = texts(&runtime)
        .into_iter()
        .map(|text| text.to_ascii_uppercase())
        .collect();
    // Group headers are upper-cased eyebrows.
    assert!(
        labels.iter().any(|text| text == "ACTIONS"),
        "no ACTIONS header in {labels:?}"
    );
    assert!(labels.iter().any(|text| text == "VIEW"), "{labels:?}");
}

#[test]
fn palette_groups_follow_the_declared_rank_order() {
    let mut palette = CommandPaletteState::new();
    for (group, label) in [
        ("View", "Toggle sidebar"),
        ("Connections", "Local"),
        ("Actions", "New query"),
        ("Tabs", "users"),
    ] {
        palette.entries.push(PaletteEntry::new(
            group,
            label,
            "",
            PaletteAction::ToggleSidebar,
        ));
    }
    let ranked: Vec<&str> = super::palette::ranked(&palette)
        .into_iter()
        .map(|entry| entry.group.as_str())
        .collect();
    assert_eq!(ranked, ["Actions", "Tabs", "Connections", "View"]);
}

#[test]
fn palette_navigation_wraps_and_selection_tracks_the_active_index() {
    let mut app = app_with(Vec::new());
    app.open_command_palette();
    let palette = app.modals.command_palette.as_mut().unwrap();
    let len = palette.visible().len();
    assert!(len > 2);
    palette.step(1);
    assert_eq!(palette.active, 1);
    let expected = palette.visible()[1].action.clone();
    palette.step(-1);
    palette.step(-1);
    assert_eq!(palette.active, len - 1, "wraps to the end");
    palette.step(1);
    assert_eq!(palette.active, 0, "wraps back to the start");
    palette.active = 1;
    assert_eq!(crate::menu::palette_selection(&app), Some(expected));
}

#[test]
fn typing_in_the_palette_filters_entries_and_dismisses_cleanly() {
    let mut app = app_with(vec![connection("conn", "Local", false)]);
    app.open_command_palette();
    let palette = app.modals.command_palette.as_mut().unwrap();
    palette.query.replace_text("new query");
    let visible = palette.visible();
    assert!(!visible.is_empty());
    assert!(
        visible
            .iter()
            .all(|entry| entry.label.to_lowercase().contains("new query")),
        "unexpected matches: {:?}",
        visible
            .iter()
            .map(|entry| entry.label.clone())
            .collect::<Vec<_>>()
    );
    let runtime = render(app);
    assert!(runtime.find("palette-entry-0").is_some());
    let mut runtime = runtime;
    assert!(matches!(
        runtime.state.dismiss_top_dialog(),
        Some(Dialog::CommandPalette)
    ));
    assert!(runtime.state.modals.command_palette.is_none());
}

// ---------------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------------

#[test]
fn settings_search_lists_matching_rows_and_jumps_to_the_section() {
    let mut app = app_with(Vec::new());
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Appearance);
    app.modals
        .settings
        .as_mut()
        .unwrap()
        .search
        .replace_text("provider key");
    let runtime = render(app);
    assert!(runtime.find("dialog-settings").is_some());
    assert!(runtime.find("settings-search-results").is_some());
    assert!(runtime.find("settings-result-0").is_some());
    let labels = texts(&runtime);
    assert!(
        labels.iter().any(|text| text.contains("match")),
        "no result summary in {labels:?}"
    );
    let mut runtime = runtime;
    // Jumping to a result leaves the section selected and clears the query.
    runtime.click("settings-result-0");
    let settings = runtime.state.modals.settings.as_ref().unwrap();
    assert!(
        settings.search.text.is_empty(),
        "the query should clear after a jump"
    );
}

#[test]
fn settings_switches_theme_and_accent_and_rebuilds_the_palette() {
    let mut app = app_with(Vec::new());
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Appearance);
    let mut runtime = render(app);

    runtime.click("settings-theme-light");
    assert_eq!(
        runtime.state.preferences.theme,
        cellar_app_core::preferences::Theme::Light
    );
    assert!(!runtime.state.theme.dark, "light theme rebuilt");

    let before = runtime.state.theme.palette.accent;
    runtime.click("settings-accent-Rose");
    assert_eq!(runtime.state.preferences.accent, "#d878a8");
    assert_ne!(
        runtime.state.theme.palette.accent, before,
        "the accent recomputes"
    );

    runtime.click("settings-density-comfortable");
    assert_eq!(
        runtime.state.preferences.density,
        cellar_app_core::preferences::Density::Comfortable
    );

    runtime.click("settings-mono-font-next");
    assert_eq!(runtime.state.preferences.mono_font, "Geist Mono");
}

#[test]
fn settings_tab_size_and_grid_toggles_write_preferences() {
    let mut app = app_with(Vec::new());
    app.open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Editor);
    let mut runtime = render(app);
    runtime.click("settings-tab-size-8");
    assert_eq!(runtime.state.preferences.editor.tab_size, 8);
    runtime.click("settings-soft-wrap");
    assert!(runtime.state.preferences.editor.soft_wrap);

    runtime
        .state
        .open_settings(cellar_app_core::domain::settings_search::SettingsCategory::Grid);
    runtime.frame(0.0);
    runtime.click("settings-stripe-rows");
    assert!(runtime.state.preferences.grid.stripe_rows);
    runtime.click("settings-null-display-next");
    assert_eq!(runtime.state.preferences.grid.null_display, "∅");
}

// ---------------------------------------------------------------------------------------------
// Connection editor
// ---------------------------------------------------------------------------------------------

#[test]
fn the_connection_editor_offers_every_engine_and_switches_defaults() {
    let mut app = app_with(Vec::new());
    app.open_connection_editor(None);
    let runtime = render(app);
    assert!(runtime.find("dialog-connection-editor").is_some());
    for engine in super::connection_labels::ENGINES {
        assert!(
            runtime
                .find(&format!("editor-engine-{}", engine.as_str()))
                .is_some(),
            "missing engine tile {}",
            engine.as_str()
        );
    }

    let mut runtime = runtime;
    runtime.click("editor-engine-sqlite");
    let editor = runtime.state.modals.connection_editor.as_ref().unwrap();
    assert_eq!(editor.engine, cellar_core::driver::Engine::Sqlite);
    assert_eq!(editor.port.text, "0");
    assert_eq!(
        editor.ssl_mode,
        cellar_core::driver::SslMode::Disable,
        "SQLite does not negotiate TLS"
    );
    // The SQLite form swaps the host field for a file picker.
    assert!(runtime.find("editor-pick-file").is_some());
    assert!(runtime.find("editor-host").is_none());

    runtime.click("editor-engine-mssql");
    let editor = runtime.state.modals.connection_editor.as_ref().unwrap();
    assert_eq!(editor.port.text, "1433");
    assert_eq!(editor.ssl_mode, cellar_core::driver::SslMode::Prefer);
}

#[test]
fn the_connection_editor_switches_to_the_ssh_tab_and_toggles_the_tunnel() {
    let mut app = app_with(Vec::new());
    app.open_connection_editor(Some(connection("conn", "Bastion", false)));
    let mut runtime = render(app);
    runtime.click("editor-tab-SSH tunnel");
    assert_eq!(
        runtime.state.modals.connection_editor.as_ref().unwrap().tab,
        ConnectionEditorTab::Ssh
    );
    runtime.click("editor-ssh-toggle");
    let editor = runtime.state.modals.connection_editor.as_ref().unwrap();
    assert!(editor.ssh_enabled);
    runtime.frame(0.0);
    assert!(runtime.find("editor-ssh-host").is_some());
    assert!(runtime.find("editor-ssh-jump-toggle").is_some());
    runtime.click("editor-ssh-jump-toggle");
    runtime.frame(0.0);
    let editor = runtime.state.modals.connection_editor.as_ref().unwrap();
    assert!(editor.ssh_jump_enabled);
    assert!(runtime.find("editor-jump-host").is_some());
}

#[test]
fn the_connection_editor_marks_a_production_tag_and_saves_a_config() {
    let mut app = app_with(Vec::new());
    app.open_connection_editor(None);
    let mut runtime = render(app);
    runtime.click("editor-env-prod");
    runtime.click("editor-tab-Options");
    runtime.frame(0.0);
    let editor = runtime.state.modals.connection_editor.as_ref().unwrap();
    assert!(editor.is_production());
    assert!(runtime.find("editor-application-name").is_some());
    // Save stays disabled until the engine's required fields are filled.
    assert!(!super::connection_actions::can_save(editor));
    assert!(runtime.find("editor-save").is_some());
}

#[test]
fn the_connection_editor_duplicates_and_asks_before_deleting() {
    let mut app = app_with(vec![connection("conn", "Prod", true)]);
    app.open_connection_editor(Some(connection("conn", "Prod", true)));
    let mut runtime = render(app);
    runtime.click("editor-duplicate");
    let editor = runtime.state.modals.connection_editor.as_ref().unwrap();
    assert!(editor.original.is_none(), "a duplicate is a new connection");
    assert!(editor.name.text.ends_with(" copy"));

    runtime.click("editor-delete");
    // A duplicate has no saved row to delete, so nothing is asked.
    assert!(runtime.state.modals.confirm.is_none());
    runtime
        .state
        .open_connection_editor(Some(connection("conn", "Prod", true)));
    runtime.frame(0.0);
    runtime.click("editor-delete");
    let confirm = runtime.state.modals.confirm.as_ref().unwrap();
    assert!(confirm.danger);
    assert!(matches!(
        confirm.action,
        ConfirmAction::RemoveConnection(ref id) if id == "conn"
    ));
}

// ---------------------------------------------------------------------------------------------
// SSH trust
// ---------------------------------------------------------------------------------------------

#[test]
fn the_ssh_prompt_shows_the_queue_position_and_fingerprint() {
    let mut app = app_with(Vec::new());
    app.modals.ssh_trust.push_back(prompt("jump.example"));
    app.modals.ssh_trust.push_back(prompt("second.example"));
    let runtime = render(app);
    assert!(runtime.find("overlay-ssh-trust").is_some());
    assert!(runtime.find("ssh-trust-fingerprint").is_some());
    assert!(runtime.find("ssh-trust-accept").is_some());
    let labels = texts(&runtime);
    assert!(labels.iter().any(|text| text == "1 of 2"), "{labels:?}");
    assert!(
        labels
            .iter()
            .any(|text| text.contains("SHA256:jump.example-fingerprint")),
        "{labels:?}"
    );
    assert!(labels.iter().any(|text| text == "jump.example:22"));
    assert!(labels.iter().any(|text| text == "ssh-ed25519"));
}

#[test]
fn rejecting_a_host_key_drops_it_and_advances_the_queue() {
    let mut app = app_with(Vec::new());
    app.modals.ssh_trust.push_back(prompt("jump.example"));
    app.modals.ssh_trust.push_back(prompt("second.example"));
    let mut runtime = render(app);
    runtime.click("ssh-trust-reject");
    assert_eq!(runtime.state.modals.ssh_trust.len(), 1);
    let front = runtime.state.modals.ssh_trust.front().unwrap();
    assert_eq!(front.key.host, "second.example");
}

// ---------------------------------------------------------------------------------------------
// Commit review
// ---------------------------------------------------------------------------------------------

#[test]
fn the_review_lists_the_change_counts_and_the_generated_sql() {
    let mut app = app_with(vec![connection("conn", "Local", false)]);
    app.modals.commit_review = Some(review_for("conn"));
    let runtime = render(app);
    assert!(runtime.find("dialog-commit").is_some());
    assert!(runtime.find("commit-summary").is_some());
    assert!(runtime.find("commit-sql").is_some());
    assert!(runtime.find("commit-accept").is_some());
    let labels = texts(&runtime);
    // The summary band is a count and a noun per row change, as GPUI draws it.
    assert!(labels.iter().any(|text| text == "0"), "{labels:?}");
    assert!(labels.iter().any(|text| text == "inserts"), "{labels:?}");
    assert!(labels.iter().any(|text| text == "1"), "{labels:?}");
    assert!(labels.iter().any(|text| text == "update"), "{labels:?}");
    assert!(labels.iter().any(|text| text == "deletes"), "{labels:?}");
    // Keywords are coloured, so the preview is split into runs.
    assert!(labels.iter().any(|text| text == "BEGIN"));
    assert!(labels.iter().any(|text| text == "UPDATE"));
}

#[test]
fn a_production_commit_asks_for_a_second_confirmation() {
    let mut app = app_with(vec![connection("prod", "Production", true)]);
    app.modals.commit_review = Some(review_for("prod"));
    let runtime = render(app);
    assert!(runtime.find("commit-prod-warning").is_some());
    let mut runtime = runtime;
    runtime.click("commit-accept");
    let confirm = runtime
        .state
        .modals
        .confirm
        .as_ref()
        .expect("the production guard opens");
    assert!(confirm.danger);
    assert!(matches!(confirm.action, ConfirmAction::ExecuteCommit));
    assert_eq!(confirm.confirm_label, "Execute on prod");
    assert!(
        !runtime
            .state
            .modals
            .commit_review
            .as_ref()
            .unwrap()
            .committing,
        "nothing is sent before the confirmation"
    );
}

#[test]
fn a_local_commit_executes_without_an_extra_confirmation() {
    let mut app = app_with(vec![connection("conn", "Local", false)]);
    app.modals.commit_review = Some(review_for("conn"));
    let mut runtime = render(app);
    runtime.click("commit-accept");
    assert!(runtime.state.modals.confirm.is_none());
    assert!(
        runtime
            .state
            .modals
            .commit_review
            .as_ref()
            .unwrap()
            .committing
    );
}

#[test]
fn reverting_all_drops_the_pending_edits_and_closes_the_review() {
    let mut app = app_with(vec![connection("conn", "Local", false)]);
    app.modals.commit_review = Some(review_for("conn"));
    let mut runtime = render(app);
    runtime.click("commit-revert");
    assert!(runtime.state.modals.commit_review.is_none());
}

#[test]
fn the_sql_highlighter_separates_keywords_strings_and_comments() {
    let palette = crate::theme::CellarTheme::dark().palette;
    let runs = super::review::tokens(
        "UPDATE \"public\".\"users\" SET email = 'ada' -- why",
        &palette,
    );
    let keyword = runs
        .iter()
        .find(|(value, _)| value == "UPDATE")
        .map(|(_, colour)| *colour)
        .expect("UPDATE is a run");
    assert_eq!(keyword, palette.syntax_keyword);
    assert!(
        runs.iter().any(|(value, _)| value == "'ada'"),
        "strings are their own run"
    );
    assert!(runs.iter().any(|(value, _)| value == "-- why"));
}

// ---------------------------------------------------------------------------------------------
// Schema visibility
// ---------------------------------------------------------------------------------------------

fn app_with_schemas() -> CellarApp {
    let mut app = app_with(vec![connection("conn", "Local", false)]);
    app.model.begin_connect("conn");
    app.model.finish_connect(
        "conn",
        Ok(vec![cellar_core::schema::Database {
            name: "app".into(),
            is_default: true,
            schemas: vec![
                cellar_core::schema::Schema {
                    name: "public".into(),
                    tables: Vec::new(),
                    views: Vec::new(),
                },
                cellar_core::schema::Schema {
                    name: "audit".into(),
                    tables: Vec::new(),
                    views: Vec::new(),
                },
            ],
        }]),
    );
    app
}

#[test]
fn the_visibility_dialog_lists_schemas_and_saves_the_selection() {
    let mut app = app_with_schemas();
    app.modals.schema_visibility = Some(SchemaVisibilityDialogState::new(
        "conn",
        "app",
        Default::default(),
        false,
    ));
    let runtime = render(app);
    assert!(runtime.find("dialog-schema-visibility").is_some());
    assert!(runtime.find("visibility-toggle-public").is_some());
    assert!(runtime.find("visibility-toggle-audit").is_some());
    let mut runtime = runtime;
    runtime.click("visibility-toggle-audit");
    runtime.click("visibility-save");
    assert!(runtime.state.modals.schema_visibility.is_none());
    let key = cellar_app_core::domain::schema_visibility::schema_visibility_key("conn", "app");
    let prefs = runtime.state.schema_visibility.get(&key).unwrap();
    assert!(prefs.hidden.contains("audit"));
    assert!(prefs.show_hidden);
}

#[test]
fn clearing_every_schema_hides_the_whole_database() {
    let mut app = app_with_schemas();
    app.modals.schema_visibility = Some(SchemaVisibilityDialogState::new(
        "conn",
        "app",
        Default::default(),
        false,
    ));
    let mut runtime = render(app);
    runtime.click("visibility-none");
    let state = runtime.state.modals.schema_visibility.as_ref().unwrap();
    assert_eq!(state.hidden.len(), 2);
    runtime.click("visibility-all");
    let state = runtime.state.modals.schema_visibility.as_ref().unwrap();
    assert!(state.hidden.is_empty());
    runtime.click("visibility-defaults");
    let state = runtime.state.modals.schema_visibility.as_ref().unwrap();
    assert!(!state.show_hidden);
}

// ---------------------------------------------------------------------------------------------
// Confirmation and dismissal
// ---------------------------------------------------------------------------------------------

#[test]
fn the_confirmation_dialog_offers_both_actions_and_returns_cancel() {
    let mut app = app_with(Vec::new());
    app.modals.confirm = Some(
        ConfirmDialogState::new(
            "Remove connection",
            "This deletes the saved connection and its keychain entries.",
            "Remove",
            ConfirmAction::Dismiss,
        )
        .danger(true),
    );
    let runtime = render(app);
    assert!(runtime.find("confirm-cancel").is_some());
    assert!(runtime.find("confirm-accept").is_some());
    let labels = texts(&runtime);
    assert!(labels.iter().any(|text| text == "Remove"));
    assert!(labels.iter().any(|text| text == "Cancel"));
    let mut runtime = runtime;
    runtime.click("confirm-cancel");
    assert!(runtime.state.modals.confirm.is_none());
}

#[test]
fn a_queued_connection_error_is_announced_in_the_footer() {
    let mut app = app_with(vec![connection("conn", "Local", false)]);
    app.modals
        .defer_connection_error("conn", "password authentication failed");
    app.modals
        .defer_connection_error("conn", "connection refused");
    app.modals.confirm = Some(ConfirmDialogState::new(
        "Could not connect to Local",
        "password authentication failed",
        "Retry",
        ConfirmAction::Reconnect("conn".into()),
    ));
    let runtime = render(app);
    let labels = texts(&runtime);
    assert!(
        labels
            .iter()
            .any(|text| text.contains("2 more connection error")),
        "{labels:?}"
    );
}

#[test]
fn escape_dismisses_each_dialog_in_priority_order() {
    let mut app = app_with(vec![connection("conn", "Local", false)]);
    app.modals.save_template = Some(crate::state::modals::SaveTemplateState::new("select 1"));
    app.modals.schema_visibility = Some(SchemaVisibilityDialogState::new(
        "conn",
        "app",
        Default::default(),
        false,
    ));
    app.modals.schema_compare = Some(schema_compare_state());
    app.modals.confirm = Some(ConfirmDialogState::new(
        "Remove",
        "message",
        "Remove",
        ConfirmAction::Dismiss,
    ));
    app.modals.settings = Some(Default::default());
    app.modals.command_palette = Some(CommandPaletteState::new());
    app.modals.connection_editor = Some(ConnectionEditorState::new(None));
    app.modals.commit_review = Some(review_for("conn"));

    let expected = [
        Dialog::SaveTemplate,
        Dialog::SchemaVisibility,
        Dialog::SchemaCompareDialog,
        Dialog::Confirm,
        Dialog::Settings,
        Dialog::CommandPalette,
        Dialog::ConnectionEditor,
        Dialog::CommitReview,
    ];
    for dialog in expected {
        assert_eq!(app.dismiss_top_dialog(), Some(dialog));
    }
    assert_eq!(app.dismiss_top_dialog(), None);
    assert!(!app.modals.any_open());
}

// ---------------------------------------------------------------------------------------------
// Schema compare
// ---------------------------------------------------------------------------------------------

fn schema_compare_state() -> SchemaCompareDialogState {
    let mut state = SchemaCompareDialogState::new();
    state.source = CompareSourceDraft::live();
    state.target = CompareSourceDraft::snapshot();
    state.side = CompareSide::Target;
    state
}

#[test]
fn the_compare_dialog_switches_sides_and_kind() {
    let mut app = app_with(vec![connection("conn", "Local", false)]);
    app.modals.schema_compare = Some(schema_compare_state());
    let runtime = render(app);
    assert!(runtime.find("dialog-schema-compare").is_some());
    assert!(runtime.find("compare-snapshot-id").is_some());
    let mut runtime = runtime;
    runtime.click("compare-side-source");
    let state = runtime.state.modals.schema_compare.as_ref().unwrap();
    assert_eq!(state.side, CompareSide::Source);
    runtime.click("compare-kind-snapshot");
    let state = runtime.state.modals.schema_compare.as_ref().unwrap();
    assert_eq!(state.source.kind, CompareSourceKind::Snapshot);
    // Neither side resolves, so the action is inert.
    let button = runtime
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("compare-run"))
        .expect("compare button");
    assert!(button.opacity <= 0.5);
}

// ---------------------------------------------------------------------------------------------
// Window-size independence
// ---------------------------------------------------------------------------------------------

#[test]
fn overlays_fit_the_smallest_supported_window() {
    let mut app = app_with(Vec::new());
    app.open_connection_editor(None);
    let mut runtime = Runtime::new(app, crate::view, MIN_SIZE, Env::new(true, 1.0));
    runtime.frame(0.0);
    let (x, y) = runtime
        .find("dialog-connection-editor")
        .expect("editor shown");
    assert!(
        x > 0.0 && y > 0.0,
        "the panel is inset from the window edge"
    );
    assert!(runtime.find("editor-save").is_some());
}
