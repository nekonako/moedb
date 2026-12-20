//! Action handlers for the connections domain, split out of the
//! `update()` dispatcher in `src/update.rs`.

use super::{db_caps, update};
/// Tear down a workspace connection: drop its tabs and caches, remove it
/// from the pool, and switch to the next open connection if any. The server
/// implicitly rolls back any open transaction when the session closes.
fn disconnect_connection(state: &mut State, conn_name: &str) -> Vec<Effect> {
    let Some(ws) = &mut state.workspace else {
        state.screen = Screen::Connections;
        return vec![];
    };
    ws.tabs.retain(|t| t.connection_name != conn_name);
    ws.open_connections.retain(|n| n != conn_name);
    ws.explorer_cache.remove(conn_name);
    ws.schema_caches.remove(conn_name);
    ws.caps.remove(conn_name);
    if ws.active_tab >= ws.tabs.len() && ws.active_tab > 0 {
        ws.active_tab = ws.tabs.len() - 1;
    }

    let mut effects = vec![Effect::Disconnect {
        name: conn_name.to_string(),
    }];
    if let Some(next_conn) = ws.open_connections.first().cloned() {
        ws.connection_name = next_conn.clone();
        // Restore the connection's cached explorer tree when available;
        // otherwise start fresh and fetch the root.
        let cached = ws.explorer_cache.remove(&next_conn);
        let needs_root = match cached {
            Some(explorer) => {
                ws.explorer = explorer;
                // A root that never reached `Loaded` (e.g. its fetch
                // was dropped by the connection switch) must refetch.
                ws.explorer.root.load_state != LoadState::Loaded
            }
            None => {
                ws.explorer = crate::state::ExplorerState::new(next_conn.clone());
                ws.explorer.root.load_state = LoadState::Loading;
                true
            }
        };
        if needs_root {
            effects.push(Effect::LoadChildren {
                connection_name: next_conn,
                path: vec![],
                name_path: vec![],
            });
        }
        state.set_notice(NoticeKind::Info, format!("Disconnected from {conn_name}"));
    } else {
        state.workspace = None;
        state.screen = Screen::Connections;
        state.focus = Focus::Explorer;
        state.dialog = None;
        state.set_notice(NoticeKind::Info, format!("Disconnected from {conn_name}"));
    }
    effects
}

/// Set the workspace mode for a connection and queue the server-side
/// read-only guard transition when applicable.
fn apply_mode(
    state: &mut State,
    conn: &str,
    current: crate::mode::DbMode,
    target: crate::mode::DbMode,
    server_read_only: bool,
) -> Vec<Effect> {
    let mut effects: Vec<Effect> = Vec::new();
    if let Some(ws) = state.workspace.as_mut() {
        ws.set_mode(conn, target);
    }
    // Server-side read-only guard transitions (PostgreSQL; skipped for drivers
    // without server enforcement — the app-level guard still applies there).
    let guard = match (current, target) {
        (crate::mode::DbMode::ReadOnly, t) if t != crate::mode::DbMode::ReadOnly => Some(false),
        (c, crate::mode::DbMode::ReadOnly) if c != crate::mode::DbMode::ReadOnly => Some(true),
        _ => None,
    };
    if let (Some(read_only), true) = (guard, server_read_only) {
        effects.push(Effect::SetServerReadOnly {
            connection_name: conn.to_string(),
            read_only,
        });
    }
    effects
}

/// Short status notice for the newly selected mode.
fn mode_notice(target: crate::mode::DbMode) -> &'static str {
    match target {
        crate::mode::DbMode::ReadOnly => "Read-Only mode — write statements are blocked",
        crate::mode::DbMode::ReadWrite => {
            "Read-Write mode — writes run in automatic transactions"
        }
    }
}

use crate::action::Action;
use crate::effect::Effect;
use crate::state::connections::ConnectionFormState;
use crate::state::explorer::LoadState;
use crate::state::{Dialog, Focus, NoticeKind, Screen, State, WorkspaceState};

pub(super) fn handle(state: &mut State, action: Action) -> Option<Vec<Effect>> {
    match action {
        Action::Disconnect => Some({
            let Some(ws) = &state.workspace else {
                state.screen = Screen::Connections;
                return Some(vec![]);
            };
            let conn_name = ws.active_connection().to_string();
            disconnect_connection(state, &conn_name)
        }),
        // ── Mode control ────────────────────────────
        Action::SetMode(target) => Some({
            let Some(ws) = &state.workspace else {
                return Some(vec![]);
            };
            let conn = ws.active_connection().to_string();
            let current = ws.mode_for(&conn);
            if current == target {
                state.set_notice(
                    NoticeKind::Info,
                    format!("Already in {} mode", current.long_label()),
                );
                return Some(vec![]);
            }
            let caps = db_caps(state, &conn);
            // Config-pinned mode: the UI refuses any switch away from it.
            let locked = state
                .connections
                .items
                .iter()
                .find(|c| c.name == conn)
                .and_then(|c| c.locked_mode);
            if locked == Some(current) {
                state.set_notice(
                    NoticeKind::Error,
                    format!("Mode is locked to {} by config", current.long_label()),
                );
                return Some(vec![]);
            }
            // Replica: the server rejects writes, so stay read-only.
            if target != crate::mode::DbMode::ReadOnly && caps.replica {
                state.set_notice(
                    NoticeKind::Error,
                    "Connected to a replica — the server rejects writes (read-only)",
                );
                return Some(vec![]);
            }
            // Escalation to read-write always requires explicit confirmation.
            if current == crate::mode::DbMode::ReadOnly && target == crate::mode::DbMode::ReadWrite
            {
                state.dialog = Some(Dialog::ModeSwitchConfirm { target });
                return Some(vec![]);
            }
            let effects = apply_mode(state, &conn, current, target, caps.server_read_only);
            state.set_notice(NoticeKind::Info, mode_notice(target));
            if target == crate::mode::DbMode::ReadOnly && !caps.server_read_only {
                state.set_notice(
                    NoticeKind::Info,
                    "Note: this driver has no server-side read-only enforcement — app-level guard only",
                );
            }
            effects
        }),
        Action::ConfirmModeSwitch => Some({
            let Some(Dialog::ModeSwitchConfirm { target }) = state.dialog.take() else {
                return Some(vec![]);
            };
            let Some(ws) = &state.workspace else {
                return Some(vec![]);
            };
            let conn = ws.active_connection().to_string();
            let current = ws.mode_for(&conn);
            let caps = db_caps(state, &conn);
            let effects = apply_mode(state, &conn, current, target, caps.server_read_only);
            state.set_notice(NoticeKind::Info, mode_notice(target));
            effects
        }),
        // ── Connections & CRUD Dialogs ──────────────────────
        Action::ConnectionMove(d) => Some({
            state.connections.move_selection(d);
            vec![]
        }),
        Action::ConnectionJumpTop => Some({
            state.connections.selected = 0;
            vec![]
        }),
        Action::ConnectionJumpBottom => Some({
            if !state.connections.items.is_empty() {
                state.connections.selected = state.connections.items.len() - 1;
            }
            vec![]
        }),
        Action::ConnectSelected => Some({
            let idx = state.connections.selected;
            update(state, Action::ConnectIndex(idx))
        }),
        Action::ConnectIndex(idx) => Some({
            if state.connections.connecting.is_some() {
                return Some(vec![]);
            }
            let Some(cfg) = state.connections.items.get(idx).cloned() else {
                return Some(vec![]);
            };
            // Already open in this workspace? Switch locally — no reconnect.
            if state
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.open_connections.contains(&cfg.name))
            {
                state.screen = Screen::Workspace;
                return Some(update(state, Action::SwitchConnection { name: cfg.name }));
            }
            state.connections.selected = idx;
            state.connections.connecting = Some(cfg.name.clone());
            state.set_notice(NoticeKind::Info, format!("Connecting to {}…", cfg.name));
            vec![Effect::Connect {
                name: cfg.name,
                config: cfg.database,
            }]
        }),
        Action::Connected {
            name,
            language,
            caps,
        } => Some({
            state.connections.connecting = None;
            state.screen = Screen::Workspace;
            state.focus = Focus::Explorer;
            state.dialog = None;

            // Re-connecting keeps the cached explorer tree and schema cache of
            // the connection, so the root is only re-fetched when unknown.
            let mut needs_root = false;
            let mut reconnected = false;
            if let Some(ws) = &mut state.workspace {
                reconnected = ws.connection_name == name;
                ws.add_or_focus_connection(name.clone(), language, caps);
                // Only a freshly swapped-in explorer needs its root fetched;
                // an already-live one keeps its in-flight fetch.
                if !reconnected && ws.explorer.root.load_state != LoadState::Loaded {
                    ws.explorer.root.load_state = LoadState::Loading;
                    needs_root = true;
                }
            } else {
                let mut ws = WorkspaceState::new(name.clone(), language);
                ws.caps.insert(name.clone(), caps);
                ws.explorer.root.load_state = LoadState::Loading;
                state.workspace = Some(ws);
                needs_root = true;
            }

            state.set_notice(
                NoticeKind::Success,
                if reconnected {
                    format!("Reconnected to {name}")
                } else {
                    format!("Connected to {name}")
                },
            );
            if needs_root {
                vec![Effect::LoadChildren {
                    connection_name: name,
                    path: vec![],
                    name_path: vec![],
                }]
            } else {
                vec![]
            }
        }),
        Action::ConnectFailed { name, error } => Some({
            state.connections.connecting = None;
            state.set_notice(
                NoticeKind::Error,
                format!("Connect '{name}' failed: {error}"),
            );
            vec![]
        }),
        Action::SwitchConnection { name } => Some({
            let Some(ws) = state.workspace.as_mut() else {
                return Some(vec![]);
            };
            if !ws.switch_connection(&name) {
                return Some(vec![]);
            }
            let needs_root = ws.explorer.root.load_state != LoadState::Loaded;
            if needs_root {
                ws.explorer.root.load_state = LoadState::Loading;
            }
            state.dialog = None;
            state.focus = Focus::Explorer;
            state.set_notice(NoticeKind::Info, format!("Switched to {name}"));
            if needs_root {
                vec![Effect::LoadChildren {
                    connection_name: name,
                    path: vec![],
                    name_path: vec![],
                }]
            } else {
                vec![]
            }
        }),
        Action::CycleConnection(delta) => Some({
            let Some(ws) = &state.workspace else {
                return Some(vec![]);
            };
            let count = ws.open_connections.len();
            if count < 2 {
                return Some(vec![]);
            }
            let current = ws
                .open_connections
                .iter()
                .position(|c| *c == ws.connection_name)
                .unwrap_or(0);
            let next = ws.open_connections
                [(current as isize + delta).rem_euclid(count as isize) as usize]
                .clone();
            update(state, Action::SwitchConnection { name: next })
        }),
        Action::OpenNewConnection => Some({
            state.dialog = Some(Dialog::ConnectionForm(ConnectionFormState::new_postgres()));
            vec![]
        }),
        Action::OpenEditConnection => Some({
            let idx = state.connections.selected;
            if let Some(cfg) = state.connections.items.get(idx) {
                state.dialog = Some(Dialog::ConnectionForm(ConnectionFormState::edit(idx, cfg)));
            }
            vec![]
        }),
        Action::OpenDeleteConnection => Some({
            let idx = state.connections.selected;
            if let Some(cfg) = state.connections.items.get(idx) {
                state.dialog = Some(Dialog::DeleteConfirm {
                    name: cfg.name.clone(),
                    index: idx,
                });
            }
            vec![]
        }),
        Action::ConfirmDeleteConnection => Some({
            let Some(Dialog::DeleteConfirm { name, index }) = state.dialog.take() else {
                return Some(vec![]);
            };
            let mut next_cfg = state.connections.to_config();
            if index < next_cfg.connections.len() {
                next_cfg.connections.remove(index);
                return Some(vec![Effect::SaveConfig {
                    config: next_cfg,
                    path: state.config_path.clone(),
                    message: format!("Deleted connection '{name}'"),
                }]);
            }
            vec![]
        }),
        Action::FormFieldMove(d) => Some({
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.move_field(d);
            }
            vec![]
        }),
        Action::FormCycleDriver(delta) => Some({
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.cycle_driver(delta);
            }
            vec![]
        }),
        Action::FormChar(c) => Some({
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.insert_char(c);
            }
            vec![]
        }),
        Action::FormBackspace => Some({
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.backspace();
            }
            vec![]
        }),
        Action::FormClearField => Some({
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.clear_field();
            }
            vec![]
        }),
        Action::FormSubmit => Some({
            let Some(Dialog::ConnectionForm(form)) = &mut state.dialog else {
                return Some(vec![]);
            };
            match form.build() {
                Ok(cfg) => {
                    let editing_index = form.editing_index;
                    let name = cfg.name.clone();
                    let mut next_cfg = state.connections.to_config();
                    match editing_index {
                        Some(i) if i < next_cfg.connections.len() => {
                            next_cfg.connections[i] = cfg;
                        }
                        _ => next_cfg.connections.push(cfg),
                    }
                    let target_idx = editing_index.unwrap_or(next_cfg.connections.len() - 1);
                    state
                        .connections
                        .upsert(editing_index, next_cfg.connections[target_idx].clone());
                    state.dialog = None;
                    let msg = if editing_index.is_some() {
                        format!("Updated connection '{name}'")
                    } else {
                        format!("Added connection '{name}'")
                    };
                    vec![Effect::SaveConfig {
                        config: next_cfg,
                        path: state.config_path.clone(),
                        message: msg,
                    }]
                }
                Err(err) => {
                    form.error = Some(err);
                    vec![]
                }
            }
        }),
        Action::OpenUrlImport => Some({
            state.dialog = Some(Dialog::UrlImportPrompt {
                url: String::new(),
                error: None,
            });
            vec![]
        }),
        Action::UrlImportChar(c) => Some({
            if let Some(Dialog::UrlImportPrompt { url, error }) = &mut state.dialog {
                url.push(c);
                *error = None;
            }
            vec![]
        }),
        Action::UrlImportBackspace => Some({
            if let Some(Dialog::UrlImportPrompt { url, error }) = &mut state.dialog {
                url.pop();
                *error = None;
            }
            vec![]
        }),
        Action::UrlImportSubmit => Some({
            let raw = match &state.dialog {
                Some(Dialog::UrlImportPrompt { url, .. }) => url.clone(),
                _ => return Some(vec![]),
            };
            let mut form = ConnectionFormState::new_postgres();
            match form.apply_url(&raw) {
                Ok(()) => {
                    state.dialog = Some(Dialog::ConnectionForm(form));
                    state.set_notice(NoticeKind::Success, "Parsed PostgreSQL URL");
                }
                Err(err) => {
                    if let Some(Dialog::UrlImportPrompt { error, .. }) = &mut state.dialog {
                        *error = Some(err);
                    }
                }
            }
            vec![]
        }),
        Action::ConfigSaved { items, message } => Some({
            state.connections.items = items;
            if state.connections.items.is_empty() {
                state.connections.selected = 0;
            } else if state.connections.selected >= state.connections.items.len() {
                state.connections.selected = state.connections.items.len() - 1;
            }
            state.set_notice(NoticeKind::Success, message);
            vec![]
        }),
        Action::ConfigSaveFailed { error } => Some({
            state.set_notice(NoticeKind::Error, format!("Save config failed: {error}"));
            vec![]
        }),
        _ => None,
    }
}
