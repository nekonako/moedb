use std::path::PathBuf;
use std::time::Duration;

use crate::action::{Action, SplitDrag};
use crate::completion;
use crate::database::adapters::postgres::{
    projection::{build_delete_sql, build_update_sql, format_cell_sql, quote_ident},
    sql_split::statement_at_offset,
};
use crate::database::{DbCapabilities, NodeKind, ResultView, sql_safety};
use crate::effect::Effect;
use crate::state::connections::ConnectionFormState;
use crate::state::explorer::{LoadState, TreeNode};
use crate::state::workspace::{EDITOR_PCT_RANGE, EXPLORER_PCT_RANGE};
use crate::state::{
    Dialog, Focus, NoticeKind, PaletteItem, PaletteState, PaletteTarget, QueryStatus, Screen,
    State, TabKind, WorkspaceState,
};
use crate::storage::SavedQuery;

/// Feature flags of a connection known to the workspace. Unknown connections
/// degrade to the all-false default, so SQL-specific workflows stay gated.
fn db_caps(state: &State, conn: &str) -> DbCapabilities {
    state
        .workspace
        .as_ref()
        .map(|ws| ws.caps_for(conn))
        .unwrap_or_default()
}

/// Clamp a signed percent value into a splitter's allowed range.
fn clamp_pct(value: i64, range: (u8, u8)) -> u8 {
    value.clamp(i64::from(range.0), i64::from(range.1)) as u8
}

pub fn update(state: &mut State, action: Action) -> Vec<Effect> {
    if !matches!(
        action,
        Action::SetPendingG | Action::ClearPendingG | Action::Tick
    ) {
        state.pending_g = false;
    }

    match action {
        Action::Quit => {
            state.app_state = crate::state::AppState::Quit;
            vec![]
        }

        Action::Tick => {
            state.spinner_tick = state.spinner_tick.wrapping_add(1);
            if let Some(notice) = &mut state.notice {
                if notice.ttl_ticks <= 1 {
                    state.notice = None;
                } else {
                    notice.ttl_ticks -= 1;
                }
            }
            vec![]
        }

        Action::ClearNotice => {
            state.notice = None;
            vec![]
        }

        Action::SetPendingG => {
            state.pending_g = true;
            vec![]
        }

        Action::ClearPendingG => {
            state.pending_g = false;
            vec![]
        }

        Action::ToggleHelp => {
            if matches!(state.dialog, Some(Dialog::Help)) {
                state.dialog = None;
            } else {
                state.dialog = Some(Dialog::Help);
            }
            vec![]
        }

        Action::CloseDialog => {
            state.dialog = None;
            vec![]
        }

        // ── Command Palette ─────────────────────────────────
        Action::OpenCommandPalette => {
            let items = build_palette_items(state);
            state.dialog = Some(Dialog::CommandPalette(PaletteState::new(items)));
            vec![]
        }

        Action::PaletteChar(c) => {
            if let Some(Dialog::CommandPalette(pal)) = &mut state.dialog {
                pal.query.push(c);
                pal.clamp_selection();
            }
            vec![]
        }

        Action::PaletteBackspace => {
            if let Some(Dialog::CommandPalette(pal)) = &mut state.dialog {
                pal.query.pop();
                pal.clamp_selection();
            }
            vec![]
        }

        Action::PaletteMove(d) => {
            if let Some(Dialog::CommandPalette(pal)) = &mut state.dialog {
                pal.move_selection(d);
            }
            vec![]
        }

        Action::PaletteSubmit => {
            let target = match &state.dialog {
                Some(Dialog::CommandPalette(pal)) => pal.selected_item().map(|i| i.target.clone()),
                _ => None,
            };
            state.dialog = None;
            let Some(target) = target else {
                return vec![];
            };
            execute_palette_target(state, target)
        }

        // ── Layout & Focus ──────────────────────────────────
        Action::FocusSet(focus) => {
            if focus == Focus::Explorer
                && let Some(ws) = &mut state.workspace
            {
                ws.show_explorer = true;
            }
            state.focus = focus;
            vec![]
        }

        Action::FocusNext => {
            let ws_has_editor = state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .map(|t| t.kind == TabKind::Query)
                .unwrap_or(false);
            let show_explorer = state
                .workspace
                .as_ref()
                .map(|w| w.show_explorer)
                .unwrap_or(true);

            state.focus = match state.focus {
                Focus::Explorer => {
                    if ws_has_editor {
                        Focus::Editor
                    } else {
                        Focus::Results
                    }
                }
                Focus::Editor => Focus::Results,
                Focus::Results => {
                    if show_explorer {
                        Focus::Explorer
                    } else if ws_has_editor {
                        Focus::Editor
                    } else {
                        Focus::Results
                    }
                }
            };
            vec![]
        }

        Action::FocusPrev => {
            let ws_has_editor = state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .map(|t| t.kind == TabKind::Query)
                .unwrap_or(false);
            let show_explorer = state
                .workspace
                .as_ref()
                .map(|w| w.show_explorer)
                .unwrap_or(true);

            state.focus = match state.focus {
                Focus::Explorer => Focus::Results,
                Focus::Editor => {
                    if show_explorer {
                        Focus::Explorer
                    } else {
                        Focus::Results
                    }
                }
                Focus::Results => {
                    if ws_has_editor {
                        Focus::Editor
                    } else if show_explorer {
                        Focus::Explorer
                    } else {
                        Focus::Results
                    }
                }
            };
            vec![]
        }

        Action::ToggleSidebar => {
            if let Some(ws) = &mut state.workspace {
                ws.show_explorer = !ws.show_explorer;
                if !ws.show_explorer && state.focus == Focus::Explorer {
                    state.focus = if ws.active().map(|t| t.kind) == Some(TabKind::Query) {
                        Focus::Editor
                    } else {
                        Focus::Results
                    };
                }
                ws.zoomed = false;
            }
            vec![]
        }

        Action::ToggleZoom => {
            if let Some(ws) = &mut state.workspace {
                ws.zoomed = !ws.zoomed;
            }
            vec![]
        }

        Action::ResizeExplorer(delta) => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer_pct = clamp_pct(i64::from(ws.explorer_pct) + delta as i64, EXPLORER_PCT_RANGE);
            }
            vec![]
        }

        Action::ResizeEditor(delta) => {
            if let Some(ws) = &mut state.workspace {
                ws.editor_pct = clamp_pct(i64::from(ws.editor_pct) + delta as i64, EDITOR_PCT_RANGE);
            }
            vec![]
        }

        Action::BeginSplitDrag(target) => {
            state.drag_split = Some(target);
            vec![]
        }

        Action::SplitDragMove(pct) => match state.drag_split {
            Some(SplitDrag::ExplorerWidth) => {
                if let Some(ws) = &mut state.workspace {
                    ws.explorer_pct = clamp_pct(i64::from(pct), EXPLORER_PCT_RANGE);
                }
                vec![]
            }
            Some(SplitDrag::EditorHeight) => {
                if let Some(ws) = &mut state.workspace {
                    ws.editor_pct = clamp_pct(i64::from(pct), EDITOR_PCT_RANGE);
                }
                vec![]
            }
            None => vec![],
        },

        Action::EndSplitDrag => {
            state.drag_split = None;
            vec![]
        }

        Action::OpenConnectionsScreen => {
            state.screen = Screen::Connections;
            state.dialog = None;
            vec![]
        }

        Action::Disconnect => {
            let Some(ws) = &mut state.workspace else {
                state.screen = Screen::Connections;
                return vec![];
            };
            let conn_name = ws.active_connection().to_string();
            ws.tabs.retain(|t| t.connection_name != conn_name);
            ws.open_connections.retain(|n| n != &conn_name);
            ws.tx_states.remove(&conn_name);
            ws.explorer_cache.remove(&conn_name);
            ws.schema_caches.remove(&conn_name);
            ws.caps.remove(&conn_name);
            if ws.active_tab >= ws.tabs.len() && ws.active_tab > 0 {
                ws.active_tab = ws.tabs.len() - 1;
            }

            let mut effects = vec![Effect::Disconnect {
                name: conn_name.clone(),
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

        // ── Transaction Control ─────────────────────────────
        Action::ToggleTransaction => {
            let Some(ws) = &state.workspace else {
                return vec![];
            };
            let conn = ws.active_connection().to_string();
            if !db_caps(state, &conn).transactions {
                state.set_notice(
                    NoticeKind::Info,
                    "Transaction mode is not supported by this connection",
                );
                return vec![];
            }
            let active = ws.in_transaction(&conn);
            let (sql, target_active, msg) = if active {
                ("COMMIT;", false, "Committing transaction…")
            } else {
                ("BEGIN;", true, "Starting transaction…")
            };
            state.set_notice(NoticeKind::Info, msg);
            vec![Effect::ToggleTransaction {
                connection_name: conn,
                sql,
                target_active,
            }]
        }

        Action::TransactionChanged {
            connection_name,
            active,
            result,
        } => {
            match result {
                Ok(msg) => {
                    if let Some(ws) = &mut state.workspace {
                        ws.set_transaction(&connection_name, active);
                    }
                    state.set_notice(NoticeKind::Success, format!("[{connection_name}] {msg}"));
                }
                Err(e) => {
                    state.set_notice(NoticeKind::Error, format!("Transaction failed: {e}"));
                }
            }
            vec![]
        }

        // ── Connections & CRUD Dialogs ──────────────────────
        Action::ConnectionMove(d) => {
            state.connections.move_selection(d);
            vec![]
        }

        Action::ConnectionJumpTop => {
            state.connections.selected = 0;
            vec![]
        }

        Action::ConnectionJumpBottom => {
            if !state.connections.items.is_empty() {
                state.connections.selected = state.connections.items.len() - 1;
            }
            vec![]
        }

        Action::ConnectSelected => {
            let idx = state.connections.selected;
            update(state, Action::ConnectIndex(idx))
        }

        Action::ConnectIndex(idx) => {
            if state.connections.connecting.is_some() {
                return vec![];
            }
            let Some(cfg) = state.connections.items.get(idx).cloned() else {
                return vec![];
            };
            // Already open in this workspace? Switch locally — no reconnect.
            if state
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.open_connections.contains(&cfg.name))
            {
                state.screen = Screen::Workspace;
                return update(state, Action::SwitchConnection { name: cfg.name });
            }
            state.connections.selected = idx;
            state.connections.connecting = Some(cfg.name.clone());
            state.set_notice(NoticeKind::Info, format!("Connecting to {}…", cfg.name));
            vec![Effect::Connect {
                name: cfg.name,
                config: cfg.database,
            }]
        }

        Action::Connected { name, language, caps } => {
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
        }

        Action::ConnectFailed { name, error } => {
            state.connections.connecting = None;
            state.set_notice(NoticeKind::Error, format!("Connect '{name}' failed: {error}"));
            vec![]
        }

        Action::SwitchConnection { name } => {
            let Some(ws) = state.workspace.as_mut() else {
                return vec![];
            };
            if !ws.switch_connection(&name) {
                return vec![];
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
        }

        Action::CycleConnection(delta) => {
            let Some(ws) = &state.workspace else {
                return vec![];
            };
            let count = ws.open_connections.len();
            if count < 2 {
                return vec![];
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
        }

        Action::OpenNewConnection => {
            state.dialog = Some(Dialog::ConnectionForm(ConnectionFormState::new_postgres()));
            vec![]
        }

        Action::OpenEditConnection => {
            let idx = state.connections.selected;
            if let Some(cfg) = state.connections.items.get(idx) {
                state.dialog = Some(Dialog::ConnectionForm(ConnectionFormState::edit(
                    idx, cfg,
                )));
            }
            vec![]
        }

        Action::OpenDeleteConnection => {
            let idx = state.connections.selected;
            if let Some(cfg) = state.connections.items.get(idx) {
                state.dialog = Some(Dialog::DeleteConfirm {
                    name: cfg.name.clone(),
                    index: idx,
                });
            }
            vec![]
        }

        Action::ConfirmDeleteConnection => {
            let Some(Dialog::DeleteConfirm { name, index }) = state.dialog.take() else {
                return vec![];
            };
            let mut next_cfg = state.connections.to_config();
            if index < next_cfg.connections.len() {
                next_cfg.connections.remove(index);
                return vec![Effect::SaveConfig {
                    config: next_cfg,
                    path: state.config_path.clone(),
                    message: format!("Deleted connection '{name}'"),
                }];
            }
            vec![]
        }

        Action::FormFieldMove(d) => {
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.move_field(d);
            }
            vec![]
        }

        Action::FormCycleDriver(delta) => {
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.cycle_driver(delta);
            }
            vec![]
        }

        Action::FormChar(c) => {
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.insert_char(c);
            }
            vec![]
        }

        Action::FormBackspace => {
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.backspace();
            }
            vec![]
        }

        Action::FormClearField => {
            if let Some(Dialog::ConnectionForm(form)) = &mut state.dialog {
                form.clear_field();
            }
            vec![]
        }

        Action::FormSubmit => {
            let Some(Dialog::ConnectionForm(form)) = &mut state.dialog else {
                return vec![];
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
        }

        Action::OpenUrlImport => {
            state.dialog = Some(Dialog::UrlImportPrompt {
                url: String::new(),
                error: None,
            });
            vec![]
        }

        Action::UrlImportChar(c) => {
            if let Some(Dialog::UrlImportPrompt { url, error }) = &mut state.dialog {
                url.push(c);
                *error = None;
            }
            vec![]
        }

        Action::UrlImportBackspace => {
            if let Some(Dialog::UrlImportPrompt { url, error }) = &mut state.dialog {
                url.pop();
                *error = None;
            }
            vec![]
        }

        Action::UrlImportSubmit => {
            let raw = match &state.dialog {
                Some(Dialog::UrlImportPrompt { url, .. }) => url.clone(),
                _ => return vec![],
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
        }

        Action::ConfigSaved { items, message } => {
            state.connections.items = items;
            if state.connections.items.is_empty() {
                state.connections.selected = 0;
            } else if state.connections.selected >= state.connections.items.len() {
                state.connections.selected = state.connections.items.len() - 1;
            }
            state.set_notice(NoticeKind::Success, message);
            vec![]
        }

        Action::ConfigSaveFailed { error } => {
            state.set_notice(NoticeKind::Error, format!("Save config failed: {error}"));
            vec![]
        }

        // ── Explorer ────────────────────────────────────────
        Action::ExplorerMove(d) => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer.move_selection(d);
            }
            vec![]
        }

        Action::ExplorerJumpTop => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer.jump_top();
            }
            vec![]
        }

        Action::ExplorerJumpBottom => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer.jump_bottom();
            }
            vec![]
        }

        Action::ExplorerExpand => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let path = ws.explorer.selected.clone();
            let conn = ws.connection_name.clone();
            let Some(node) = ws.explorer.node_at_mut(&path) else {
                return vec![];
            };
            if !node.node.has_children {
                return vec![];
            }
            if node.expanded {
                if !node.children.is_empty() {
                    let mut next = path;
                    next.push(0);
                    ws.explorer.selected = next;
                }
                return vec![];
            }
            expand_node(ws, &path, &conn)
        }

        Action::ExplorerCollapse => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let path = ws.explorer.selected.clone();
            if let Some(node) = ws.explorer.node_at_mut(&path)
                && node.expanded
                && !path.is_empty()
            {
                node.expanded = false;
                return vec![];
            }
            ws.explorer.select_parent();
            vec![]
        }

        Action::ExplorerToggle => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let path = ws.explorer.selected.clone();
            let conn = ws.connection_name.clone();
            let Some(node) = ws.explorer.node_at_mut(&path) else {
                return vec![];
            };
            if !node.node.has_children {
                return vec![];
            }
            if node.expanded {
                node.expanded = false;
                vec![]
            } else {
                expand_node(ws, &path, &conn)
            }
        }

        Action::ExplorerRefresh => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let mut path = ws.explorer.selected.clone();
            let should_use_parent = ws
                .explorer
                .node_at(&path)
                .map(|n| !n.node.has_children)
                .unwrap_or(false);
            if should_use_parent {
                path.pop();
            }
            let conn = ws.connection_name.clone();
            let name_path = ws.explorer.name_path(&path);
            if let Some(node) = ws.explorer.node_at_mut(&path) {
                node.load_state = LoadState::Loading;
                node.expanded = true;
            }
            state.set_notice(NoticeKind::Info, "Refreshing schema tree…");
            vec![Effect::LoadChildren {
                connection_name: conn,
                path,
                name_path,
            }]
        }

        Action::ExplorerStartSearch => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer.searching = true;
            }
            vec![]
        }

        Action::ExplorerFinishSearch => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer.searching = false;
            }
            vec![]
        }

        Action::ExplorerSearchChar(c) => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer.search.push(c);
                ws.explorer.clamp_selection();
            }
            vec![]
        }

        Action::ExplorerSearchBackspace => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer.search.pop();
                ws.explorer.clamp_selection();
            }
            vec![]
        }

        Action::ExplorerClearSearch => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer.searching = false;
                ws.explorer.search.clear();
                ws.explorer.clamp_selection();
            }
            vec![]
        }

        Action::ExplorerDescribe => open_info(state),

        Action::ExplorerOpenSampleQuery => {
            let Some(ws) = &state.workspace else {
                return vec![];
            };
            let path = ws.explorer.selected.clone();
            let is_table = ws
                .explorer
                .node_at(&path)
                .map(|n| n.node.kind.is_previewable())
                .unwrap_or(false);
            if !is_table {
                return vec![];
            }
            let name_path = ws.explorer.name_path(&path);
            let title = format!("sql:{}", name_path.last().cloned().unwrap_or_default());
            vec![Effect::BuildSampleQuery {
                connection_name: ws.connection_name.clone(),
                name_path,
                title,
                limit: 50,
            }]
        }

        Action::SampleQueryReady {
            connection_name,
            title,
            sql,
        } => {
            if let Some(ws) = &mut state.workspace {
                ws.new_query_tab_with_sql(connection_name, title, &sql, &state.global_history);
                state.focus = Focus::Editor;
            }
            vec![]
        }

        Action::ExplorerYankName => {
            let text = state.workspace.as_ref().and_then(|ws| {
                let node = ws.explorer.node_at(&ws.explorer.selected)?;
                let names = ws.explorer.name_path(&ws.explorer.selected);
                match node.node.kind {
                    NodeKind::Table | NodeKind::View => {
                        Some(names.iter().map(|n| quote_ident(n)).collect::<Vec<_>>().join("."))
                    }
                    NodeKind::Column | NodeKind::Schema | NodeKind::Field | NodeKind::Key => {
                        Some(quote_ident(&node.node.name))
                    }
                    NodeKind::Group => Some(node.node.name.clone()),
                }
            });
            if let Some(t) = text {
                state.clipboard = Some(t.clone());
                state.set_notice(NoticeKind::Success, format!("Copied: {t}"));
                return vec![Effect::CopyToClipboard { text: t }];
            }
            vec![]
        }

        Action::ChildrenLoaded {
            connection_name,
            path,
            name_path,
            children,
        } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            if ws.connection_name != connection_name {
                return vec![];
            }
            // Keep the autocomplete schema cache in sync with every explorer load.
            ws.schema_cache.populate_from_nodes(&name_path, &children);
            let Some(node) = ws.explorer.node_at_mut(&path) else {
                return vec![];
            };
            node.children = children.into_iter().map(TreeNode::from_node).collect();
            node.load_state = LoadState::Loaded;
            node.expanded = true;
            ws.explorer.clamp_selection();
            vec![]
        }

        Action::ChildrenFailed {
            connection_name,
            path,
            error,
        } => {
            if let Some(ws) = &mut state.workspace
                && ws.connection_name == connection_name
                && let Some(node) = ws.explorer.node_at_mut(&path)
            {
                node.load_state = LoadState::Unloaded;
                node.expanded = false;
            }
            state.set_notice(NoticeKind::Error, format!("Load failed: {error}"));
            vec![]
        }

        // ── Tabs ────────────────────────────────────────────
        Action::NewQueryTab => {
            if let Some(ws) = &mut state.workspace {
                ws.new_query_tab(&state.global_history);
                state.focus = Focus::Editor;
            }
            vec![]
        }

        Action::CloseTab => {
            if let Some(ws) = &mut state.workspace {
                ws.close_tab();
                sync_focus_for_active_tab(state);
            }
            vec![]
        }

        Action::CycleTab(d) => {
            if let Some(ws) = &mut state.workspace {
                ws.cycle_tab(d);
                sync_focus_for_active_tab(state);
            }
            vec![]
        }

        Action::SwitchTab(idx) => {
            if let Some(ws) = &mut state.workspace
                && idx < ws.tabs.len()
            {
                ws.active_tab = idx;
                sync_focus_for_active_tab(state);
            }
            vec![]
        }

        // ── Saved Queries ───────────────────────────────────
        Action::OpenSaveQueryPrompt => {
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return vec![];
            };
            if tab.kind != TabKind::Query {
                state.set_notice(NoticeKind::Info, "Open a query tab to save SQL");
                return vec![];
            }
            let sql = tab.editor.text();
            if sql.trim().is_empty() {
                state.set_notice(NoticeKind::Info, "Query is empty");
                return vec![];
            }
            state.dialog = Some(Dialog::SaveQueryPrompt {
                name: tab.title.clone(),
                sql,
                error: None,
            });
            vec![]
        }

        Action::SaveQueryChar(c) => {
            if let Some(Dialog::SaveQueryPrompt { name, error, .. }) = &mut state.dialog {
                name.push(c);
                *error = None;
            }
            vec![]
        }

        Action::SaveQueryBackspace => {
            if let Some(Dialog::SaveQueryPrompt { name, error, .. }) = &mut state.dialog {
                name.pop();
                *error = None;
            }
            vec![]
        }

        Action::SaveQuerySubmit => {
            let (name, sql) = match &state.dialog {
                Some(Dialog::SaveQueryPrompt { name, sql, .. }) => (name.trim().to_string(), sql.clone()),
                _ => return vec![],
            };
            if name.is_empty() {
                if let Some(Dialog::SaveQueryPrompt { error, .. }) = &mut state.dialog {
                    *error = Some("Name is required".into());
                }
                return vec![];
            }
            if let Some(existing) = state.saved_queries.iter_mut().find(|q| q.name == name) {
                existing.sql = sql;
            } else {
                state.saved_queries.push(SavedQuery {
                    name: name.clone(),
                    sql,
                });
            }
            state.dialog = None;
            state.set_notice(NoticeKind::Success, format!("Saved query '{name}'"));
            vec![Effect::SaveQueries {
                queries: state.saved_queries.clone(),
                path: state.saved_queries_path.clone(),
            }]
        }

        // ── Editor ──────────────────────────────────────────
        Action::EditorChar(c) => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.insert_char(c);
            }
            auto_complete(state).into_iter().collect()
        }
        Action::EditorInsertTab => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.insert_str("  ");
            }
            vec![]
        }
        Action::EditorBackspace => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.backspace();
            }
            completion_on_edit(state).into_iter().collect()
        }
        Action::EditorDelete => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.delete();
            }
            completion_on_edit(state).into_iter().collect()
        }
        Action::EditorDeleteWordBack => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.delete_word_back();
            }
            vec![]
        }
        Action::EditorKillLineStart => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.kill_to_line_start();
            }
            vec![]
        }
        Action::EditorUndo | Action::EditorRedo => {
            let redo = matches!(action, Action::EditorRedo);
            let editor = state
                .workspace
                .as_mut()
                .and_then(|w| w.active_mut())
                .map(|t| &mut t.editor);
            let changed = match editor {
                Some(ed) if redo => ed.redo(),
                Some(ed) => ed.undo(),
                None => false,
            };
            if changed {
                completion_on_edit(state).into_iter().collect()
            } else {
                vec![]
            }
        }

        // ── SQL Autocomplete ──────────────────────────────────
        Action::ToggleCompletion => {
            let open = state
                .workspace
                .as_ref()
                .map(|w| w.completion.active)
                .unwrap_or(false);
            if open {
                let word = completion_word(state);
                if let Some(ws) = state.workspace.as_mut() {
                    ws.completion.active = false;
                    ws.completion.mark_dismissed(&word);
                }
                return vec![];
            }
            let fetch = recompute_completion(state);
            if let Some(ws) = state.workspace.as_mut()
                && !ws.completion.items.is_empty()
            {
                ws.completion.active = true;
                ws.completion.selected = 0;
            }
            fetch.into_iter().collect()
        }
        Action::CompletionMove(delta) => {
            if let Some(ws) = state.workspace.as_mut() {
                ws.completion.move_selection(delta);
            }
            vec![]
        }
        Action::CompletionAccept => {
            let insert = state
                .workspace
                .as_ref()
                .and_then(|ws| ws.completion.selected_item().map(|i| i.insert.clone()));
            if let Some(text) = insert {
                // Replace only the segment being completed (the part after the
                // last `.`), so `public.us` + an accepted column keeps `public.`.
                let replace_chars = completion_word(state)
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .chars()
                    .count();
                if let Some(ws) = state.workspace.as_mut() {
                    if let Some(t) = ws.active_mut() {
                        for _ in 0..replace_chars {
                            t.editor.backspace();
                        }
                        t.editor.insert_str(&text);
                    }
                    ws.completion.active = false;
                    ws.completion.items.clear();
                    ws.completion.selected = 0;
                    ws.completion.dismissed_word = None;
                }
            }
            vec![]
        }
        Action::CompletionClose => {
            let word = completion_word(state);
            if let Some(ws) = state.workspace.as_mut() {
                ws.completion.active = false;
                ws.completion.dismissed_word = Some(word);
            }
            vec![]
        }
        Action::ColumnsLoaded {
            connection_name,
            name_path,
            children,
        } => {
            let Some(ws) = state.workspace.as_mut() else {
                return vec![];
            };
            if ws.connection_name != connection_name {
                return vec![];
            }
            ws.schema_cache.populate_from_nodes(&name_path, &children);
            ws.completion.clear_fetching(&name_path);
            // Mirror columns into the explorer tree so the table expands with data.
            if name_path.len() == 2
                && children.iter().any(|c| c.kind == NodeKind::Column)
                && let Some(node) = node_by_name_path(&mut ws.explorer.root, &name_path)
            {
                node.children = children.into_iter().map(TreeNode::from_node).collect();
                node.load_state = LoadState::Loaded;
            }
            if ws.completion.active {
                return recompute_completion(state).into_iter().collect();
            }
            vec![]
        }
        Action::SchemaLoadFailed { connection_name, name_path, error } => {
            if let Some(ws) = state.workspace.as_mut()
                && ws.connection_name == connection_name
            {
                ws.completion.clear_fetching(&name_path);
                state.set_notice(NoticeKind::Error, format!("completion fetch failed: {error}"));
            }
            vec![]
        }
        Action::EditorNewline => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.insert_newline();
            }
            vec![]
        }
        Action::EditorMoveUp => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_up();
            }
            vec![]
        }
        Action::EditorMoveDown => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_down();
            }
            vec![]
        }
        Action::EditorMoveLeft => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_left();
            }
            vec![]
        }
        Action::EditorMoveRight => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_right();
            }
            vec![]
        }
        Action::EditorMoveHome => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_home();
            }
            vec![]
        }
        Action::EditorMoveEnd => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_end();
            }
            vec![]
        }
        Action::EditorMoveWordLeft => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_word_left();
            }
            vec![]
        }
        Action::EditorMoveWordRight => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_word_right();
            }
            vec![]
        }
        Action::EditorPaste => {
            if let Some(clip) = state.clipboard.clone()
                && let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut())
            {
                t.editor.insert_str(&clip);
            }
            vec![]
        }
        Action::EditorHistoryPrev => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.history_prev();
            }
            vec![]
        }
        Action::EditorHistoryNext => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.history_next();
            }
            vec![]
        }

        Action::ExecuteQuery { run_all } => {
            let (conn, tab_id, full_sql, sql_to_run, label) = {
                let Some(ws) = &state.workspace else {
                    return vec![];
                };
                let Some(tab) = ws.active() else {
                    return vec![];
                };
                if tab.kind != TabKind::Query {
                    return vec![];
                }
                if run_all && !db_caps(state, &tab.connection_name).multi_statement {
                    state.set_notice(
                        NoticeKind::Info,
                        "Run-all scripts require multi-statement support on this connection",
                    );
                    return vec![];
                }
                let full_sql = tab.editor.text();
                if full_sql.trim().is_empty() {
                    return vec![];
                }
                let (sql_to_run, label) = if run_all {
                    (full_sql.clone(), "Running script…".to_string())
                } else {
                    let offset = tab.editor.cursor_byte_offset();
                    match statement_at_offset(&full_sql, offset) {
                        Some((idx, total, stmt)) if total > 1 => (
                            stmt.to_string(),
                            format!("Running statement {idx}/{total}…"),
                        ),
                        Some((_, _, stmt)) => (stmt.to_string(), "Running query…".to_string()),
                        None => (full_sql.clone(), "Running query…".to_string()),
                    }
                };
                (
                    tab.connection_name.clone(),
                    tab.id,
                    full_sql,
                    sql_to_run,
                    label,
                )
            };

            state.record_global_history(&full_sql);
            let req_id = {
                let ws = state.workspace.as_mut().unwrap();
                let tab = ws.tab_by_id_mut(tab_id).unwrap();
                tab.editor.push_history(&full_sql);
                tab.execution.begin()
            };

            // Safety guard for destructive statements (SQL dialects only).
            if db_caps(state, &conn).sql_guards
                && let Some(reason) = sql_safety::classify_destructive(&sql_to_run)
            {
                state.dialog = Some(Dialog::ConfirmDestructiveSql {
                    tab_id,
                    connection_name: conn,
                    sql: sql_to_run,
                    reason: reason.to_string(),
                });
                // Undo Executing indicator until confirmed.
                if let Some(tab) = state.workspace.as_mut().and_then(|w| w.tab_by_id_mut(tab_id)) {
                    tab.execution.status = QueryStatus::Idle;
                }
                return vec![Effect::SaveHistory {
                    entries: state.global_history.clone(),
                    path: state.history_path.clone(),
                }];
            }

            if let Some(tab) = state.workspace.as_mut().and_then(|w| w.tab_by_id_mut(tab_id)) {
                tab.viewer.begin();
            }
            state.set_notice(NoticeKind::Info, label);
            vec![
                Effect::SaveHistory {
                    entries: state.global_history.clone(),
                    path: state.history_path.clone(),
                },
                Effect::RunQuery {
                    connection_name: conn,
                    tab_id,
                    request_id: req_id,
                    sql: sql_to_run,
                },
            ]
        }

        Action::ConfirmDestructiveSql => {
            let Some(Dialog::ConfirmDestructiveSql {
                tab_id,
                connection_name,
                sql,
                ..
            }) = state.dialog.take()
            else {
                return vec![];
            };
            let req_id = if let Some(tab) =
                state.workspace.as_mut().and_then(|w| w.tab_by_id_mut(tab_id))
            {
                let id = tab.execution.begin();
                tab.viewer.begin();
                id
            } else {
                return vec![];
            };
            state.set_notice(NoticeKind::Info, "Executing confirmed SQL…");
            vec![Effect::RunQuery {
                connection_name,
                tab_id,
                request_id: req_id,
                sql,
            }]
        }

        Action::ExplainAnalyze => {
            let (conn, title, sql) = {
                let Some(ws) = &state.workspace else {
                    return vec![];
                };
                let Some(tab) = ws.active() else {
                    return vec![];
                };
                if tab.kind != TabKind::Query {
                    state.set_notice(NoticeKind::Info, "EXPLAIN ANALYZE requires a query tab");
                    return vec![];
                }
                let full_sql = tab.editor.text();
                let offset = tab.editor.cursor_byte_offset();
                let Some((_, _, stmt)) = statement_at_offset(&full_sql, offset) else {
                    return vec![];
                };
                (
                    tab.connection_name.clone(),
                    tab.title.clone(),
                    stmt.to_string(),
                )
            };
            if !db_caps(state, &conn).explain_analyze {
                state.set_notice(
                    NoticeKind::Info,
                    "EXPLAIN ANALYZE is not supported by this connection",
                );
                return vec![];
            }
            let ws = state.workspace.as_mut().unwrap();
            let tab_id = ws.open_plan_tab(conn.clone(), title);
            let req_id = ws.tab_by_id_mut(tab_id).unwrap().viewer.begin();
            state.focus = Focus::Results;
            state.set_notice(NoticeKind::Info, "Running EXPLAIN (ANALYZE, BUFFERS)…");
            vec![Effect::RunExplain {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                sql,
            }]
        }

        Action::CancelQuery => {
            let conn = {
                let Some(ws) = &state.workspace else {
                    return vec![];
                };
                let Some(tab) = ws.active() else {
                    return vec![];
                };
                if tab.execution.status != QueryStatus::Executing {
                    return vec![];
                }
                tab.connection_name.clone()
            };
            state.set_notice(NoticeKind::Info, "Cancelling query…");
            vec![Effect::CancelQuery {
                connection_name: conn,
            }]
        }

        Action::CancelFinished { result } => {
            if let Err(e) = result {
                state.set_notice(NoticeKind::Error, format!("Cancel failed: {e}"));
            }
            vec![]
        }

        // ── Viewer & Table Controls ─────────────────────────
        Action::OpenPreview => open_preview(state),

        Action::RefreshActiveTab => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.active_mut() else {
                return vec![];
            };
            let conn = tab.connection_name.clone();
            match tab.kind {
                TabKind::Table => {
                    let Some(name_path) = tab.preview_path.clone() else {
                        return vec![];
                    };
                    let opts = tab.viewer.preview_options();
                    let req_id = tab.viewer.begin();
                    let tab_id = tab.id;
                    state.set_notice(NoticeKind::Info, "Refreshing table…");
                    vec![Effect::LoadPreview {
                        connection_name: conn,
                        tab_id,
                        request_id: req_id,
                        name_path,
                        opts,
                    }]
                }
                TabKind::Info => {
                    let Some(name_path) = tab.preview_path.clone() else {
                        return vec![];
                    };
                    let req_id = tab.viewer.begin();
                    let tab_id = tab.id;
                    vec![Effect::LoadInfo {
                        connection_name: conn,
                        tab_id,
                        request_id: req_id,
                        name_path,
                    }]
                }
                TabKind::Query => update(state, Action::ExecuteQuery { run_all: false }),
                TabKind::Plan => vec![],
            }
        }

        Action::EditTableAsQuery => {
            let Some(ws) = &state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.active() else {
                return vec![];
            };
            if tab.kind != TabKind::Table && tab.kind != TabKind::Info {
                return vec![];
            }
            let Some(name_path) = tab.preview_path.clone() else {
                return vec![];
            };
            let title = format!("sql:{}", name_path.last().cloned().unwrap_or_default());
            vec![Effect::BuildSampleQuery {
                connection_name: tab.connection_name.clone(),
                name_path,
                title,
                limit: 50,
            }]
        }

        Action::ViewerMoveRow(d) => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.move_row(d);
            }
            vec![]
        }

        Action::ViewerMoveCol(d) => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.move_col(d);
            }
            vec![]
        }

        Action::ViewerSelectCell { row, col } => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                let row_count = t.viewer.row_count();
                let col_count = t.viewer.col_count();
                if row_count > 0 {
                    t.viewer.selected_row = row.min(row_count - 1);
                }
                if col_count > 0 {
                    t.viewer.selected_col = col.min(col_count - 1);
                }
            }
            vec![]
        }

        Action::ViewerJumpTop => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.jump_top();
            }
            vec![]
        }

        Action::ViewerJumpBottom => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.jump_bottom();
            }
            vec![]
        }

        Action::ViewerJumpFirstCol => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.jump_first_col();
            }
            vec![]
        }

        Action::ViewerJumpLastCol => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.jump_last_col();
            }
            vec![]
        }

        Action::ViewerResizeCol(delta) => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.resize_selected_col(delta, 16);
            }
            vec![]
        }

        Action::ViewerResetColWidth => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.reset_selected_col_width();
            }
            vec![]
        }

        Action::ViewerToggleFreezeCol => {
            let frozen = if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.toggle_freeze_first_col();
                Some(t.viewer.freeze_first_col)
            } else {
                None
            };
            if let Some(f) = frozen {
                state.set_notice(
                    NoticeKind::Info,
                    if f {
                        "First column frozen"
                    } else {
                        "First column unfrozen"
                    },
                );
            }
            vec![]
        }

        Action::NextPage => trigger_page_load(state, true),
        Action::PrevPage => trigger_page_load(state, false),

        Action::CycleSort => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.active_mut() else {
                return vec![];
            };
            if tab.kind != TabKind::Table {
                state.set_notice(NoticeKind::Info, "Sort is available on table preview tabs");
                return vec![];
            }
            let Some(name_path) = tab.preview_path.clone() else {
                return vec![];
            };
            if !tab.viewer.cycle_sort_on_selected() {
                return vec![];
            }
            let conn = tab.connection_name.clone();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            let tab_id = tab.id;
            let sort_msg = match &tab.viewer.sort {
                Some((col, dir)) => format!("Sorting by {col} {}", dir.as_sql()),
                None => "Sort cleared".into(),
            };
            state.set_notice(NoticeKind::Info, sort_msg);
            vec![Effect::LoadPreview {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path,
                opts,
            }]
        }

        Action::ViewerStartSearch => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.searching = true;
            }
            vec![]
        }

        Action::ViewerFinishSearch => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.searching = false;
            }
            vec![]
        }

        Action::ViewerSearchChar(c) => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.search.push(c);
                t.viewer.clamp_selection();
            }
            vec![]
        }

        Action::ViewerSearchBackspace => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.search.pop();
                t.viewer.clamp_selection();
            }
            vec![]
        }

        Action::ViewerClearSearch => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.searching = false;
                t.viewer.search.clear();
                t.viewer.clamp_selection();
            }
            vec![]
        }

        Action::OpenFilterPrompt => {
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return vec![];
            };
            if tab.kind != TabKind::Table {
                state.set_notice(
                    NoticeKind::Info,
                    "WHERE filter is available on table preview tabs",
                );
                return vec![];
            }
            state.dialog = Some(Dialog::FilterPrompt {
                value: tab.viewer.filter.clone().unwrap_or_default(),
                tab_id: tab.id,
            });
            vec![]
        }

        Action::FilterChar(c) => {
            if let Some(Dialog::FilterPrompt { value, .. }) = &mut state.dialog {
                value.push(c);
            }
            vec![]
        }

        Action::FilterBackspace => {
            if let Some(Dialog::FilterPrompt { value, .. }) = &mut state.dialog {
                value.pop();
            }
            vec![]
        }

        Action::FilterClear => {
            if let Some(Dialog::FilterPrompt { value, .. }) = &mut state.dialog {
                value.clear();
            }
            vec![]
        }

        Action::FilterApply => {
            let Some(Dialog::FilterPrompt { value, tab_id }) = state.dialog.take() else {
                return vec![];
            };
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return vec![];
            };
            let trimmed = value.trim().to_string();
            tab.viewer.filter = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            };
            tab.viewer.offset = 0;
            let Some(name_path) = tab.preview_path.clone() else {
                return vec![];
            };
            let conn = tab.connection_name.clone();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            vec![Effect::LoadPreview {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path,
                opts,
            }]
        }

        Action::InspectCell => {
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return vec![];
            };
            if let Some(err) = &tab.viewer.error {
                state.dialog = Some(Dialog::Inspect {
                    title: "Error Details".into(),
                    content: err.clone(),
                    scroll: 0,
                });
                return vec![];
            }
            if let (Some((col, ty)), Some(val)) = (
                tab.viewer.selected_cell_meta(),
                tab.viewer.selected_cell_value(),
            ) {
                state.dialog = Some(Dialog::Inspect {
                    title: format!("{col} ({ty})"),
                    content: val.to_pretty_string(),
                    scroll: 0,
                });
            }
            vec![]
        }

        Action::InspectRow => {
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return vec![];
            };
            if let Some(json) = tab.viewer.selected_row_json() {
                let row_num = tab.viewer.selected_row + 1;
                state.dialog = Some(Dialog::Inspect {
                    title: format!("Row #{row_num} (JSON)"),
                    content: json,
                    scroll: 0,
                });
            }
            vec![]
        }

        Action::InspectScroll(d) => {
            if let Some(Dialog::Inspect {
                scroll, content, ..
            }) = &mut state.dialog
            {
                let max = content.lines().count().saturating_sub(1) as u16;
                if d < 0 {
                    *scroll = scroll.saturating_sub((-d) as u16);
                } else {
                    *scroll = scroll.saturating_add(d as u16).min(max);
                }
            }
            vec![]
        }

        Action::YankCell => {
            let val = state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .and_then(|t| t.viewer.selected_cell_value())
                .map(|v| v.to_pretty_string());
            if let Some(text) = val {
                let preview: String = text.chars().take(40).collect();
                state.clipboard = Some(text.clone());
                state.set_notice(NoticeKind::Success, format!("Copied cell: {preview}"));
                return vec![Effect::CopyToClipboard { text }];
            }
            vec![]
        }

        Action::YankRow => {
            let json = state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .and_then(|t| t.viewer.selected_row_json());
            if let Some(text) = json {
                state.clipboard = Some(text.clone());
                state.set_notice(NoticeKind::Success, "Copied row as JSON");
                return vec![Effect::CopyToClipboard { text }];
            }
            vec![]
        }

        // ── Foreign Key Jump (`gd`) ─────────────────────────
        Action::JumpForeignKey => {
            let active_conn = state
                .workspace
                .as_ref()
                .map(|ws| ws.active_connection().to_string());
            if !db_caps(state, active_conn.as_deref().unwrap_or("")).foreign_keys {
                state.set_notice(
                    NoticeKind::Info,
                    "Foreign-key navigation is not supported by this connection",
                );
                return vec![];
            }
            let jump = state.workspace.as_ref().and_then(|ws| {
                let tab = ws.active()?;
                let (fk, val) = tab.viewer.selected_fk()?;
                if matches!(val, crate::database::Value::Null) {
                    return None;
                }
                let filter = format!("{} = {}", quote_ident(&fk.ref_column), val.to_sql_literal());
                Some((
                    tab.connection_name.clone(),
                    vec![fk.ref_schema.clone(), fk.ref_table.clone()],
                    format!("{}→{}", fk.ref_table, val),
                    filter,
                ))
            });
            let Some((conn, path, title, filter)) = jump else {
                state.set_notice(
                    NoticeKind::Info,
                    "Selected cell is not a non-NULL foreign key",
                );
                return vec![];
            };
            let ws = state.workspace.as_mut().unwrap();
            let tab_id = ws.open_table_tab_with_filter(conn.clone(), path.clone(), title, filter);
            let tab = ws.tab_by_id_mut(tab_id).unwrap();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            state.focus = Focus::Results;
            vec![Effect::LoadPreview {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path: path,
                opts,
            }]
        }

        // ── Inline Edit & Delete Row ────────────────────────
        Action::OpenEditCell => {
            let active_conn = state
                .workspace
                .as_ref()
                .map(|ws| ws.active_connection().to_string());
            if !db_caps(state, active_conn.as_deref().unwrap_or("")).inline_row_editing {
                state.set_notice(
                    NoticeKind::Info,
                    "Inline row editing is not supported by this connection",
                );
                return vec![];
            }
            let edit = state.workspace.as_ref().and_then(|ws| {
                let tab = ws.active()?;
                if tab.kind != TabKind::Table {
                    return None;
                }
                let path = tab.preview_path.as_ref()?;
                let [schema, table] = path.as_slice() else {
                    return None;
                };
                let pk_conditions = tab.viewer.pk_conditions_for_selected_row()?;
                let (col, ty) = tab.viewer.selected_cell_meta()?;
                let val = tab.viewer.selected_cell_value()?;
                let is_null = matches!(val, crate::database::Value::Null);
                let value = if is_null {
                    String::new()
                } else {
                    val.to_string()
                };
                Some(Dialog::EditCell {
                    tab_id: tab.id,
                    schema: schema.clone(),
                    table: table.clone(),
                    column: col.to_string(),
                    pg_type: ty.to_string(),
                    value,
                    is_null,
                    pk_conditions,
                })
            });
            if let Some(dialog) = edit {
                state.dialog = Some(dialog);
            } else {
                state.set_notice(
                    NoticeKind::Info,
                    "Inline edit requires a table preview tab with a Primary Key",
                );
            }
            vec![]
        }

        Action::EditCellChar(c) => {
            if let Some(Dialog::EditCell { value, is_null, .. }) = &mut state.dialog {
                *is_null = false;
                value.push(c);
            }
            vec![]
        }

        Action::EditCellBackspace => {
            if let Some(Dialog::EditCell { value, is_null, .. }) = &mut state.dialog {
                *is_null = false;
                value.pop();
            }
            vec![]
        }

        Action::EditCellToggleNull => {
            if let Some(Dialog::EditCell { is_null, .. }) = &mut state.dialog {
                *is_null = !*is_null;
            }
            vec![]
        }

        Action::EditCellSubmit => {
            let Some(Dialog::EditCell {
                tab_id,
                schema,
                table,
                column,
                pg_type,
                value,
                is_null,
                pk_conditions,
            }) = state.dialog.take()
            else {
                return vec![];
            };
            let val_sql = format_cell_sql(&value, is_null, &pg_type);
            let sql = build_update_sql(&schema, &table, &column, &val_sql, &pk_conditions);
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return vec![];
            };
            let Some(name_path) = tab.preview_path.clone() else {
                return vec![];
            };
            let conn = tab.connection_name.clone();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            state.set_notice(NoticeKind::Info, "Updating row…");
            vec![Effect::RunDmlAndRefresh {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path,
                sql,
                opts,
            }]
        }

        Action::OpenDeleteRow => {
            let active_conn = state
                .workspace
                .as_ref()
                .map(|ws| ws.active_connection().to_string());
            if !db_caps(state, active_conn.as_deref().unwrap_or("")).inline_row_editing {
                state.set_notice(
                    NoticeKind::Info,
                    "Row deletion is not supported by this connection",
                );
                return vec![];
            }
            let del = state.workspace.as_ref().and_then(|ws| {
                let tab = ws.active()?;
                if tab.kind != TabKind::Table {
                    return None;
                }
                let path = tab.preview_path.as_ref()?;
                let [schema, table] = path.as_slice() else {
                    return None;
                };
                let pk_conditions = tab.viewer.pk_conditions_for_selected_row()?;
                let sql = build_delete_sql(schema, table, &pk_conditions);
                Some(Dialog::DeleteRowConfirm {
                    tab_id: tab.id,
                    sql,
                })
            });
            if let Some(dialog) = del {
                state.dialog = Some(dialog);
            } else {
                state.set_notice(
                    NoticeKind::Info,
                    "Row delete requires a table preview tab with a Primary Key",
                );
            }
            vec![]
        }

        Action::DeleteRowConfirm => {
            let Some(Dialog::DeleteRowConfirm { tab_id, sql }) = state.dialog.take() else {
                return vec![];
            };
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return vec![];
            };
            let Some(name_path) = tab.preview_path.clone() else {
                return vec![];
            };
            let conn = tab.connection_name.clone();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            state.set_notice(NoticeKind::Info, "Deleting row…");
            vec![Effect::RunDmlAndRefresh {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path,
                sql,
                opts,
            }]
        }

        // ── Export ──────────────────────────────────────────
        Action::OpenExportPrompt => {
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return vec![];
            };
            if tab.viewer.view.is_none() {
                state.set_notice(NoticeKind::Info, "Nothing to export");
                return vec![];
            }
            let safe_title: String = tab
                .title
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let default_path = format!("{safe_title}.csv");
            state.dialog = Some(Dialog::ExportPrompt {
                path: default_path,
                tab_id: tab.id,
                error: None,
            });
            vec![]
        }

        Action::ExportChar(c) => {
            if let Some(Dialog::ExportPrompt { path, error, .. }) = &mut state.dialog {
                path.push(c);
                *error = None;
            }
            vec![]
        }

        Action::ExportBackspace => {
            if let Some(Dialog::ExportPrompt { path, error, .. }) = &mut state.dialog {
                path.pop();
                *error = None;
            }
            vec![]
        }

        Action::ExportSubmit => {
            let Some(Dialog::ExportPrompt { path, tab_id, .. }) = state.dialog.clone() else {
                return vec![];
            };
            let trimmed = path.trim();
            if trimmed.is_empty() {
                if let Some(Dialog::ExportPrompt { error, .. }) = &mut state.dialog {
                    *error = Some("Path is required".into());
                }
                return vec![];
            }
            let view = state
                .workspace
                .as_ref()
                .and_then(|ws| ws.tabs.iter().find(|t| t.id == tab_id))
                .and_then(|t| t.viewer.view.clone());
            state.dialog = None;
            if let Some(view) = view {
                vec![Effect::ExportResult {
                    view,
                    path: PathBuf::from(trimmed),
                }]
            } else {
                vec![]
            }
        }

        Action::ExportFinished { path, result } => {
            match result {
                Ok(bytes) => state.set_notice(
                    NoticeKind::Success,
                    format!("Exported {bytes} bytes → {path}"),
                ),
                Err(err) => state.set_notice(NoticeKind::Error, format!("Export failed: {err}")),
            }
            vec![]
        }

        // ── Async Results ───────────────────────────────────
        Action::PreviewLoaded {
            tab_id,
            request_id,
            result,
        } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return vec![];
            };
            if tab.viewer.request_id != request_id {
                return vec![];
            }
            match result {
                Ok(grid) => {
                    let has_more = grid.has_more;
                    let row_count = grid.rows.len();
                    tab.viewer.set_view(ResultView::Grid(grid), has_more);
                    let page = (tab.viewer.offset / tab.viewer.limit) + 1;
                    state.set_notice(
                        NoticeKind::Success,
                        format!("Loaded {row_count} row(s) (page {page})"),
                    );
                }
                Err(e) => {
                    tab.viewer.set_error(e.clone());
                    state.set_notice(NoticeKind::Error, format!("Preview failed: {e}"));
                }
            }
            vec![]
        }

        Action::InfoLoaded {
            tab_id,
            request_id,
            result,
        } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return vec![];
            };
            if tab.viewer.request_id != request_id {
                return vec![];
            }
            match result {
                Ok(view) => {
                    tab.viewer.set_view(view, false);
                    state.set_notice(NoticeKind::Success, "Schema info loaded");
                }
                Err(e) => {
                    tab.viewer.set_error(e.clone());
                    state.set_notice(NoticeKind::Error, format!("Describe failed: {e}"));
                }
            }
            vec![]
        }

        Action::PlanLoaded {
            tab_id,
            request_id,
            result,
            duration_ms,
        } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return vec![];
            };
            if tab.viewer.request_id != request_id {
                return vec![];
            }
            let d = Duration::from_millis(duration_ms as u64);
            match result {
                Ok(view) => {
                    tab.viewer.set_view(view, false);
                    state.set_notice(NoticeKind::Success, format!("Query plan ready ({d:.2?})"));
                }
                Err(e) => {
                    tab.viewer.set_error(e.clone());
                    state.set_notice(NoticeKind::Error, format!("Explain failed: {e}"));
                }
            }
            vec![]
        }

        Action::DmlFinished {
            tab_id,
            request_id,
            result,
            refresh_result,
        } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return vec![];
            };
            if tab.viewer.request_id != request_id {
                return vec![];
            }
            match result {
                Ok(msg) => {
                    if let Some(Ok(grid)) = refresh_result {
                        let has_more = grid.has_more;
                        tab.viewer.set_view(ResultView::Grid(grid), has_more);
                    } else {
                        tab.viewer.loading = false;
                    }
                    state.set_notice(NoticeKind::Success, msg);
                }
                Err(e) => {
                    tab.viewer.loading = false;
                    state.set_notice(NoticeKind::Error, e);
                }
            }
            vec![]
        }

        Action::QueryFinished {
            tab_id,
            request_id,
            result,
            cancelled,
            duration_ms,
        } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return vec![];
            };
            if tab.execution.request_id != request_id {
                return vec![];
            }
            let d = Duration::from_millis(duration_ms as u64);
            match result {
                Ok(view) => {
                    let has_more = matches!(&view, ResultView::Grid(g) if g.has_more);
                    let summary = match &view {
                        ResultView::Grid(g) if g.has_more => {
                            format!("{} rows (truncated) in {d:.2?}", g.rows.len())
                        }
                        ResultView::Grid(g) => format!("{} row(s) in {d:.2?}", g.rows.len()),
                        ResultView::Text(t) => format!("{t} ({d:.2?})"),
                        _ => format!("Query ok in {d:.2?}"),
                    };
                    tab.execution.succeed(d);
                    tab.viewer.set_view(view, has_more);
                    state.set_notice(NoticeKind::Success, summary);
                }
                Err(e) => {
                    if cancelled {
                        tab.execution.cancel(d);
                        tab.viewer.set_error("Query cancelled".into());
                        state.set_notice(NoticeKind::Info, format!("Query cancelled ({d:.2?})"));
                    } else {
                        tab.execution.fail(d, e.clone());
                        tab.viewer.set_error(e.clone());
                        let first_line = e.lines().next().unwrap_or(&e);
                        state.set_notice(NoticeKind::Error, first_line.to_string());
                    }
                }
            }
            vec![]
        }
    }
}

fn sync_focus_for_active_tab(state: &mut State) {
    let Some(ws) = &state.workspace else {
        return;
    };
    if ws.tabs.is_empty() {
        state.focus = Focus::Explorer;
    } else if ws.active().map(|t| t.kind) != Some(TabKind::Query) && state.focus == Focus::Editor {
        state.focus = Focus::Results;
    }
}

fn expand_node(ws: &mut WorkspaceState, path: &[usize], conn: &str) -> Vec<Effect> {
    let Some(node) = ws.explorer.node_at_mut(path) else {
        return vec![];
    };
    match node.load_state {
        LoadState::Loaded => {
            node.expanded = true;
            vec![]
        }
        LoadState::Unloaded => {
            node.load_state = LoadState::Loading;
            node.expanded = true;
            let name_path = ws.explorer.name_path(path);
            vec![Effect::LoadChildren {
                connection_name: conn.to_string(),
                path: path.to_vec(),
                name_path,
            }]
        }
        LoadState::Loading => vec![],
    }
}

fn trigger_page_load(state: &mut State, forward: bool) -> Vec<Effect> {
    let Some(ws) = &mut state.workspace else {
        return vec![];
    };
    let Some(tab) = ws.active_mut() else {
        return vec![];
    };
    if tab.kind != TabKind::Table {
        return vec![];
    }
    let changed = if forward {
        tab.viewer.next_page()
    } else {
        tab.viewer.prev_page()
    };
    if !changed {
        return vec![];
    }
    let Some(name_path) = tab.preview_path.clone() else {
        return vec![];
    };
    let conn = tab.connection_name.clone();
    let opts = tab.viewer.preview_options();
    let req_id = tab.viewer.begin();
    let tab_id = tab.id;
    vec![Effect::LoadPreview {
        connection_name: conn,
        tab_id,
        request_id: req_id,
        name_path,
        opts,
    }]
}

pub fn open_preview(state: &mut State) -> Vec<Effect> {
    let Some(ws) = &mut state.workspace else {
        return vec![];
    };
    let path = ws.explorer.selected.clone();
    let conn = ws.connection_name.clone();

    let is_previewable = ws
        .explorer
        .node_at(&path)
        .map(|n| n.node.kind.is_previewable())
        .unwrap_or(false);
    if !is_previewable {
        return vec![];
    }

    let name_path = ws.explorer.name_path(&path);
    let title = name_path.last().cloned().unwrap_or_default();
    let (tab_id, created) = ws.open_table_tab(conn.clone(), name_path.clone(), title);
    state.focus = Focus::Results;

    if created
        && let Some(tab) = ws.tab_by_id_mut(tab_id)
    {
        let opts = tab.viewer.preview_options();
        let req_id = tab.viewer.begin();
        return vec![Effect::LoadPreview {
            connection_name: conn,
            tab_id,
            request_id: req_id,
            name_path,
            opts,
        }];
    }
    vec![]
}

pub fn open_info(state: &mut State) -> Vec<Effect> {
    let Some(ws) = &mut state.workspace else {
        return vec![];
    };
    let path = ws.explorer.selected.clone();
    let conn = ws.connection_name.clone();

    let is_previewable = ws
        .explorer
        .node_at(&path)
        .map(|n| n.node.kind.is_previewable())
        .unwrap_or(false);
    if !is_previewable {
        return vec![];
    }

    let name_path = ws.explorer.name_path(&path);
    let title = name_path.last().cloned().unwrap_or_default();
    let (tab_id, created) = ws.open_info_tab(conn.clone(), name_path.clone(), title);
    state.focus = Focus::Results;

    if created
        && let Some(tab) = ws.tab_by_id_mut(tab_id)
    {
        let req_id = tab.viewer.begin();
        return vec![Effect::LoadInfo {
            connection_name: conn,
            tab_id,
            request_id: req_id,
            name_path,
        }];
    }
    vec![]
}

fn build_palette_items(state: &State) -> Vec<PaletteItem> {
    let mut items = Vec::new();

    if let Some(ws) = &state.workspace {
        // Open tabs
        for (i, tab) in ws.tabs.iter().enumerate() {
            items.push(PaletteItem {
                category: "TAB",
                label: tab.title.clone(),
                detail: tab.connection_name.clone(),
                target: PaletteTarget::SwitchTab { index: i },
            });
        }

        // Loaded tables / views
        for (path, display) in ws.loaded_relations() {
            items.push(PaletteItem {
                category: "TABLE",
                label: display,
                detail: ws.connection_name.clone(),
                target: PaletteTarget::OpenTable {
                    connection_name: ws.connection_name.clone(),
                    path,
                    title: String::new(),
                },
            });
        }

        // Built-in workspace actions
        let tx_active = ws.in_transaction(ws.active_connection());
        items.push(PaletteItem {
            category: "ACTION",
            label: "New SQL Query Tab".into(),
            detail: "t / Ctrl+T".into(),
            target: PaletteTarget::NewQueryTab,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Save Current Query".into(),
            detail: "Ctrl+S".into(),
            target: PaletteTarget::SaveCurrentQuery,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "EXPLAIN (ANALYZE, BUFFERS)".into(),
            detail: "F7".into(),
            target: PaletteTarget::ExplainAnalyze,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Describe Selected Table".into(),
            detail: "i".into(),
            target: PaletteTarget::DescribeTable,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: if tx_active {
                "Commit Transaction (return to AUTOCOMMIT)".into()
            } else {
                "Begin Explicit Transaction (TX mode)".into()
            },
            detail: "T".into(),
            target: PaletteTarget::ToggleTransaction,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Export Active Result (CSV/JSON)".into(),
            detail: "x".into(),
            target: PaletteTarget::ExportResult,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Toggle Freeze First Column".into(),
            detail: "F".into(),
            target: PaletteTarget::ToggleFreezeCol,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Toggle Explorer Sidebar".into(),
            detail: "b / Ctrl+B".into(),
            target: PaletteTarget::ToggleSidebar,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Toggle Zoom Panel".into(),
            detail: "z".into(),
            target: PaletteTarget::ToggleZoom,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Open Connections Manager (add parallel DB)".into(),
            detail: "M".into(),
            target: PaletteTarget::OpenConnectionsScreen,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Disconnect Active Connection".into(),
            detail: "C".into(),
            target: PaletteTarget::DisconnectCurrent,
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Focus Explorer".into(),
            detail: "1".into(),
            target: PaletteTarget::FocusPanel(Focus::Explorer),
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Focus Query Editor".into(),
            detail: "2".into(),
            target: PaletteTarget::FocusPanel(Focus::Editor),
        });
        items.push(PaletteItem {
            category: "ACTION",
            label: "Focus Results Grid".into(),
            detail: "3".into(),
            target: PaletteTarget::FocusPanel(Focus::Results),
        });
    }

    // Saved queries
    for q in &state.saved_queries {
        let preview: String = q.sql.replace('\n', " ").chars().take(48).collect();
        items.push(PaletteItem {
            category: "SAVED",
            label: q.name.clone(),
            detail: preview,
            target: PaletteTarget::OpenSavedQuery {
                name: q.name.clone(),
                sql: q.sql.clone(),
            },
        });
    }

    // Connections — already-open ones switch instantly instead of reconnecting.
    for (i, conn) in state.connections.items.iter().enumerate() {
        let open = state
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.open_connections.contains(&conn.name));
        items.push(PaletteItem {
            category: "CONN",
            label: if open {
                format!("Switch to {}", conn.name)
            } else {
                conn.name.clone()
            },
            detail: if open {
                "connected — switch instantly".into()
            } else {
                conn.database.endpoint()
            },
            target: PaletteTarget::Connect { index: i },
        });
    }

    // Recent history (newest first, up to 25)
    for sql in state.global_history.iter().rev().take(25) {
        let one_line: String = sql.replace('\n', " ");
        let label: String = one_line.chars().take(54).collect();
        items.push(PaletteItem {
            category: "HIST",
            label,
            detail: "history".into(),
            target: PaletteTarget::OpenHistoryQuery { sql: sql.clone() },
        });
    }

    items.push(PaletteItem {
        category: "APP",
        label: "Help / Keybindings".into(),
        detail: "?".into(),
        target: PaletteTarget::ShowHelp,
    });
    items.push(PaletteItem {
        category: "APP",
        label: "Quit dbx".into(),
        detail: "q / Ctrl+C".into(),
        target: PaletteTarget::Quit,
    });

    items
}

fn execute_palette_target(state: &mut State, target: PaletteTarget) -> Vec<Effect> {
    match target {
        PaletteTarget::OpenTable {
            connection_name,
            path,
            title,
        } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let display = if title.is_empty() {
                path.last().cloned().unwrap_or_default()
            } else {
                title
            };
            let (tab_id, created) = ws.open_table_tab(connection_name.clone(), path.clone(), display);
            state.focus = Focus::Results;
            if created
                && let Some(tab) = ws.tab_by_id_mut(tab_id)
            {
                let opts = tab.viewer.preview_options();
                let req_id = tab.viewer.begin();
                return vec![Effect::LoadPreview {
                    connection_name,
                    tab_id,
                    request_id: req_id,
                    name_path: path,
                    opts,
                }];
            }
            vec![]
        }
        PaletteTarget::SwitchTab { index } => update(state, Action::SwitchTab(index)),
        PaletteTarget::Connect { index } => update(state, Action::ConnectIndex(index)),
        PaletteTarget::OpenSavedQuery { name, sql } => {
            if let Some(ws) = &mut state.workspace {
                let conn = ws.connection_name.clone();
                ws.new_query_tab_with_sql(conn, name, &sql, &state.global_history);
                state.focus = Focus::Editor;
            }
            vec![]
        }
        PaletteTarget::OpenHistoryQuery { sql } => {
            if let Some(ws) = &mut state.workspace {
                let conn = ws.connection_name.clone();
                ws.new_query_tab_with_sql(conn, "history".into(), &sql, &state.global_history);
                state.focus = Focus::Editor;
            }
            vec![]
        }
        PaletteTarget::NewQueryTab => update(state, Action::NewQueryTab),
        PaletteTarget::SaveCurrentQuery => update(state, Action::OpenSaveQueryPrompt),
        PaletteTarget::DescribeTable => update(state, Action::ExplorerDescribe),
        PaletteTarget::ExplainAnalyze => update(state, Action::ExplainAnalyze),
        PaletteTarget::ExportResult => update(state, Action::OpenExportPrompt),
        PaletteTarget::ToggleSidebar => update(state, Action::ToggleSidebar),
        PaletteTarget::ToggleZoom => update(state, Action::ToggleZoom),
        PaletteTarget::ToggleTransaction => update(state, Action::ToggleTransaction),
        PaletteTarget::ToggleFreezeCol => update(state, Action::ViewerToggleFreezeCol),
        PaletteTarget::FocusPanel(f) => update(state, Action::FocusSet(f)),
        PaletteTarget::OpenConnectionsScreen => update(state, Action::OpenConnectionsScreen),
        PaletteTarget::DisconnectCurrent => update(state, Action::Disconnect),
        PaletteTarget::ShowHelp => update(state, Action::ToggleHelp),
        PaletteTarget::Quit => update(state, Action::Quit),
    }
}

fn editor_prefix(state: &State) -> Option<String> {
    let tab = state.workspace.as_ref()?.active()?;
    let line = tab.editor.lines.get(tab.editor.cursor_row)?;
    Some(line.chars().take(tab.editor.cursor_col).collect())
}

fn completion_word(state: &State) -> String {
    editor_prefix(state)
        .map(|p| completion::current_word(&p))
        .unwrap_or_default()
}

/// Recompute popup items for the current cursor context; spawn a schema
/// fetch when the cache lacks the data the context needs.
fn recompute_completion(state: &mut State) -> Option<Effect> {
    let ws = state.workspace.as_mut()?;
    let tab = ws.active_mut()?;
    let line = tab.editor.lines.get(tab.editor.cursor_row)?;
    let prefix: String = line.chars().take(tab.editor.cursor_col).collect();
    let result = completion::complete(&prefix, &ws.schema_cache);
    ws.completion.items = result.items;
    ws.completion.active = !ws.completion.items.is_empty();
    ws.completion.clamp_selection();
    if let Some(name_path) = result.fetch
        && ws.schema_cache.needs_fetch(&name_path)
        && !ws.completion.is_fetching(&name_path)
    {
        let connection_name = ws.connection_name.clone();
        ws.completion.mark_fetching(name_path.clone());
        return Some(Effect::LoadSchemaPath {
            connection_name,
            name_path,
        });
    }
    None
}

/// Live-filter the popup after an edit (no-op while it is closed).
fn completion_on_edit(state: &mut State) -> Option<Effect> {
    let active = state
        .workspace
        .as_ref()
        .map(|w| w.completion.active)
        .unwrap_or(false);
    if active {
        recompute_completion(state)
    } else {
        None
    }
}

/// Auto-open / live-filter the popup as the user types.
fn auto_complete(state: &mut State) -> Option<Effect> {
    let active = state
        .workspace
        .as_ref()
        .map(|w| w.completion.active)
        .unwrap_or(false);
    if active {
        return recompute_completion(state);
    }
    let should_open = {
        let ws = state.workspace.as_ref()?;
        let prefix = editor_prefix(state)?;
        let word = completion::current_word(&prefix);
        let qualifies = word.chars().count() >= 2 || word.ends_with('.');
        // A dismissed popup stays dismissed while the user keeps typing the
        // same word (Esc on "sel" then "sele" must not pop it back open).
        let dismissed_blocks = match ws.completion.dismissed_word.as_deref() {
            Some(d) => word.starts_with(d),
            None => false,
        };
        if !qualifies || dismissed_blocks {
            false
        } else {
            !completion::complete(&prefix, &ws.schema_cache)
                .items
                .is_empty()
        }
    };
    if !should_open {
        return None;
    }
    let word = completion_word(state);
    if let Some(ws) = state.workspace.as_mut() {
        ws.completion.note_word_change(&word);
    }
    recompute_completion(state)
}

/// Find a tree node by its name path (mirrors explorer indices by name).
fn node_by_name_path<'a>(
    node: &'a mut TreeNode,
    names: &[String],
) -> Option<&'a mut TreeNode> {
    let mut cur = node;
    for name in names {
        cur = cur.children.iter_mut().find(|c| c.node.name == *name)?;
    }
    Some(cur)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, ConnectionConfig, DatabaseConfig, PgParams};
    use crate::database::value::Column;
    use crate::database::{Node, QueryLanguage, QueryResult, Value};

    fn test_state() -> State {
        State::new(
            &Config::default(),
            PathBuf::from("/tmp/dbx-test.toml"),
            PathBuf::from("/tmp/dbx-hist.toml"),
            PathBuf::from("/tmp/dbx-saved.toml"),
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
        assert!(matches!(state.dialog, Some(Dialog::ConfirmDestructiveSql { .. })));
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
        assert!(!state.workspace.as_ref().unwrap().completion.items.is_empty());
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
        assert!(ws.completion.items.iter().any(
            |i| i.kind == completion::CompletionKind::Table && i.label == "users"
        ));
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
        assert!(ws.completion.items.iter().any(
            |i| i.kind == completion::CompletionKind::Column && i.label == "email"
        ));
        assert!(!ws.completion.is_fetching(&["public".to_string(), "users".to_string()]));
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
        assert_eq!(state.workspace.as_ref().unwrap().active().unwrap().editor.text(), "");
        update(&mut state, Action::EditorRedo);
        assert_eq!(
            state.workspace.as_ref().unwrap().active().unwrap().editor.text(),
            "SELECT 1;"
        );
        // Undo at the empty buffer is a no-op and must not panic.
        update(&mut state, Action::EditorUndo);
        update(&mut state, Action::EditorUndo);
        assert_eq!(state.workspace.as_ref().unwrap().active().unwrap().editor.text(), "");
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
        assert!(!effects.iter().any(|e| matches!(e, Effect::LoadChildren { .. })));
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
        state.connections.items.push(ConnectionConfig {
            name: "local".into(),
            database: DatabaseConfig::Postgres(PgParams {
                host: "localhost".into(),
                port: 5432,
                db_name: "dbx".into(),
                username: "neko".into(),
                password: String::new(),
            }),
        });
        state.connections.selected = 0;
        state.screen = Screen::Connections;
        let effects = update(&mut state, Action::ConnectIndex(0));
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
        update(&mut state, Action::SwitchConnection { name: "prod".into() });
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
    fn transaction_mode_gated_without_capability() {
        let mut state = test_state();
        connect_with_caps(&mut state, DbCapabilities::default());
        let effects = update(&mut state, Action::ToggleTransaction);
        assert!(effects.is_empty());
        assert!(notice_contains(&state, "not supported"));

        let mut pg = test_state();
        connect_with_caps(&mut pg, DbCapabilities::POSTGRES);
        let effects = update(&mut pg, Action::ToggleTransaction);
        assert!(effects
            .iter()
            .any(|e| matches!(e, Effect::ToggleTransaction { .. })));
    }

    #[test]
    fn explain_analyze_gated_without_capability() {
        let mut state = test_state();
        connect_with_caps(&mut state, DbCapabilities::default());
        update(&mut state, Action::NewQueryTab);
        state.workspace.as_mut().unwrap().active_mut().unwrap().editor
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
        state.workspace.as_mut().unwrap().active_mut().unwrap().editor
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
        state.workspace.as_mut().unwrap().active_mut().unwrap().editor
            .set_text("DELETE FROM users;");
        let effects = update(&mut state, Action::ExecuteQuery { run_all: false });
        assert!(!matches!(state.dialog, Some(Dialog::ConfirmDestructiveSql { .. })));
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
        update(&mut state, Action::OpenNewConnection);
        // Cycle to Redis: port 5432 -> 6379 and db "postgres" -> index "0".
        update(&mut state, Action::FormCycleDriver(1));
        for c in "cache".chars() {
            update(&mut state, Action::FormChar(c));
        }
        let effects = update(&mut state, Action::FormSubmit);
        assert!(effects.iter().any(|e| matches!(e, Effect::SaveConfig { .. })));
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
}
