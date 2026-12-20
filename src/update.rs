//! Pure state transition layer: `Action` in, `Vec<Effect>` out.
//!
//! The `update()` match lives in per-domain modules under `src/update/`:
//! `global`, `connections`, `explorer`, `tabs`, `editor`, `query`, `viewer`,
//! `results`. Each exposes `handle(state, action) -> Option<Vec<Effect>>`,
//! where `None` means "not my action". `update()` keeps the `pending_g`
//! reset and routes to the handlers.

mod connections;
mod editor;
mod explorer;
mod global;
mod query;
mod results;
mod tabs;
mod viewer;

#[cfg(test)]
mod tests;

use crate::action::Action;
use crate::completion;
use crate::database::DbCapabilities;
use crate::effect::Effect;
use crate::state::explorer::{LoadState, TreeNode};
use crate::state::{Focus, PaletteItem, PaletteTarget, State, TabKind, WorkspaceState};

/// Route an action to its domain handler and unwrap the effect list.
///
/// Each domain module under `src/update/` owns a disjoint set of `Action`
/// variants and returns `None` for actions it does not handle; the first
/// `Some` wins. Adding a new variant: put its arm in the matching domain
/// module and it is routed automatically.
pub fn update(state: &mut State, action: Action) -> Vec<Effect> {
    if !matches!(
        action,
        Action::SetPendingG | Action::ClearPendingG | Action::Tick
    ) {
        state.pending_g = false;
    }

    global::handle(state, action.clone())
        .or_else(|| connections::handle(state, action.clone()))
        .or_else(|| explorer::handle(state, action.clone()))
        .or_else(|| tabs::handle(state, action.clone()))
        .or_else(|| editor::handle(state, action.clone()))
        .or_else(|| query::handle(state, action.clone()))
        .or_else(|| viewer::handle(state, action.clone()))
        .or_else(|| results::handle(state, action.clone()))
        .unwrap_or_else(|| unreachable!("unrouted action"))
}

/// Feature flags of a connection known to the workspace. Unknown connections
/// degrade to the all-false default, so SQL-specific workflows stay gated.
pub(super) fn db_caps(state: &State, conn: &str) -> DbCapabilities {
    state
        .workspace
        .as_ref()
        .map(|ws| ws.caps_for(conn))
        .unwrap_or_default()
}

/// Clamp a signed percent value into a splitter's allowed range.
pub(super) fn clamp_pct(value: i64, range: (u8, u8)) -> u8 {
    value.clamp(i64::from(range.0), i64::from(range.1)) as u8
}
pub(super) fn sync_focus_for_active_tab(state: &mut State) {
    let Some(ws) = &state.workspace else {
        return;
    };
    if ws.tabs.is_empty() {
        state.focus = Focus::Explorer;
    } else if ws.active().map(|t| t.kind) != Some(TabKind::Query) && state.focus == Focus::Editor {
        state.focus = Focus::Results;
    }
}

pub(super) fn expand_node(ws: &mut WorkspaceState, path: &[usize], conn: &str) -> Vec<Effect> {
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

pub(super) fn trigger_page_load(state: &mut State, forward: bool) -> Vec<Effect> {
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

    if created && let Some(tab) = ws.tab_by_id_mut(tab_id) {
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

    if created && let Some(tab) = ws.tab_by_id_mut(tab_id) {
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

pub(super) fn build_palette_items(state: &State) -> Vec<PaletteItem> {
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

pub(super) fn execute_palette_target(state: &mut State, target: PaletteTarget) -> Vec<Effect> {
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
            let (tab_id, created) =
                ws.open_table_tab(connection_name.clone(), path.clone(), display);
            state.focus = Focus::Results;
            if created && let Some(tab) = ws.tab_by_id_mut(tab_id) {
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

pub(super) fn editor_prefix(state: &State) -> Option<String> {
    let tab = state.workspace.as_ref()?.active()?;
    let line = tab.editor.lines.get(tab.editor.cursor_row)?;
    Some(line.chars().take(tab.editor.cursor_col).collect())
}

pub(super) fn completion_word(state: &State) -> String {
    editor_prefix(state)
        .map(|p| completion::current_word(&p))
        .unwrap_or_default()
}

/// Recompute popup items for the current cursor context; spawn a schema
/// fetch when the cache lacks the data the context needs.
pub(super) fn recompute_completion(state: &mut State) -> Option<Effect> {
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
pub(super) fn completion_on_edit(state: &mut State) -> Option<Effect> {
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
pub(super) fn auto_complete(state: &mut State) -> Option<Effect> {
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
pub(super) fn node_by_name_path<'a>(
    node: &'a mut TreeNode,
    names: &[String],
) -> Option<&'a mut TreeNode> {
    let mut cur = node;
    for name in names {
        cur = cur.children.iter_mut().find(|c| c.node.name == *name)?;
    }
    Some(cur)
}
