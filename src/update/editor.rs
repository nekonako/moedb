//! Action handlers for the editor domain, split out of the
//! `update()` dispatcher in `src/update.rs`.

use super::{
    auto_complete, completion_on_edit, completion_word, node_by_name_path, recompute_completion,
};
use crate::action::Action;
use crate::database::NodeKind;
use crate::effect::Effect;
use crate::state::explorer::{LoadState, TreeNode};
use crate::state::{NoticeKind, State};

pub(super) fn handle(state: &mut State, action: Action) -> Option<Vec<Effect>> {
    match action {
        // ── Editor ──────────────────────────────────────────
        Action::EditorChar(c) => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.insert_char(c);
            }
            auto_complete(state).into_iter().collect()
        }),
        Action::EditorInsertTab => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.insert_str("  ");
            }
            vec![]
        }),
        Action::EditorBackspace => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.backspace();
            }
            completion_on_edit(state).into_iter().collect()
        }),
        Action::EditorDelete => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.delete();
            }
            completion_on_edit(state).into_iter().collect()
        }),
        Action::EditorDeleteWordBack => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.delete_word_back();
            }
            vec![]
        }),
        Action::EditorKillLineStart => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.kill_to_line_start();
            }
            vec![]
        }),
        Action::EditorUndo | Action::EditorRedo => Some({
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
        }),
        // ── SQL Autocomplete ──────────────────────────────────
        Action::ToggleCompletion => Some({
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
                return Some(vec![]);
            }
            let fetch = recompute_completion(state);
            if let Some(ws) = state.workspace.as_mut()
                && !ws.completion.items.is_empty()
            {
                ws.completion.active = true;
                ws.completion.selected = 0;
            }
            fetch.into_iter().collect()
        }),
        Action::CompletionMove(delta) => Some({
            if let Some(ws) = state.workspace.as_mut() {
                ws.completion.move_selection(delta);
            }
            vec![]
        }),
        Action::CompletionAccept => Some({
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
        }),
        Action::CompletionClose => Some({
            let word = completion_word(state);
            if let Some(ws) = state.workspace.as_mut() {
                ws.completion.active = false;
                ws.completion.dismissed_word = Some(word);
            }
            vec![]
        }),
        Action::ColumnsLoaded {
            connection_name,
            name_path,
            children,
        } => Some({
            let Some(ws) = state.workspace.as_mut() else {
                return Some(vec![]);
            };
            if ws.connection_name != connection_name {
                return Some(vec![]);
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
                return Some(recompute_completion(state).into_iter().collect());
            }
            vec![]
        }),
        Action::SchemaLoadFailed {
            connection_name,
            name_path,
            error,
        } => Some({
            if let Some(ws) = state.workspace.as_mut()
                && ws.connection_name == connection_name
            {
                ws.completion.clear_fetching(&name_path);
                state.set_notice(
                    NoticeKind::Error,
                    format!("completion fetch failed: {error}"),
                );
            }
            vec![]
        }),
        Action::EditorNewline => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.insert_newline();
            }
            vec![]
        }),
        Action::EditorMoveUp => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_up();
            }
            vec![]
        }),
        Action::EditorMoveDown => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_down();
            }
            vec![]
        }),
        Action::EditorMoveLeft => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_left();
            }
            vec![]
        }),
        Action::EditorMoveRight => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_right();
            }
            vec![]
        }),
        Action::EditorMoveHome => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_home();
            }
            vec![]
        }),
        Action::EditorMoveEnd => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_end();
            }
            vec![]
        }),
        Action::EditorMoveWordLeft => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_word_left();
            }
            vec![]
        }),
        Action::EditorMoveWordRight => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.move_word_right();
            }
            vec![]
        }),
        Action::EditorPaste => Some({
            if let Some(clip) = state.clipboard.clone()
                && let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut())
            {
                t.editor.insert_str(&clip);
            }
            vec![]
        }),
        Action::EditorHistoryPrev => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.history_prev();
            }
            vec![]
        }),
        Action::EditorHistoryNext => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.editor.history_next();
            }
            vec![]
        }),
        _ => None,
    }
}
