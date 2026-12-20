//! Action handlers for the explorer domain, split out of the
//! `update()` dispatcher in `src/update.rs`.

use super::{expand_node, open_info};
use crate::action::Action;
use crate::database::NodeKind;
use crate::database::adapters::postgres::projection::quote_ident;
use crate::effect::Effect;
use crate::state::explorer::{LoadState, TreeNode};
use crate::state::{Focus, NoticeKind, State};

pub(super) fn handle(state: &mut State, action: Action) -> Option<Vec<Effect>> {
    match action {
        // ── Explorer ────────────────────────────────────────
        Action::ExplorerMove(d) => Some({
            if let Some(ws) = &mut state.workspace {
                ws.explorer.move_selection(d);
            }
            vec![]
        }),
        Action::ExplorerJumpTop => Some({
            if let Some(ws) = &mut state.workspace {
                ws.explorer.jump_top();
            }
            vec![]
        }),
        Action::ExplorerJumpBottom => Some({
            if let Some(ws) = &mut state.workspace {
                ws.explorer.jump_bottom();
            }
            vec![]
        }),
        Action::ExplorerExpand => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let path = ws.explorer.selected.clone();
            let conn = ws.connection_name.clone();
            let Some(node) = ws.explorer.node_at_mut(&path) else {
                return Some(vec![]);
            };
            if !node.node.has_children {
                return Some(vec![]);
            }
            if node.expanded {
                if !node.children.is_empty() {
                    let mut next = path;
                    next.push(0);
                    ws.explorer.selected = next;
                }
                return Some(vec![]);
            }
            expand_node(ws, &path, &conn)
        }),
        Action::ExplorerCollapse => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let path = ws.explorer.selected.clone();
            if let Some(node) = ws.explorer.node_at_mut(&path)
                && node.expanded
                && !path.is_empty()
            {
                node.expanded = false;
                return Some(vec![]);
            }
            ws.explorer.select_parent();
            vec![]
        }),
        Action::ExplorerToggle => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let path = ws.explorer.selected.clone();
            let conn = ws.connection_name.clone();
            let Some(node) = ws.explorer.node_at_mut(&path) else {
                return Some(vec![]);
            };
            if !node.node.has_children {
                return Some(vec![]);
            }
            if node.expanded {
                node.expanded = false;
                vec![]
            } else {
                expand_node(ws, &path, &conn)
            }
        }),
        Action::ExplorerRefresh => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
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
        }),
        Action::ExplorerStartSearch => Some({
            if let Some(ws) = &mut state.workspace {
                ws.explorer.searching = true;
            }
            vec![]
        }),
        Action::ExplorerFinishSearch => Some({
            if let Some(ws) = &mut state.workspace {
                ws.explorer.searching = false;
            }
            vec![]
        }),
        Action::ExplorerSearchChar(c) => Some({
            if let Some(ws) = &mut state.workspace {
                ws.explorer.search.push(c);
                ws.explorer.clamp_selection();
            }
            vec![]
        }),
        Action::ExplorerSearchBackspace => Some({
            if let Some(ws) = &mut state.workspace {
                ws.explorer.search.pop();
                ws.explorer.clamp_selection();
            }
            vec![]
        }),
        Action::ExplorerClearSearch => Some({
            if let Some(ws) = &mut state.workspace {
                ws.explorer.searching = false;
                ws.explorer.search.clear();
                ws.explorer.clamp_selection();
            }
            vec![]
        }),
        Action::ExplorerDescribe => Some(open_info(state)),
        Action::ExplorerOpenSampleQuery => Some({
            let Some(ws) = &state.workspace else {
                return Some(vec![]);
            };
            let path = ws.explorer.selected.clone();
            let is_table = ws
                .explorer
                .node_at(&path)
                .map(|n| n.node.kind.is_previewable())
                .unwrap_or(false);
            if !is_table {
                return Some(vec![]);
            }
            let name_path = ws.explorer.name_path(&path);
            let title = format!("sql:{}", name_path.last().cloned().unwrap_or_default());
            vec![Effect::BuildSampleQuery {
                connection_name: ws.connection_name.clone(),
                name_path,
                title,
                limit: 50,
            }]
        }),
        Action::SampleQueryReady {
            connection_name,
            title,
            sql,
        } => Some({
            if let Some(ws) = &mut state.workspace {
                ws.new_query_tab_with_sql(connection_name, title, &sql, &state.global_history);
                state.focus = Focus::Editor;
            }
            vec![]
        }),
        Action::ExplorerYankName => Some({
            let text = state.workspace.as_ref().and_then(|ws| {
                let node = ws.explorer.node_at(&ws.explorer.selected)?;
                let names = ws.explorer.name_path(&ws.explorer.selected);
                match node.node.kind {
                    NodeKind::Table | NodeKind::View => Some(
                        names
                            .iter()
                            .map(|n| quote_ident(n))
                            .collect::<Vec<_>>()
                            .join("."),
                    ),
                    NodeKind::Column | NodeKind::Schema | NodeKind::Field | NodeKind::Key => {
                        Some(quote_ident(&node.node.name))
                    }
                    NodeKind::Group => Some(node.node.name.clone()),
                }
            });
            if let Some(t) = text {
                state.clipboard = Some(t.clone());
                state.set_notice(NoticeKind::Success, format!("Copied: {t}"));
                return Some(vec![Effect::CopyToClipboard { text: t }]);
            }
            vec![]
        }),
        Action::ChildrenLoaded {
            connection_name,
            path,
            name_path,
            children,
        } => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            if ws.connection_name != connection_name {
                return Some(vec![]);
            }
            // Keep the autocomplete schema cache in sync with every explorer load.
            ws.schema_cache.populate_from_nodes(&name_path, &children);
            let Some(node) = ws.explorer.node_at_mut(&path) else {
                return Some(vec![]);
            };
            node.children = children.into_iter().map(TreeNode::from_node).collect();
            node.load_state = LoadState::Loaded;
            node.expanded = true;
            ws.explorer.clamp_selection();
            vec![]
        }),
        Action::ChildrenFailed {
            connection_name,
            path,
            error,
        } => Some({
            if let Some(ws) = &mut state.workspace
                && ws.connection_name == connection_name
                && let Some(node) = ws.explorer.node_at_mut(&path)
            {
                node.load_state = LoadState::Unloaded;
                node.expanded = false;
            }
            state.set_notice(NoticeKind::Error, format!("Load failed: {error}"));
            vec![]
        }),
        _ => None,
    }
}
