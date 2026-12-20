//! Action handlers for the tabs domain, split out of the
//! `update()` dispatcher in `src/update.rs`.

use super::sync_focus_for_active_tab;
use crate::action::Action;
use crate::effect::Effect;
use crate::state::{Dialog, Focus, NoticeKind, State, TabKind};
use crate::storage::SavedQuery;

pub(super) fn handle(state: &mut State, action: Action) -> Option<Vec<Effect>> {
    match action {
        // ── Tabs ────────────────────────────────────────────
        Action::NewQueryTab => Some({
            if let Some(ws) = &mut state.workspace {
                ws.new_query_tab(&state.global_history);
                state.focus = Focus::Editor;
            }
            vec![]
        }),
        Action::CloseTab => Some({
            if let Some(ws) = &mut state.workspace {
                ws.close_tab();
                sync_focus_for_active_tab(state);
            }
            vec![]
        }),
        Action::CycleTab(d) => Some({
            if let Some(ws) = &mut state.workspace {
                ws.cycle_tab(d);
                sync_focus_for_active_tab(state);
            }
            vec![]
        }),
        Action::SwitchTab(idx) => Some({
            if let Some(ws) = &mut state.workspace
                && idx < ws.tabs.len()
            {
                ws.active_tab = idx;
                sync_focus_for_active_tab(state);
            }
            vec![]
        }),
        // ── Saved Queries ───────────────────────────────────
        Action::OpenSaveQueryPrompt => Some({
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return Some(vec![]);
            };
            if tab.kind != TabKind::Query {
                state.set_notice(NoticeKind::Info, "Open a query tab to save SQL");
                return Some(vec![]);
            }
            let sql = tab.editor.text();
            if sql.trim().is_empty() {
                state.set_notice(NoticeKind::Info, "Query is empty");
                return Some(vec![]);
            }
            state.dialog = Some(Dialog::SaveQueryPrompt {
                name: tab.title.clone(),
                sql,
                error: None,
            });
            vec![]
        }),
        Action::SaveQueryChar(c) => Some({
            if let Some(Dialog::SaveQueryPrompt { name, error, .. }) = &mut state.dialog {
                name.push(c);
                *error = None;
            }
            vec![]
        }),
        Action::SaveQueryBackspace => Some({
            if let Some(Dialog::SaveQueryPrompt { name, error, .. }) = &mut state.dialog {
                name.pop();
                *error = None;
            }
            vec![]
        }),
        Action::SaveQuerySubmit => Some({
            let (name, sql) = match &state.dialog {
                Some(Dialog::SaveQueryPrompt { name, sql, .. }) => {
                    (name.trim().to_string(), sql.clone())
                }
                _ => return Some(vec![]),
            };
            if name.is_empty() {
                if let Some(Dialog::SaveQueryPrompt { error, .. }) = &mut state.dialog {
                    *error = Some("Name is required".into());
                }
                return Some(vec![]);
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
        }),
        _ => None,
    }
}
