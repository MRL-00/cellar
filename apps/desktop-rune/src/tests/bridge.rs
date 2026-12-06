//! The async bridge: enqueue-then-wake ordering, one-wake batch draining, and
//! stale-result rejection.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::runtime_bridge::{self, AppEvent};
use crate::state::CellarApp;
use crate::state::modals::{CompareSourceDraft, SchemaCompareDialogState};

fn counting_waker() -> (rune::Waker, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&hits);
    let waker: rune::Waker = Arc::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    (waker, hits)
}

#[test]
fn publish_enqueues_before_waking() {
    let mut app = CellarApp::headless(Vec::new());
    let (waker, hits) = counting_waker();
    app.set_waker(waker);

    app.publish(AppEvent::SessionSaved {
        result: Err("disk full".into()),
    });

    assert_eq!(hits.load(Ordering::SeqCst), 1, "the waker ran exactly once");
    // The event is already queued, so a wake that arrives first cannot poll an
    // empty channel and strand the message.
    assert!(app.event_rx.try_recv().is_ok());
}

#[test]
fn one_poll_drains_a_whole_batch() {
    let mut app = CellarApp::headless(Vec::new());
    app.publish(AppEvent::SessionSaved {
        result: Err("first".into()),
    });
    app.publish(AppEvent::SessionSaved {
        result: Err("second".into()),
    });
    assert_eq!(app.bottom.messages.len(), 0);

    let mut tx = rune::Tx::default();
    assert!(
        runtime_bridge::poll(&mut app, 0.0, &mut tx),
        "poll reports a change"
    );
    assert_eq!(
        app.bottom.messages.len(),
        2,
        "both events applied in one turn"
    );

    // A second poll finds nothing left.
    assert!(!runtime_bridge::poll(&mut app, 0.0, &mut tx));
}

#[test]
fn stale_connection_results_are_dropped() {
    let mut app = CellarApp::headless(Vec::new());
    // No such connection, so the revision never matches.
    let changed = runtime_bridge::apply_event(
        &mut app,
        AppEvent::Disconnected {
            connection_id: "missing".into(),
            revision: 99,
            result: Ok(()),
        },
    );
    assert!(!changed, "a stale event must not touch state");
}

#[test]
fn ai_chunks_are_dropped_when_the_generation_moved_on() {
    let mut app = CellarApp::headless(Vec::new());
    app.ai.generation = 7;
    app.ai.streaming = true;
    app.ai.streaming_message = Some(0);
    app.ai
        .messages
        .push(cellar_app_core::domain::ai_message::AiMessage {
            role: cellar_app_core::domain::ai_message::AiRole::Model,
            content: String::new(),
            api_content: None,
            error: false,
            total_tokens: None,
            model: None,
        });

    assert!(!runtime_bridge::apply_event(
        &mut app,
        AppEvent::AiChunk {
            generation: 6,
            text: "stale".into(),
        }
    ));
    assert!(app.ai.messages[0].content.is_empty());

    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::AiChunk {
            generation: 7,
            text: "live".into(),
        }
    ));
    assert_eq!(app.ai.messages[0].content, "live");
    assert!(app.panels.ai_panel_open);
}

#[test]
fn query_failures_mark_the_tab_and_keep_the_message() {
    let mut app = CellarApp::headless(Vec::new());
    // Register a query tab so the model has somewhere to record the failure.
    let target = cellar_app_core::model::QueryTarget {
        connection_id: "conn".into(),
        database: "db".into(),
    };
    let tab_id = app.model.new_query(target);
    app.query_editor_mut(tab_id);
    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::QueryFailed {
            tab_id,
            generation: 0,
            message: "syntax error at or near FROM".into(),
        }
    ));
    let editor = app.query_editor(tab_id).expect("editor");
    assert!(!editor.running);
    assert_eq!(
        editor.error_message.as_deref(),
        Some("syntax error at or near FROM")
    );
    assert!(
        app.bottom
            .messages
            .iter()
            .any(|message| message.contains("syntax error"))
    );
}

#[test]
fn session_save_failure_is_reported_to_the_messages_panel() {
    let mut app = CellarApp::headless(Vec::new());
    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::SessionSaved {
            result: Err("no home directory".into())
        }
    ));
    assert!(
        app.bottom
            .messages
            .iter()
            .any(|message| message.contains("Session save failed"))
    );
}

#[test]
fn updater_progress_moves_the_toast_state() {
    let mut app = CellarApp::headless(Vec::new());
    assert!(runtime_bridge::apply_event(
        &mut app,
        AppEvent::UpdateInstallProgress { fraction: 0.42 }
    ));
    assert!(matches!(
        app.modals.updater.status,
        cellar_app_core::domain::updater_core::UpdateStatus::Downloading(fraction)
            if (fraction - 0.42).abs() < 1e-6
    ));
}

#[test]
fn session_snapshot_round_trips_through_the_disk_shape() {
    let mut app = CellarApp::headless(Vec::new());
    app.panels.sidebar_width = 301.0;
    app.panels.bottom_panel_open = true;
    app.preferences.font_size_px = 15.0;
    let session = app.session();
    assert_eq!(session.version, cellar_app_core::session::SESSION_VERSION);
    assert_eq!(session.sidebar_width, 301.0);
    assert!(session.layout.expect("layout is always written").bottom);
    assert!(
        serde_json::to_vec(&session).is_ok(),
        "session is serialisable"
    );
}

#[test]
fn events_apply_without_a_transaction_for_tests_and_handlers() {
    let mut app = CellarApp::headless(Vec::new());
    let changed = runtime_bridge::apply_event(
        &mut app,
        AppEvent::AiModelsLoaded {
            models: Err("no key".into()),
        },
    );
    assert!(changed);
    assert_eq!(app.ai.error.as_deref(), Some("no key"));
    assert!(!app.ai.models_loading);
}

/// A saved local connection, so a schema-compare draft can resolve a side.
fn local_connection() -> cellar_core::driver::ConnectionConfig {
    cellar_core::driver::ConnectionConfig {
        id: "conn".into(),
        name: "Local".into(),
        engine: cellar_core::driver::Engine::Postgres,
        host: "localhost".into(),
        port: 5432,
        database: "app".into(),
        user: "cellar".into(),
        ssl_mode: cellar_core::driver::SslMode::Prefer,
        ssh: None,
        env_tag: Some(cellar_core::driver::EnvTag::Local),
        application_name: None,
        color: None,
    }
}

#[test]
fn the_compare_dialog_captures_a_live_schema_and_refuses_a_snapshot_side() {
    let mut app = CellarApp::headless(vec![local_connection()]);
    let mut dialog = SchemaCompareDialogState::new();
    dialog.source = CompareSourceDraft::live();
    dialog.source.connection_id = Some("conn".into());
    dialog.source.database = "app".into();
    dialog.source.schema = "public".into();
    app.modals.schema_compare = Some(dialog);

    app.spawn_save_schema_snapshot();
    let state = app.modals.schema_compare.as_ref().expect("dialog");
    assert!(
        state.busy,
        "the capture starts and the button reads Capturing…"
    );
    assert!(state.error.is_none());

    // The snapshot side has nothing live to read.
    let mut app = CellarApp::headless(vec![local_connection()]);
    let mut dialog = SchemaCompareDialogState::new();
    dialog.side = crate::state::modals::CompareSide::Target;
    app.modals.schema_compare = Some(dialog);
    app.spawn_save_schema_snapshot();
    let state = app.modals.schema_compare.as_ref().expect("dialog");
    assert!(!state.busy);
    assert!(state.error.is_some(), "the dialog explains why nothing ran");
}

#[test]
fn snapshot_ids_are_safe_local_file_names() {
    use crate::runtime_bridge::{snapshot_slug, valid_snapshot_id};

    assert_eq!(snapshot_slug("Prod / Main"), "prod---main");
    assert_eq!(snapshot_slug("   "), "snapshot");
    assert!(valid_snapshot_id("prod-main-1700000000000"));
    assert!(!valid_snapshot_id(""));
    assert!(!valid_snapshot_id("../prod"));
    assert!(!valid_snapshot_id("prod/main"));
}
