use crate::action::Action;
use crate::database::NodeKind;
use crate::effect::Effect;
use crate::state::explorer::LoadState;
use crate::state::{AppState, Focus, ResultView, Screen, State, WorkspaceState};

pub fn update(state: &mut State, action: Action) -> Vec<Effect> {
    match action {
        Action::Quit => {
            state.app_state = AppState::Quit;
            vec![]
        }

        Action::FocusNext => {
            state.focus = match state.focus {
                Focus::Explorer => Focus::Editor,
                Focus::Editor => Focus::Results,
                Focus::Results => Focus::Explorer,
            };
            vec![]
        }
        Action::FocusPrev => {
            state.focus = match state.focus {
                Focus::Explorer => Focus::Results,
                Focus::Editor => Focus::Explorer,
                Focus::Results => Focus::Editor,
            };
            vec![]
        }

        // ── connections ─────────────────────────────────────
        Action::ConnectionMove(d) => {
            state.connections.move_selection(d);
            vec![]
        }

        Action::ConnectSelected => {
            let Some(cfg) = state.connections.selected_config().cloned() else {
                return vec![];
            };
            state.connections.connecting = Some(cfg.name.clone());
            vec![Effect::Connect {
                name: cfg.name.clone(),
                config: cfg.database.clone(),
            }]
        }

        Action::Connected { name } => {
            state.connections.connecting = None;
            state.screen = Screen::Workspace;
            state.focus = Focus::Explorer;
            state.workspace = Some(WorkspaceState::new(name.clone()));
            state.notice = Some(format!("Connected to {name}"));
            // root langsung load children (schemas/prefixes)
            if let Some(ws) = &mut state.workspace {
                ws.explorer.root.load_state = LoadState::Loading;
            }
            vec![Effect::LoadChildren {
                path: vec![],
                name_path: vec![],
            }]
        }

        Action::ConnectFailed { name, error } => {
            state.connections.connecting = None;
            state.notice = Some(format!("Failed to connect {name}: {error}"));
            vec![]
        }

        // ── explorer ────────────────────────────────────────
        Action::ExplorerMove(d) => {
            if let Some(ws) = &mut state.workspace {
                ws.explorer.move_selection(d);
            }
            vec![]
        }

        Action::ToggleNode => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let path = ws.explorer.selected.clone();

            let Some(node) = ws.explorer.node_at_mut(&path) else {
                return vec![];
            };

            if node.expanded {
                node.expanded = false;
                return vec![];
            }

            match node.load_state {
                LoadState::Loaded => {
                    node.expanded = true;
                    vec![]
                }
                LoadState::Unloaded => {
                    node.load_state = LoadState::Loading;
                    node.expanded = true;
                    let name_path = ws.explorer.name_path(&path);
                    vec![Effect::LoadChildren { path, name_path }]
                }
                LoadState::Loading => vec![],
            }
        }

        Action::ChildrenLoaded { path, children } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(node) = ws.explorer.node_at_mut(&path) else {
                return vec![];
            };
            node.children = children
                .into_iter()
                .map(crate::state::explorer::TreeNode::from_node)
                .collect();
            node.load_state = LoadState::Loaded;
            node.expanded = true;
            vec![]
        }

        Action::ChildrenFailed { path, error } => {
            if let Some(ws) = &mut state.workspace {
                if let Some(node) = ws.explorer.node_at_mut(&path) {
                    node.load_state = LoadState::Unloaded;
                    node.expanded = false;
                }
            }
            state.notice = Some(format!("Load failed: {error}"));
            vec![]
        }

        // ── tabs ────────────────────────────────────────────
        Action::NewQueryTab => {
            if let Some(ws) = &mut state.workspace {
                ws.new_query_tab();
                state.focus = Focus::Editor;
            }
            vec![]
        }

        Action::CloseTab => {
            if let Some(ws) = &mut state.workspace {
                ws.close_tab();
            }
            vec![]
        }

        Action::CycleTab(d) => {
            if let Some(ws) = &mut state.workspace {
                ws.cycle_tab(d);
            }
            vec![]
        }

        // ── editor ──────────────────────────────────────────
        Action::EditorChar(c) => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.insert_char(c);
            }
            vec![]
        }
        Action::EditorBackspace => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.backspace();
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

        Action::ExecuteQuery => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.active_mut() else {
                return vec![];
            };
            let sql = tab.editor.text();
            if sql.trim().is_empty() {
                return vec![];
            }
            tab.execution.begin();
            tab.viewer.begin();
            vec![Effect::RunQuery { sql }]
        }

        // ── viewer ──────────────────────────────────────────
        Action::OpenPreview => open_preview(state),
        Action::ViewerMove(d) => {
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.move_selection(d);
            }
            vec![]
        }

        Action::NextPage => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.active_mut() else {
                return vec![];
            };
            if tab.viewer.next_page() {
                if let Some(path) = &tab.preview_path {
                    tab.viewer.begin();
                    return vec![Effect::LoadPreview {
                        name_path: path.clone(),
                        limit: tab.viewer.limit,
                        offset: tab.viewer.offset,
                    }];
                }
            }
            vec![]
        }

        Action::PrevPage => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.active_mut() else {
                return vec![];
            };
            if tab.viewer.prev_page() {
                if let Some(path) = &tab.preview_path {
                    tab.viewer.begin();
                    return vec![Effect::LoadPreview {
                        name_path: path.clone(),
                        limit: tab.viewer.limit,
                        offset: tab.viewer.offset,
                    }];
                }
            }
            vec![]
        }

        // ── async results ───────────────────────────────────
        Action::PreviewLoaded { result } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.active_mut() else {
                return vec![];
            };
            match result {
                Ok(ResultView::Grid(mut g)) => {
                    let has_more = g.rows.len() > tab.viewer.limit;
                    g.rows.truncate(tab.viewer.limit);
                    tab.viewer.set_view(ResultView::Grid(g), has_more);
                    state.focus = Focus::Results;
                }
                Ok(view) => tab.viewer.set_view(view, false),
                Err(e) => tab.viewer.set_error(e),
            }
            vec![]
        }

        Action::QueryFinished {
            result,
            duration_ms,
        } => {
            let Some(ws) = &mut state.workspace else {
                return vec![];
            };
            let Some(tab) = ws.active_mut() else {
                return vec![];
            };
            let d = std::time::Duration::from_millis(duration_ms as u64);
            match result {
                Ok(view) => {
                    tab.execution.succeed(d);
                    tab.viewer.set_view(view, false);
                    state.focus = Focus::Results;
                    state.notice = Some(format!("Query ok in {d:.2?}"));
                }
                Err(e) => {
                    tab.execution.fail(d, e.clone());
                    tab.viewer.set_error(e.clone());
                    state.notice = Some(format!("Query failed: {e}"));
                }
            }
            vec![]
        }
    }
}

pub fn open_preview(state: &mut State) -> Vec<Effect> {
    let Some(ws) = &mut state.workspace else {
        return vec![];
    };
    let path = ws.explorer.selected.clone();

    let is_previewable = ws
        .explorer
        .node_at(&path)
        .map(|n| {
            matches!(
                n.node.kind,
                NodeKind::Table | NodeKind::View | NodeKind::Key
            )
        })
        .unwrap_or(false);
    if !is_previewable {
        return vec![];
    }

    let name_path = ws.explorer.name_path(&path);
    let title = name_path.last().cloned().unwrap_or_default();

    if ws.open_table_tab(name_path.clone(), title) {
        if let Some(tab) = ws.active_mut() {
            tab.viewer.begin();
            return vec![Effect::LoadPreview {
                name_path,
                limit: tab.viewer.limit,
                offset: 0,
            }];
        }
    }
    vec![]
}
