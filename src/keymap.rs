use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::action::Action;
use crate::state::{Focus, Screen, State};

pub fn map(state: &State, key: KeyEvent) -> Vec<Action> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

    match state.screen {
        Screen::Connections => map_connections(key),
        Screen::Workspace => map_workspace(state, key, ctrl),
    }
}

fn map_connections(key: KeyEvent) -> Vec<Action> {
    match key.code {
        KeyCode::Char('q') => vec![Action::Quit],
        KeyCode::Up | KeyCode::Char('k') => vec![Action::ConnectionMove(-1)],
        KeyCode::Down | KeyCode::Char('j') => vec![Action::ConnectionMove(1)],
        KeyCode::Enter => vec![Action::ConnectSelected],
        _ => vec![],
    }
}

fn map_workspace(state: &State, key: KeyEvent, ctrl: bool) -> Vec<Action> {
    if ctrl {
        match key.code {
            KeyCode::Char('t') => return vec![Action::NewQueryTab],
            KeyCode::Char('w') => return vec![Action::CloseTab],
            KeyCode::Tab => return vec![Action::CycleTab(1)],
            _ => {}
        }
    }

    match state.focus {
        Focus::Explorer => match key.code {
            KeyCode::Char('q') => vec![Action::Quit],
            KeyCode::Tab => vec![Action::FocusNext],
            KeyCode::Up | KeyCode::Char('k') => vec![Action::ExplorerMove(-1)],
            KeyCode::Down | KeyCode::Char('j') => vec![Action::ExplorerMove(1)],
            KeyCode::Enter => {
                let previewable = state
                    .workspace
                    .as_ref()
                    .and_then(|ws| ws.explorer.node_at(&ws.explorer.selected))
                    .map(|n| {
                        matches!(
                            n.node.kind,
                            crate::database::NodeKind::Table
                                | crate::database::NodeKind::View
                                | crate::database::NodeKind::Key
                        )
                    })
                    .unwrap_or(false);
                if previewable {
                    vec![Action::ToggleNode, Action::OpenPreview]
                } else {
                    vec![Action::ToggleNode]
                }
            }
            _ => vec![],
        },

        Focus::Editor => match key.code {
            KeyCode::Esc => vec![Action::FocusPrev],
            KeyCode::Enter if ctrl => vec![Action::ExecuteQuery],
            KeyCode::Enter => vec![Action::EditorNewline],
            KeyCode::Backspace => vec![Action::EditorBackspace],
            KeyCode::Up => vec![Action::EditorMoveUp],
            KeyCode::Down => vec![Action::EditorMoveDown],
            KeyCode::Left => vec![Action::EditorMoveLeft],
            KeyCode::Right => vec![Action::EditorMoveRight],
            KeyCode::Char(c) if !ctrl => vec![Action::EditorChar(c)],
            _ => vec![],
        },

        Focus::Results => match key.code {
            KeyCode::Char('q') => vec![Action::Quit],
            KeyCode::Tab | KeyCode::Esc => vec![Action::FocusNext],
            KeyCode::Up | KeyCode::Char('k') => vec![Action::ViewerMove(-1)],
            KeyCode::Down | KeyCode::Char('j') => vec![Action::ViewerMove(1)],
            KeyCode::PageDown => vec![Action::NextPage],
            KeyCode::PageUp => vec![Action::PrevPage],
            _ => vec![],
        },
    }
}
