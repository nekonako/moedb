use std::path::PathBuf;

use super::*;
use crate::action::SplitDrag;
use crate::config::{Config, ConnectionConfig, DatabaseConfig, PgParams};
use crate::database::value::Column;
use crate::database::{Node, QueryLanguage, QueryResult, ResultView, Value};
use crate::state::workspace::{EDITOR_PCT_RANGE, EXPLORER_PCT_RANGE};
use crate::state::{Dialog, InsertField, NoticeKind, Screen};

fn test_state() -> State {
    State::new(
        &Config::default(),
        PathBuf::from("/tmp/moedb-test.toml"),
        PathBuf::from("/tmp/moedb-hist.toml"),
        PathBuf::from("/tmp/moedb-saved.toml"),
        vec![],
        vec![],
    )
}

#[test]
fn resize_explorer_and_editor_pct_clamp() {
    let mut state = test_state();
    state.workspace = Some(WorkspaceState::new("local", QueryLanguage::Sql));

    update(&mut state, Action::ResizeExplorer(100));
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.explorer_pct, EXPLORER_PCT_RANGE.1);

    update(&mut state, Action::ResizeExplorer(-100));
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.explorer_pct, EXPLORER_PCT_RANGE.0);

    update(&mut state, Action::ResizeEditor(-100));
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.editor_pct, EDITOR_PCT_RANGE.0);
}

#[test]
fn split_drag_follows_active_target() {
    let mut state = test_state();
    state.workspace = Some(WorkspaceState::new("local", QueryLanguage::Sql));

    // Drag moves without an active drag target are ignored.
    update(&mut state, Action::SplitDragMove(30));
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.explorer_pct, 15);

    update(&mut state, Action::BeginSplitDrag(SplitDrag::ExplorerWidth));
    update(&mut state, Action::SplitDragMove(42));
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.explorer_pct, 42);
    assert_eq!(ws.editor_pct, 40);

    // Ending the drag clears the target and further moves do nothing.
    update(&mut state, Action::EndSplitDrag);
    assert!(state.drag_split.is_none());
    update(&mut state, Action::SplitDragMove(10));
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.explorer_pct, 42);
    assert_eq!(ws.editor_pct, 40);
}

#[test]
fn connect_failed_sets_error_notice() {
    let mut state = test_state();
    update(
        &mut state,
        Action::ConnectFailed {
            name: "prod".into(),
            error: "password auth failed".into(),
        },
    );
    let notice = state.notice.expect("error notice should be set");
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(notice.message.contains("password auth failed"));
    assert!(state.connections.connecting.is_none());
}

#[test]
fn destructive_sql_opens_confirmation_dialog_instead_of_running() {
    let mut state = test_state();
    update(
        &mut state,
        Action::Connected {
            name: "local".into(),
            language: QueryLanguage::Sql,
            caps: DbCapabilities::POSTGRES,
        },
    );
    update(&mut state, Action::NewQueryTab);
    state
        .workspace
        .as_mut()
        .unwrap()
        .active_mut()
        .unwrap()
        .editor
        .set_text("DELETE FROM users;");
    let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
    assert!(matches!(
        state.dialog,
        Some(Dialog::ConfirmDestructiveSql { .. })
    ));
    assert!(!effects.iter().any(|e| matches!(e, Effect::RunQuery { .. })));
}

#[test]
fn stale_async_query_response_is_ignored() {
    let mut state = test_state();
    update(
        &mut state,
        Action::Connected {
            name: "local".into(),
            language: QueryLanguage::Sql,
            caps: DbCapabilities::POSTGRES,
        },
    );
    update(&mut state, Action::NewQueryTab);
    let ws = state.workspace.as_mut().unwrap();
    let tab = ws.active_mut().unwrap();
    tab.editor.set_text("SELECT 1");
    let tab_id = tab.id;
    let _ = update(&mut state, Action::ExecuteQuery { run_all: false });
    let req1 = state
        .workspace
        .as_ref()
        .unwrap()
        .active()
        .unwrap()
        .execution
        .request_id;
    let _ = update(&mut state, Action::ExecuteQuery { run_all: false });
    let req2 = state
        .workspace
        .as_ref()
        .unwrap()
        .active()
        .unwrap()
        .execution
        .request_id;
    assert_ne!(req1, req2);

    update(
        &mut state,
        Action::QueryFinished {
            tab_id,
            request_id: req1,
            result: Ok(ResultView::Text("STALE".into())),
            cancelled: false,
            duration_ms: 5,
        },
    );
    assert!(
        state
            .workspace
            .as_ref()
            .unwrap()
            .active()
            .unwrap()
            .viewer
            .view
            .is_none()
    );

    update(
        &mut state,
        Action::QueryFinished {
            tab_id,
            request_id: req2,
            result: Ok(ResultView::Text("FRESH".into())),
            cancelled: false,
            duration_ms: 7,
        },
    );
    match state
        .workspace
        .as_ref()
        .unwrap()
        .active()
        .unwrap()
        .viewer
        .view
        .as_ref()
        .unwrap()
    {
        ResultView::Text(t) => assert_eq!(t, "FRESH"),
        _ => panic!("expected text view"),
    }
}

#[test]
fn preview_loaded_preserves_has_more_and_targets_original_tab() {
    let mut state = test_state();
    update(
        &mut state,
        Action::Connected {
            name: "local".into(),
            language: QueryLanguage::Sql,
            caps: DbCapabilities::POSTGRES,
        },
    );
    update(
        &mut state,
        Action::ChildrenLoaded {
            connection_name: "local".into(),
            path: vec![],
            name_path: vec![],
            children: vec![Node::schema("public")],
        },
    );
    update(
        &mut state,
        Action::ChildrenLoaded {
            connection_name: "local".into(),
            path: vec![0],
            name_path: vec!["public".into()],
            children: vec![Node::table("users", None)],
        },
    );
    state.workspace.as_mut().unwrap().explorer.selected = vec![0, 0];
    let effects = update(&mut state, Action::OpenPreview);
    let (tab_id, req_id) = match &effects[0] {
        Effect::LoadPreview {
            tab_id, request_id, ..
        } => (*tab_id, *request_id),
        _ => panic!("expected LoadPreview effect"),
    };

    update(&mut state, Action::NewQueryTab);

    let grid = QueryResult {
        columns: vec![Column {
            name: "id".into(),
            data_type: "int4".into(),
        }],
        rows: vec![vec![Value::Integer(1)]],
        affected_rows: 0,
        has_more: true,
        primary_keys: vec!["id".into()],
        foreign_keys: vec![],
    };
    update(
        &mut state,
        Action::PreviewLoaded {
            tab_id,
            request_id: req_id,
            result: Ok(grid),
        },
    );

    let ws = state.workspace.as_ref().unwrap();
    assert!(ws.active().unwrap().viewer.view.is_none());
    assert!(ws.tabs[0].viewer.has_more);
    assert_eq!(ws.tabs[0].viewer.row_count(), 1);
}

#[test]
fn connection_form_validates_and_saves() {
    let mut state = test_state();
    state.connections.projects.push(crate::config::Project {
        name: "Default".into(),
        connections: vec![],
    });
    state.connections.open_project_at(0);
    update(&mut state, Action::OpenNewConnection);
    update(&mut state, Action::FormSubmit);
    match state.dialog.as_ref().unwrap() {
        Dialog::ConnectionForm(form) => assert!(form.error.is_some()),
        _ => panic!("expected ConnectionForm"),
    }

    for ch in "local-pg".chars() {
        update(&mut state, Action::FormChar(ch));
    }
    let effects = update(&mut state, Action::FormSubmit);
    assert!(state.dialog.is_none());
    assert_eq!(state.connections.items.len(), 1);
    assert!(matches!(effects.first(), Some(Effect::SaveConfig { .. })));
}

#[test]
fn url_import_with_sslmode_folds_tls_caveat_into_save_message() {
    let mut state = test_state();
    state.connections.projects.push(crate::config::Project {
        name: "Default".into(),
        connections: vec![],
    });
    state.connections.open_project_at(0);
    update(&mut state, Action::OpenUrlImport);
    for ch in "postgresql://db.internal/app?sslmode=require".chars() {
        update(&mut state, Action::UrlImportChar(ch));
    }
    update(&mut state, Action::UrlImportSubmit);
    // URL import prefills the name, so one submit saves right away.
    let effects = update(&mut state, Action::FormSubmit);
    assert!(state.dialog.is_none());
    match effects.first() {
        Some(Effect::SaveConfig { message, .. }) => {
            assert!(
                message.contains("sslmode 'require' ignored"),
                "got: {message}"
            );
        }
        _ => panic!("expected SaveConfig effect"),
    }
}

#[test]
fn sslmode_disable_pastes_without_tls_caveat() {
    let mut state = test_state();
    state.connections.projects.push(crate::config::Project {
        name: "Default".into(),
        connections: vec![],
    });
    state.connections.open_project_at(0);
    update(&mut state, Action::OpenUrlImport);
    for ch in "postgresql://db.internal/app?sslmode=disable".chars() {
        update(&mut state, Action::UrlImportChar(ch));
    }
    update(&mut state, Action::UrlImportSubmit);
    let effects = update(&mut state, Action::FormSubmit);
    match effects.first() {
        Some(Effect::SaveConfig { message, .. }) => {
            assert!(!message.contains("sslmode"), "got: {message}");
        }
        _ => panic!("expected SaveConfig effect"),
    }
}

// ── SQL autocomplete integration ───────────────────────────────────

fn editor_state() -> State {
    let mut state = test_state();
    update(
        &mut state,
        Action::Connected {
            name: "local".into(),
            language: QueryLanguage::Sql,
            caps: DbCapabilities::POSTGRES,
        },
    );
    update(&mut state, Action::NewQueryTab);
    state
}

fn type_text(state: &mut State, text: &str) -> Vec<Effect> {
    let mut effects = vec![];
    for ch in text.chars() {
        effects.extend(update(state, Action::EditorChar(ch)));
    }
    effects
}

fn seed_cache(state: &mut State) {
    let ws = state.workspace.as_mut().unwrap();
    ws.schema_cache.set_tables(
        "public",
        vec![("users".to_string(), false), ("orders".to_string(), false)],
    );
}

#[test]
fn toggle_completion_opens_and_closes_popup() {
    let mut state = editor_state();
    update(&mut state, Action::ToggleCompletion);
    assert!(state.workspace.as_ref().unwrap().completion.active);
    assert!(
        !state
            .workspace
            .as_ref()
            .unwrap()
            .completion
            .items
            .is_empty()
    );
    update(&mut state, Action::ToggleCompletion);
    assert!(!state.workspace.as_ref().unwrap().completion.active);
}

#[test]
fn typing_from_completes_cached_tables() {
    let mut state = editor_state();
    seed_cache(&mut state);
    type_text(&mut state, "SELECT * FROM us");
    let ws = state.workspace.as_ref().unwrap();
    assert!(ws.completion.active);
    assert!(
        ws.completion
            .items
            .iter()
            .any(|i| i.kind == completion::CompletionKind::Table && i.label == "users")
    );
}

#[test]
fn dot_qualifier_fetches_columns_and_completes_them() {
    let mut state = editor_state();
    seed_cache(&mut state);
    let effects = type_text(&mut state, "SELECT * FROM public.users.");
    assert!(effects.iter().any(|e| matches!(
        e,
        Effect::LoadSchemaPath { name_path, .. }
            if name_path == &["public".to_string(), "users".to_string()]
    )));
    update(
        &mut state,
        Action::ColumnsLoaded {
            connection_name: "local".into(),
            name_path: vec!["public".into(), "users".into()],
            children: vec![Node::column("id", "int8"), Node::column("email", "text")],
        },
    );
    let ws = state.workspace.as_ref().unwrap();
    assert!(
        ws.completion
            .items
            .iter()
            .any(|i| i.kind == completion::CompletionKind::Column && i.label == "email")
    );
    assert!(
        !ws.completion
            .is_fetching(&["public".to_string(), "users".to_string()])
    );
}

#[test]
fn accept_inserts_selected_item() {
    let mut state = editor_state();
    type_text(&mut state, "SEL");
    assert!(state.workspace.as_ref().unwrap().completion.active);
    update(&mut state, Action::CompletionAccept);
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.active().unwrap().editor.lines[0], "SELECT");
    assert!(!ws.completion.active);
}

#[test]
fn esc_closes_popup_and_extensions_stay_dismissed() {
    let mut state = editor_state();
    seed_cache(&mut state);
    type_text(&mut state, "SELECT * FROM us");
    assert!(state.workspace.as_ref().unwrap().completion.active);
    update(&mut state, Action::CompletionClose);
    assert!(!state.workspace.as_ref().unwrap().completion.active);
    // Extending the dismissed word keeps the popup closed (no reopen spam).
    type_text(&mut state, "e");
    type_text(&mut state, "r");
    assert!(!state.workspace.as_ref().unwrap().completion.active);
    // Backspacing off the dismissed word and typing a fresh one reopens.
    update(&mut state, Action::EditorBackspace);
    update(&mut state, Action::EditorBackspace);
    update(&mut state, Action::EditorBackspace);
    type_text(&mut state, "or");
    assert!(state.workspace.as_ref().unwrap().completion.active);
}

#[test]
fn editor_undo_redo_roundtrip() {
    let mut state = editor_state();
    type_text(&mut state, "SELECT 1;");
    update(&mut state, Action::EditorUndo);
    assert_eq!(
        state
            .workspace
            .as_ref()
            .unwrap()
            .active()
            .unwrap()
            .editor
            .text(),
        ""
    );
    update(&mut state, Action::EditorRedo);
    assert_eq!(
        state
            .workspace
            .as_ref()
            .unwrap()
            .active()
            .unwrap()
            .editor
            .text(),
        "SELECT 1;"
    );
    // Undo at the empty buffer is a no-op and must not panic.
    update(&mut state, Action::EditorUndo);
    update(&mut state, Action::EditorUndo);
    assert_eq!(
        state
            .workspace
            .as_ref()
            .unwrap()
            .active()
            .unwrap()
            .editor
            .text(),
        ""
    );
}

#[test]
fn editor_undo_redo_follows_keymap() {
    use crate::keymap::map;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut state = editor_state();
    state.focus = Focus::Editor;
    let ctrl = KeyModifiers::CONTROL;
    let actions = map(&state, KeyEvent::new(KeyCode::Char('z'), ctrl));
    assert!(matches!(actions.as_slice(), [Action::EditorUndo]));
    let actions = map(&state, KeyEvent::new(KeyCode::Char('y'), ctrl));
    assert!(matches!(actions.as_slice(), [Action::EditorRedo]));
}

#[test]
fn children_loaded_populates_schema_cache() {
    let mut state = editor_state();
    update(
        &mut state,
        Action::ChildrenLoaded {
            connection_name: "local".into(),
            path: vec![],
            name_path: vec![],
            children: vec![Node::schema("public")],
        },
    );
    update(
        &mut state,
        Action::ChildrenLoaded {
            connection_name: "local".into(),
            path: vec![0],
            name_path: vec!["public".into()],
            children: vec![Node::table("users", None)],
        },
    );
    let ws = state.workspace.as_ref().unwrap();
    assert!(ws.schema_cache.has_schema("public"));
    assert!(ws.schema_cache.table("public", "users").is_some());
}

// ── Multi-connection switching ──────────────────────────

#[test]
fn switching_connection_preserves_explorer_tree_and_schema_cache() {
    let mut state = test_state();
    update(
        &mut state,
        Action::Connected {
            name: "local".into(),
            language: QueryLanguage::Sql,
            caps: DbCapabilities::POSTGRES,
        },
    );
    update(
        &mut state,
        Action::ChildrenLoaded {
            connection_name: "local".into(),
            path: vec![],
            name_path: vec![],
            children: vec![Node::schema("public")],
        },
    );
    let effects = update(
        &mut state,
        Action::Connected {
            name: "prod".into(),
            language: QueryLanguage::Sql,
            caps: DbCapabilities::POSTGRES,
        },
    );
    // Fresh connection must fetch its root.
    assert!(effects.iter().any(|e| matches!(
        e,
        Effect::LoadChildren { connection_name, .. } if connection_name == "prod"
    )));

    // Switch back: cached tree + schema cache restored, no re-fetch.
    let effects = update(
        &mut state,
        Action::SwitchConnection {
            name: "local".into(),
        },
    );
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::LoadChildren { .. }))
    );
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.connection_name, "local");
    assert_eq!(ws.explorer.root.load_state, LoadState::Loaded);
    assert_eq!(ws.explorer.root.children.len(), 1);
    assert!(ws.schema_cache.has_schema("public"));

    // Switching to prod again re-fetches its (still unknown) root.
    let effects = update(
        &mut state,
        Action::SwitchConnection {
            name: "prod".into(),
        },
    );
    assert!(effects.iter().any(|e| matches!(
        e,
        Effect::LoadChildren { connection_name, .. } if connection_name == "prod"
    )));
}

#[test]
fn cycle_connection_wraps_between_open_connections() {
    let mut state = test_state();
    for name in ["local", "prod"] {
        update(
            &mut state,
            Action::Connected {
                name: name.into(),
                language: QueryLanguage::Sql,
                caps: DbCapabilities::POSTGRES,
            },
        );
    }
    assert_eq!(state.workspace.as_ref().unwrap().connection_name, "prod");
    update(&mut state, Action::CycleConnection(1));
    assert_eq!(state.workspace.as_ref().unwrap().connection_name, "local");
    update(&mut state, Action::CycleConnection(1));
    assert_eq!(state.workspace.as_ref().unwrap().connection_name, "prod");
    update(&mut state, Action::CycleConnection(-1));
    assert_eq!(state.workspace.as_ref().unwrap().connection_name, "local");
}

#[test]
fn connect_index_on_open_connection_switches_without_network() {
    let mut state = test_state();
    update(
        &mut state,
        Action::Connected {
            name: "local".into(),
            language: QueryLanguage::Sql,
            caps: DbCapabilities::POSTGRES,
        },
    );
    state.connections.projects.push(crate::config::Project {
        name: "Default".into(),
        connections: vec![ConnectionConfig {
            name: "local".into(),
            default_mode: None,
            locked_mode: None,
            database: DatabaseConfig::Postgres(PgParams {
                host: "localhost".into(),
                port: 5432,
                db_name: "moedb".into(),
                username: "neko".into(),
                password: String::new(),
            }),
        }],
    });
    state.connections.clamp_tree();
    state.screen = Screen::Connections;
    let effects = update(
        &mut state,
        Action::ConnectByName {
            name: "local".into(),
        },
    );
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::Connect { .. })),
        "already-open connection must switch locally, not reconnect"
    );
    assert!(matches!(state.screen, Screen::Workspace));
    assert_eq!(state.workspace.as_ref().unwrap().connection_name, "local");
    assert!(state.connections.connecting.is_none());
}

#[test]
fn disconnect_clears_connection_cache() {
    let mut state = test_state();
    update(
        &mut state,
        Action::Connected {
            name: "local".into(),
            language: QueryLanguage::Sql,
            caps: DbCapabilities::POSTGRES,
        },
    );
    update(
        &mut state,
        Action::Connected {
            name: "prod".into(),
            language: QueryLanguage::Sql,
            caps: DbCapabilities::POSTGRES,
        },
    );
    update(
        &mut state,
        Action::SwitchConnection {
            name: "prod".into(),
        },
    );
    update(&mut state, Action::Disconnect);
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.connection_name, "local");
    assert!(!ws.open_connections.contains(&"prod".to_string()));
    assert!(!ws.explorer_cache.contains_key("prod"));
    assert!(!ws.schema_caches.contains_key("prod"));
    assert!(!ws.caps.contains_key("prod"));
}

fn connect_with_caps(state: &mut State, caps: DbCapabilities) {
    update(
        state,
        Action::Connected {
            name: "local".into(),
            language: QueryLanguage::Sql,
            caps,
        },
    );
}

#[test]
fn cancel_capability_is_opt_in() {
    const { assert!(DbCapabilities::POSTGRES.cancel) };
    assert!(!DbCapabilities::default().cancel);

    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::default());
    // Redis-like drivers must not promise cancellation.
    assert!(!db_caps(&state, "local").cancel);
    // Unknown connections degrade to all-false.
    assert!(!db_caps(&state, "nope").cancel);
}

fn notice_contains(state: &State, needle: &str) -> bool {
    state
        .notice
        .as_ref()
        .is_some_and(|n| n.message.contains(needle))
}

#[test]
fn explain_analyze_gated_without_capability() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::default());
    update(&mut state, Action::NewQueryTab);
    state
        .workspace
        .as_mut()
        .unwrap()
        .active_mut()
        .unwrap()
        .editor
        .set_text("SELECT 1;");
    let effects = update(&mut state, Action::ExplainAnalyze);
    assert!(effects.is_empty());
    assert!(notice_contains(&state, "EXPLAIN ANALYZE"));
}

#[test]
fn run_all_gated_without_multi_statement_capability() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::default());
    update(&mut state, Action::NewQueryTab);
    state
        .workspace
        .as_mut()
        .unwrap()
        .active_mut()
        .unwrap()
        .editor
        .set_text("SELECT 1;\nSELECT 2;");
    let effects = update(&mut state, Action::ExecuteQuery { run_all: true });
    assert!(effects.is_empty());
    assert!(notice_contains(&state, "multi-statement"));
    // Single-statement execution must keep working on capped connections.
    let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
    assert!(effects.iter().any(|e| matches!(e, Effect::RunQuery { .. })));
}

#[test]
fn sql_guards_skipped_without_capability() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::default());
    update(&mut state, Action::NewQueryTab);
    state
        .workspace
        .as_mut()
        .unwrap()
        .active_mut()
        .unwrap()
        .editor
        .set_text("DELETE FROM users;");
    let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
    assert!(!matches!(
        state.dialog,
        Some(Dialog::ConfirmDestructiveSql { .. })
    ));
    assert!(effects.iter().any(|e| matches!(e, Effect::RunQuery { .. })));
}

#[test]
fn row_editing_and_fk_jump_gated_without_capability() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::default());
    let effects = update(&mut state, Action::OpenEditCell);
    assert!(effects.is_empty());
    assert!(notice_contains(&state, "not supported"));
    let effects = update(&mut state, Action::OpenDeleteRow);
    assert!(effects.is_empty());
    let effects = update(&mut state, Action::JumpForeignKey);
    assert!(effects.is_empty());
    assert!(notice_contains(&state, "not supported"));
}

#[test]
fn form_builds_redis_connection() {
    let mut state = test_state();
    state.connections.projects.push(crate::config::Project {
        name: "Default".into(),
        connections: vec![],
    });
    state.connections.open_project_at(0);
    update(&mut state, Action::OpenNewConnection);
    // Cycle to Redis: port 5432 -> 6379 and db "postgres" -> index "0".
    update(&mut state, Action::FormCycleDriver(1));
    for c in "cache".chars() {
        update(&mut state, Action::FormChar(c));
    }
    let effects = update(&mut state, Action::FormSubmit);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::SaveConfig { .. }))
    );
    let cfg = state.connections.items.last().unwrap();
    assert_eq!(cfg.name, "cache");
    match &cfg.database {
        DatabaseConfig::Redis(p) => {
            assert_eq!(p.host, "127.0.0.1");
            assert_eq!(p.port, 6379);
            assert_eq!(p.db, 0);
        }
        other => panic!("expected redis, got {other:?}"),
    }
}

#[test]
fn redis_db_field_validated_and_driver_row_not_typed() {
    let mut state = test_state();
    update(&mut state, Action::OpenNewConnection);
    update(&mut state, Action::FormCycleDriver(1));
    // Driver row (index 6) ignores typing.
    for _ in 0..6 {
        update(&mut state, Action::FormFieldMove(1));
    }
    update(&mut state, Action::FormChar('x'));
    update(&mut state, Action::FormBackspace);
    {
        let Some(Dialog::ConnectionForm(form)) = &state.dialog else {
            panic!("form should be open");
        };
        assert_eq!(form.active_field, 6);
        assert!(form.fields[0].is_empty());
    }
    // Back on the name field, submit without a name -> error, not added.
    update(&mut state, Action::FormFieldMove(-6));
    update(&mut state, Action::FormSubmit);
    let Some(Dialog::ConnectionForm(form)) = &state.dialog else {
        panic!("form should stay open on validation error");
    };
    assert!(form.error.is_some());
    assert_eq!(state.connections.items.len(), 0);
    // Cycling back to Postgres restores the default port.
    update(&mut state, Action::FormCycleDriver(-1));
    let Some(Dialog::ConnectionForm(form)) = &state.dialog else {
        panic!("form should be open");
    };
    assert!(matches!(
        form.driver,
        crate::state::connections::FormDriver::Postgres
    ));
    assert_eq!(form.fields[2], "5432");
}

// ---------- DB mode guards ----------

fn mode_of(state: &State, conn: &str) -> crate::mode::DbMode {
    state.workspace.as_ref().unwrap().mode_for(conn)
}

fn set_editor(state: &mut State, sql: &str) {
    state
        .workspace
        .as_mut()
        .unwrap()
        .active_mut()
        .unwrap()
        .editor
        .set_text(sql);
}

#[test]
fn read_only_mode_blocks_writes_and_allows_reads() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::POSTGRES);
    update(&mut state, Action::NewQueryTab);
    // Downgrade RW -> RO applies directly (no confirmation needed).
    let _ = update(&mut state, Action::SetMode(crate::mode::DbMode::ReadOnly));
    assert_eq!(mode_of(&state, "local"), crate::mode::DbMode::ReadOnly);

    // Reads still execute.
    set_editor(&mut state, "SELECT 1;");
    let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
    assert!(effects.iter().any(|e| matches!(e, Effect::RunQuery { .. })));

    // Writes are refused at the effect layer with an error notice.
    set_editor(&mut state, "INSERT INTO t VALUES (1);");
    let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::RunQuery { .. })),
        "read-only mode must not spawn a query effect"
    );
    assert!(notice_contains(&state, "Read-only"));
}

#[test]
fn read_only_to_read_write_requires_confirmation() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::POSTGRES);
    update(&mut state, Action::NewQueryTab);
    let _ = update(&mut state, Action::SetMode(crate::mode::DbMode::ReadOnly));

    // Escalation only opens a confirmation dialog; the mode stays RO.
    let _ = update(&mut state, Action::SetMode(crate::mode::DbMode::ReadWrite));
    let Some(Dialog::ModeSwitchConfirm { target, .. }) = &state.dialog else {
        panic!("expected ModeSwitchConfirm dialog");
    };
    assert_eq!(*target, crate::mode::DbMode::ReadWrite);
    assert_eq!(mode_of(&state, "local"), crate::mode::DbMode::ReadOnly);

    // INSERT stays blocked while the confirmation is pending.
    set_editor(&mut state, "INSERT INTO t VALUES (1);");
    let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
    assert!(!effects.iter().any(|e| matches!(e, Effect::RunQuery { .. })));

    // Confirming applies the switch and writes go through.
    let _ = update(&mut state, Action::ConfirmModeSwitch);
    assert_eq!(mode_of(&state, "local"), crate::mode::DbMode::ReadWrite);
    let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
    assert!(effects.iter().any(|e| matches!(e, Effect::RunQuery { .. })));
}

#[test]
fn read_only_blocks_row_edit_submit() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::POSTGRES);
    update(&mut state, Action::NewQueryTab);
    let _ = update(&mut state, Action::SetMode(crate::mode::DbMode::ReadOnly));
    let tab_id = state.workspace.as_ref().unwrap().active().unwrap().id;
    state
        .workspace
        .as_mut()
        .unwrap()
        .active_mut()
        .unwrap()
        .preview_path = Some(vec!["public".into(), "users".into()]);

    state.dialog = Some(Dialog::EditCell {
        tab_id,
        path: vec!["public".into(), "users".into()],
        column: "name".into(),
        col_type: "text".into(),
        value: "x".into(),
        is_null: false,
        pk_conditions: vec![("id".into(), "1".into())],
        sql_preview: String::new(),
    });
    let effects = update(&mut state, Action::EditCellSubmit);
    assert!(effects.is_empty(), "RO mode must not submit a row edit");
    assert!(notice_contains(&state, "row edits"));
    assert!(
        !state
            .workspace
            .as_ref()
            .unwrap()
            .active()
            .unwrap()
            .viewer
            .loading,
        "a refused RO edit must not leave the results spinner stuck"
    );

    // RW mode submits the DML effect (escalation needs confirmation).
    let _ = update(&mut state, Action::SetMode(crate::mode::DbMode::ReadWrite));
    let _ = update(&mut state, Action::ConfirmModeSwitch);
    state.dialog = Some(Dialog::EditCell {
        tab_id,
        path: vec!["public".into(), "users".into()],
        column: "name".into(),
        col_type: "text".into(),
        value: "x".into(),
        is_null: false,
        pk_conditions: vec![("id".into(), "1".into())],
        sql_preview: String::new(),
    });
    let effects = update(&mut state, Action::EditCellSubmit);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::RunDmlAndRefresh { .. }))
    );
}

#[test]
fn read_only_blocks_row_delete_confirm() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::POSTGRES);
    update(&mut state, Action::NewQueryTab);
    let _ = update(&mut state, Action::SetMode(crate::mode::DbMode::ReadOnly));
    let tab_id = state.workspace.as_ref().unwrap().active().unwrap().id;
    state
        .workspace
        .as_mut()
        .unwrap()
        .active_mut()
        .unwrap()
        .preview_path = Some(vec!["public".into(), "users".into()]);
    state.dialog = Some(Dialog::DeleteRowConfirm {
        tab_id,
        sql: "DELETE FROM public.users WHERE id = 1".into(),
    });
    let effects = update(&mut state, Action::DeleteRowConfirm);
    assert!(effects.is_empty(), "RO mode must not delete a row");
    assert!(notice_contains(&state, "row deletion"));
    assert!(
        !state
            .workspace
            .as_ref()
            .unwrap()
            .active()
            .unwrap()
            .viewer
            .loading,
        "a refused RO delete must not leave the results spinner stuck"
    );
}

#[test]
fn cancel_query_dismisses_stuck_results_spinner() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::POSTGRES);
    update(&mut state, Action::NewQueryTab);
    {
        let tab = state.workspace.as_mut().unwrap().active_mut().unwrap();
        tab.viewer.begin();
        assert!(tab.viewer.loading);
    }
    // No cancellable query is executing, but Ctrl+X must still clear the
    // spinner instead of leaving the UI stuck on "Loading…".
    let effects = update(&mut state, Action::CancelQuery);
    assert!(effects.is_empty());
    assert!(
        !state
            .workspace
            .as_ref()
            .unwrap()
            .active()
            .unwrap()
            .viewer
            .loading,
        "CancelQuery must dismiss a stuck results spinner"
    );
}

#[test]
fn redis_read_only_guard_uses_command_whitelist() {
    let mut state = test_state();
    update(
        &mut state,
        Action::Connected {
            name: "cache".into(),
            language: QueryLanguage::RedisCli,
            caps: DbCapabilities::default(),
        },
    );
    update(&mut state, Action::NewQueryTab);
    let _ = update(&mut state, Action::SetMode(crate::mode::DbMode::ReadOnly));
    assert_eq!(mode_of(&state, "cache"), crate::mode::DbMode::ReadOnly);

    // Whitelisted reads execute.
    set_editor(&mut state, "GET mykey");
    let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
    assert!(effects.iter().any(|e| matches!(e, Effect::RunQuery { .. })));

    // Non-whitelisted commands are treated as writes and blocked.
    set_editor(&mut state, "SET k v");
    let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::RunQuery { .. })),
        "read-only Redis must not spawn a command effect"
    );
    assert!(notice_contains(&state, "Read-only"));
}

#[test]
fn project_crud_flow() {
    let mut state = test_state();

    // Create a project through the dialog.
    update(&mut state, Action::OpenNewProject);
    assert!(matches!(state.dialog, Some(Dialog::ProjectForm { .. })));
    for ch in "work".chars() {
        update(&mut state, Action::FormChar(ch));
    }
    let effects = update(&mut state, Action::FormSubmit);
    assert!(matches!(effects.first(), Some(Effect::SaveConfig { .. })));
    assert_eq!(state.connections.projects.len(), 1);
    // Simulate the save round-trip.
    if let Some(Effect::SaveConfig { config, .. }) = effects.first() {
        update(
            &mut state,
            Action::ConfigSaved {
                config: config.clone(),
                message: "ok".into(),
            },
        );
    }

    // Duplicate names are rejected.
    update(&mut state, Action::OpenNewProject);
    for ch in "work".chars() {
        update(&mut state, Action::FormChar(ch));
    }
    let effects = update(&mut state, Action::FormSubmit);
    assert!(effects.is_empty());
    match &state.dialog {
        Some(Dialog::ProjectForm { error, .. }) => assert!(error.is_some()),
        _ => panic!("expected project form"),
    }

    // Select the project row, then add a connection inside it.
    update(&mut state, Action::CloseDialog);
    update(&mut state, Action::TreeActivate);
    assert_eq!(state.screen, Screen::Connections);
    assert_eq!(state.connections.open_project, Some(0));
    update(&mut state, Action::OpenNewConnection);
    for ch in "main".chars() {
        update(&mut state, Action::FormChar(ch));
    }
    let effects = update(&mut state, Action::FormSubmit);
    assert!(matches!(effects.first(), Some(Effect::SaveConfig { .. })));
    assert_eq!(state.connections.items.len(), 1);
    assert_eq!(state.connections.projects[0].connections.len(), 1);

    // The cursor parked on the new connection row after the add; step up to
    // the project row, then rename the open project ('e' on the project row).
    update(&mut state, Action::TreeMove(-1));
    assert!(matches!(
        state.connections.selected_row(),
        Some(crate::state::connections::TreeRow::Project(0))
    ));
    update(&mut state, Action::TreeEdit);
    // ProjectForm has no cursor position: backspace pops from the end.
    for _ in 0..4 {
        update(&mut state, Action::FormBackspace);
    }
    for ch in "xork".chars() {
        update(&mut state, Action::FormChar(ch));
    }
    update(&mut state, Action::FormSubmit);
    assert_eq!(state.connections.projects[0].name, "xork");
    assert_eq!(state.connections.open_project, Some(0));

    // Deleting the open project drops its connections and stays on the tree.
    update(&mut state, Action::TreeDelete);
    let effects = update(&mut state, Action::ConfirmDeleteProject);
    assert!(matches!(effects.first(), Some(Effect::SaveConfig { .. })));
    assert_eq!(state.screen, Screen::Connections);
    assert_eq!(state.connections.open_project, None);
    assert!(state.connections.projects.is_empty());
    assert!(state.connections.items.is_empty());
}

#[test]
fn tree_toggle_collapses_and_hides_connections() {
    let mut state = test_state();
    let conn = |name: &str| ConnectionConfig {
        name: name.into(),
        default_mode: None,
        locked_mode: None,
        database: DatabaseConfig::Postgres(PgParams {
            host: "localhost".into(),
            port: 5432,
            db_name: "moedb".into(),
            username: "neko".into(),
            password: String::new(),
        }),
    };
    state.connections.projects.push(crate::config::Project {
        name: "work".into(),
        connections: vec![conn("a")],
    });
    state.connections.projects.push(crate::config::Project {
        name: "home".into(),
        connections: vec![conn("b")],
    });
    state.connections.clamp_tree();

    // Default: both projects expanded → 2 project rows + 2 connection rows.
    assert_eq!(state.connections.visible_rows().len(), 4);
    assert_eq!(state.connections.open_project, Some(0));

    // Step onto project 0's connection row, then fold its parent project.
    update(&mut state, Action::TreeMove(1));
    assert_eq!(
        state.connections.selected_row(),
        Some(crate::state::connections::TreeRow::Conn {
            project: 0,
            conn: 0
        })
    );
    update(&mut state, Action::TreeToggle);
    assert!(!state.connections.expanded[0]);
    assert_eq!(state.connections.visible_rows().len(), 3);

    // Moving down now crosses into project 1; the CRUD target follows.
    update(&mut state, Action::TreeMove(1));
    assert_eq!(state.connections.open_project, Some(1));
    assert_eq!(state.connections.items.len(), 1);

    // Jump to the top and re-expand project 0.
    update(&mut state, Action::TreeJumpTop);
    update(&mut state, Action::TreeToggle);
    assert_eq!(state.connections.visible_rows().len(), 4);
}

#[test]
fn legacy_config_migrates_to_default_project() {
    let mut cfg = Config::default();
    cfg.connections.push(ConnectionConfig {
        name: "old".into(),
        default_mode: None,
        locked_mode: None,
        database: DatabaseConfig::Postgres(PgParams {
            host: "localhost".into(),
            port: 5432,
            db_name: "db".into(),
            username: "u".into(),
            password: String::new(),
        }),
    });
    cfg.migrate_legacy();
    assert_eq!(cfg.projects.len(), 1);
    assert_eq!(cfg.projects[0].name, "Default");
    assert_eq!(cfg.projects[0].connections.len(), 1);
    assert!(cfg.connections.is_empty());
}

#[test]
fn save_round_trip_keeps_projects_and_drops_legacy() {
    let mut cfg = crate::config::Config::default();
    cfg.projects.push(crate::config::Project {
        name: "Default".into(),
        connections: vec![ConnectionConfig {
            name: "old".into(),
            default_mode: None,
            locked_mode: None,
            database: DatabaseConfig::Postgres(PgParams {
                host: "localhost".into(),
                port: 5432,
                db_name: "db".into(),
                username: "u".into(),
                password: String::new(),
            }),
        }],
    });
    let dir = std::env::temp_dir().join(format!("moedb-cfg-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    crate::config::save(&cfg, &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        !text.contains("[[connections]]"),
        "legacy field must not be written"
    );
    let reloaded = crate::config::load(&path).unwrap();
    assert_eq!(reloaded.projects.len(), 1);
    assert_eq!(reloaded.projects[0].connections.len(), 1);
    assert!(reloaded.connections.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn insert_row_submit_builds_dialect_aware_insert() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::POSTGRES);
    update(&mut state, Action::NewQueryTab);
    let _ = update(&mut state, Action::SetMode(crate::mode::DbMode::ReadWrite));
    let _ = update(&mut state, Action::ConfirmModeSwitch);
    let tab_id = state.workspace.as_ref().unwrap().active().unwrap().id;
    state
        .workspace
        .as_mut()
        .unwrap()
        .active_mut()
        .unwrap()
        .preview_path = Some(vec!["public".into(), "users".into()]);

    state.dialog = Some(Dialog::InsertRow {
        tab_id,
        path: vec!["public".into(), "users".into()],
        fields: vec![
            InsertField {
                name: "id".into(),
                col_type: "int4".into(),
                input: "42".into(),
                null: false,
            },
            InsertField {
                name: "name".into(),
                col_type: "text".into(),
                input: "o'brien".into(),
                null: false,
            },
            // Empty & non-NULL → omitted so the server DEFAULT applies.
            InsertField {
                name: "note".into(),
                col_type: "text".into(),
                input: String::new(),
                null: false,
            },
            // Explicit NULL wins over any typed input.
            InsertField {
                name: "secret".into(),
                col_type: "text".into(),
                input: "ignored".into(),
                null: true,
            },
        ],
        active: 0,
    });
    let effects = update(&mut state, Action::InsertRowSubmit);
    let sql = effects.iter().find_map(|e| match e {
        Effect::RunDmlAndRefresh { sql, .. } => Some(sql.clone()),
        _ => None,
    });

    assert_eq!(
        sql.as_deref(),
        Some(
            "INSERT INTO \"public\".\"users\" (\"id\", \"name\", \"secret\") VALUES (42, 'o''brien', NULL);"
        )
    );
}

#[test]
fn insert_row_submit_without_values_is_refused() {
    let mut state = test_state();
    connect_with_caps(&mut state, DbCapabilities::POSTGRES);
    update(&mut state, Action::NewQueryTab);
    let _ = update(&mut state, Action::SetMode(crate::mode::DbMode::ReadWrite));
    let _ = update(&mut state, Action::ConfirmModeSwitch);
    let tab_id = state.workspace.as_ref().unwrap().active().unwrap().id;
    state.dialog = Some(Dialog::InsertRow {
        tab_id,
        path: vec!["public".into(), "users".into()],
        fields: vec![InsertField {
            name: "name".into(),
            col_type: "text".into(),
            input: String::new(),
            null: false,
        }],
        active: 0,
    });
    let effects = update(&mut state, Action::InsertRowSubmit);
    assert!(effects.is_empty());
    assert!(notice_contains(&state, "at least one field"));
    assert!(
        !state
            .workspace
            .as_ref()
            .unwrap()
            .active()
            .unwrap()
            .viewer
            .loading,
        "a refused insert must not leave the results spinner stuck"
    );
}

#[test]
fn open_edit_cell_mysql_table_preview_opens_dialog_with_backtick_sql() {
    // Full chain the user hits: connect with MySQL caps, open a table preview
    // tab through the explorer flow, load a grid carrying the primary key,
    // then press E (OpenEditCell) on a selected row.
    let mut state = test_state();
    let mut caps = DbCapabilities::default();
    caps.inline_row_editing = true;
    caps.sql_dialect = Some(crate::database::sqlgen::SqlDialect::Mysql);
    connect_with_caps(&mut state, caps);

    let (tab_id, _) = {
        let ws = state.workspace.as_mut().unwrap();
        ws.open_table_tab("local".into(), vec!["smoke".into()], "smoke".into())
    };
    let req_id = state
        .workspace
        .as_mut()
        .unwrap()
        .tab_by_id_mut(tab_id)
        .unwrap()
        .viewer
        .begin();
    update(
        &mut state,
        Action::PreviewLoaded {
            tab_id,
            request_id: req_id,
            result: Ok(QueryResult {
                columns: vec![
                    Column {
                        name: "id".into(),
                        data_type: "long".into(),
                    },
                    Column {
                        name: "name".into(),
                        data_type: "var_string".into(),
                    },
                ],
                rows: vec![vec![Value::Integer(7), Value::String("carol".into())]],
                affected_rows: 1,
                has_more: false,
                primary_keys: vec!["id".into()],
                foreign_keys: vec![],
            }),
        },
    );

    // Select the first row and the `name` column, then E.
    update(&mut state, Action::ViewerMoveRow(1));
    update(&mut state, Action::ViewerMoveCol(1));
    let _ = update(&mut state, Action::OpenEditCell);
    let Some(Dialog::EditCell {
        sql_preview,
        pk_conditions,
        column,
        ..
    }) = &state.dialog
    else {
        panic!(
            "expected EditCell dialog, got {:?} (notice: {:?})",
            state.dialog, state.notice
        );
    };
    assert_eq!(column, "name");
    assert_eq!(pk_conditions, &[("id".to_string(), "7".to_string())][..]);
    assert!(
        sql_preview.contains("`smoke`"),
        "MySQL SQL must be backtick-quoted, got: {sql_preview}"
    );
    assert!(sql_preview.contains("UPDATE"), "got: {sql_preview}");
}
