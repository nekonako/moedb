//! Action handlers for the global domain, split out of the
//! `update()` dispatcher in `src/update.rs`.

use super::{build_palette_items, clamp_pct, execute_palette_target};
use crate::action::{Action, SplitDrag};
use crate::effect::Effect;
use crate::state::workspace::{EDITOR_PCT_RANGE, EXPLORER_PCT_RANGE};
use crate::state::{Dialog, Focus, PaletteState, Screen, State, TabKind};

pub(super) fn handle(state: &mut State, action: Action) -> Option<Vec<Effect>> {
    match action {
        Action::Quit => Some({
            state.app_state = crate::state::AppState::Quit;
            vec![]
        }),
        Action::Tick => Some({
            state.spinner_tick = state.spinner_tick.wrapping_add(1);
            if let Some(notice) = &mut state.notice {
                if notice.ttl_ticks <= 1 {
                    state.notice = None;
                } else {
                    notice.ttl_ticks -= 1;
                }
            }
            vec![]
        }),
        Action::ClearNotice => Some({
            state.notice = None;
            vec![]
        }),
        Action::SetPendingG => Some({
            state.pending_g = true;
            vec![]
        }),
        Action::ClearPendingG => Some({
            state.pending_g = false;
            vec![]
        }),
        Action::ToggleHelp => Some({
            if matches!(state.dialog, Some(Dialog::Help)) {
                state.dialog = None;
            } else {
                state.dialog = Some(Dialog::Help);
            }
            vec![]
        }),
        Action::CloseDialog => Some({
            state.dialog = None;
            vec![]
        }),
        // ── Command Palette ─────────────────────────────────
        Action::OpenCommandPalette => Some({
            let items = build_palette_items(state);
            state.dialog = Some(Dialog::CommandPalette(PaletteState::new(items)));
            vec![]
        }),
        Action::PaletteChar(c) => Some({
            if let Some(Dialog::CommandPalette(pal)) = &mut state.dialog {
                pal.query.push(c);
                pal.clamp_selection();
            }
            vec![]
        }),
        Action::PaletteBackspace => Some({
            if let Some(Dialog::CommandPalette(pal)) = &mut state.dialog {
                pal.query.pop();
                pal.clamp_selection();
            }
            vec![]
        }),
        Action::PaletteMove(d) => Some({
            if let Some(Dialog::CommandPalette(pal)) = &mut state.dialog {
                pal.move_selection(d);
            }
            vec![]
        }),
        Action::PaletteSubmit => Some({
            let target = match &state.dialog {
                Some(Dialog::CommandPalette(pal)) => pal.selected_item().map(|i| i.target.clone()),
                _ => None,
            };
            state.dialog = None;
            let Some(target) = target else {
                return Some(vec![]);
            };
            execute_palette_target(state, target)
        }),
        // ── Layout & Focus ──────────────────────────────────
        Action::FocusSet(focus) => Some({
            if focus == Focus::Explorer
                && let Some(ws) = &mut state.workspace
            {
                ws.show_explorer = true;
            }
            state.focus = focus;
            vec![]
        }),
        Action::FocusNext => Some({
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
        }),
        Action::FocusPrev => Some({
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
        }),
        Action::ToggleSidebar => Some({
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
        }),
        Action::ToggleZoom => Some({
            if let Some(ws) = &mut state.workspace {
                ws.zoomed = !ws.zoomed;
            }
            vec![]
        }),
        Action::ResizeExplorer(delta) => Some({
            if let Some(ws) = &mut state.workspace {
                ws.explorer_pct = clamp_pct(
                    i64::from(ws.explorer_pct) + delta as i64,
                    EXPLORER_PCT_RANGE,
                );
            }
            vec![]
        }),
        Action::ResizeEditor(delta) => Some({
            if let Some(ws) = &mut state.workspace {
                ws.editor_pct =
                    clamp_pct(i64::from(ws.editor_pct) + delta as i64, EDITOR_PCT_RANGE);
            }
            vec![]
        }),
        Action::BeginSplitDrag(target) => Some({
            state.drag_split = Some(target);
            vec![]
        }),
        Action::SplitDragMove(pct) => Some(match state.drag_split {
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
        }),
        Action::EndSplitDrag => Some({
            state.drag_split = None;
            vec![]
        }),
        Action::OpenConnectionsScreen => Some({
            state.screen = Screen::Connections;
            state.dialog = None;
            vec![]
        }),
        _ => None,
    }
}
