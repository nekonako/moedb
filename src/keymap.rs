use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::action::Action;
use crate::state::{Dialog, Focus, Screen, State, TabKind};

pub fn map(state: &State, key: KeyEvent) -> Vec<Action> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);

    if ctrl && matches!(key.code, KeyCode::Char('c')) {
        return vec![Action::Quit];
    }

    if let Some(dialog) = &state.dialog {
        return map_dialog(dialog, key, ctrl);
    }

    // Global Command Palette (`Ctrl+K`)
    if ctrl && matches!(key.code, KeyCode::Char('k')) {
        return vec![Action::OpenCommandPalette];
    }

    match state.screen {
        Screen::Connections => map_connections(state, key, ctrl),
        Screen::Workspace => map_workspace(state, key, ctrl, alt, shift),
    }
}

fn map_dialog(dialog: &Dialog, key: KeyEvent, ctrl: bool) -> Vec<Action> {
    match dialog {
        Dialog::ModeSwitchConfirm { .. } => match key.code {
            KeyCode::Enter => vec![Action::ConfirmModeSwitch],
            KeyCode::Esc => vec![Action::CloseDialog],
            _ => vec![],
        },

        Dialog::Help => match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') | KeyCode::Enter => {
                vec![Action::CloseDialog]
            }
            _ => vec![],
        },

        Dialog::CommandPalette(_) => match key.code {
            KeyCode::Esc => vec![Action::CloseDialog],
            KeyCode::Enter => vec![Action::PaletteSubmit],
            KeyCode::Up => vec![Action::PaletteMove(-1)],
            KeyCode::Down => vec![Action::PaletteMove(1)],
            KeyCode::Char('p') if ctrl => vec![Action::PaletteMove(-1)],
            KeyCode::Char('n') if ctrl => vec![Action::PaletteMove(1)],
            KeyCode::Backspace => vec![Action::PaletteBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::PaletteChar(c)],
            _ => vec![],
        },

        Dialog::ProjectForm { .. } => match key.code {
            KeyCode::Esc => vec![Action::CloseDialog],
            KeyCode::Enter => vec![Action::FormSubmit],
            KeyCode::Backspace => vec![Action::FormBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::FormChar(c)],
            _ => vec![],
        },

        Dialog::DeleteProjectConfirm { .. } => match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                vec![Action::ConfirmDeleteProject]
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc | KeyCode::Char('q') => {
                vec![Action::CloseDialog]
            }
            _ => vec![],
        },

        Dialog::DeleteConfirm { .. } => match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                vec![Action::ConfirmDeleteConnection]
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc | KeyCode::Char('q') => {
                vec![Action::CloseDialog]
            }
            _ => vec![],
        },

        Dialog::DeleteRowConfirm { .. } => match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                vec![Action::DeleteRowConfirm]
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc | KeyCode::Char('q') => {
                vec![Action::CloseDialog]
            }
            _ => vec![],
        },

        Dialog::ConfirmDestructiveSql { .. } => match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => vec![Action::ConfirmDestructiveSql],
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc | KeyCode::Char('q') => {
                vec![Action::CloseDialog]
            }
            _ => vec![],
        },

        Dialog::ConnectionForm(_) => match key.code {
            KeyCode::Esc => vec![Action::CloseDialog],
            KeyCode::Tab | KeyCode::Down => vec![Action::FormFieldMove(1)],
            KeyCode::BackTab | KeyCode::Up => vec![Action::FormFieldMove(-1)],
            KeyCode::Char('u') if ctrl => vec![Action::FormClearField],
            KeyCode::Char('l') if ctrl => vec![Action::OpenUrlImport],
            KeyCode::Left => vec![Action::FormCycleDriver(-1)],
            KeyCode::Right => vec![Action::FormCycleDriver(1)],
            KeyCode::Enter => vec![Action::FormSubmit],
            KeyCode::Backspace => vec![Action::FormBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::FormChar(c)],
            _ => vec![],
        },

        Dialog::UrlImportPrompt { .. } => match key.code {
            KeyCode::Esc => vec![Action::OpenNewConnection],
            KeyCode::Enter => vec![Action::UrlImportSubmit],
            KeyCode::Backspace => vec![Action::UrlImportBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::UrlImportChar(c)],
            _ => vec![],
        },

        Dialog::Inspect { .. } => match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter => vec![Action::CloseDialog],
            KeyCode::Down | KeyCode::Char('j') => vec![Action::InspectScroll(1)],
            KeyCode::Up | KeyCode::Char('k') => vec![Action::InspectScroll(-1)],
            KeyCode::PageDown => vec![Action::InspectScroll(10)],
            KeyCode::PageUp => vec![Action::InspectScroll(-10)],
            KeyCode::Char('d') if ctrl => vec![Action::InspectScroll(10)],
            KeyCode::Char('u') if ctrl => vec![Action::InspectScroll(-10)],
            _ => vec![],
        },

        Dialog::ExportPrompt { .. } => match key.code {
            KeyCode::Esc => vec![Action::CloseDialog],
            KeyCode::Enter => vec![Action::ExportSubmit],
            KeyCode::Backspace => vec![Action::ExportBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::ExportChar(c)],
            _ => vec![],
        },

        Dialog::SaveQueryPrompt { .. } => match key.code {
            KeyCode::Esc => vec![Action::CloseDialog],
            KeyCode::Enter => vec![Action::SaveQuerySubmit],
            KeyCode::Backspace => vec![Action::SaveQueryBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::SaveQueryChar(c)],
            _ => vec![],
        },

        Dialog::FilterPrompt { .. } => match key.code {
            KeyCode::Esc => vec![Action::CloseDialog],
            KeyCode::Enter => vec![Action::FilterApply],
            KeyCode::Backspace => vec![Action::FilterBackspace],
            KeyCode::Char('u') if ctrl => vec![Action::FilterClear],
            KeyCode::Char(c) if !ctrl => vec![Action::FilterChar(c)],
            _ => vec![],
        },

        Dialog::EditCell { .. } => match key.code {
            KeyCode::Esc => vec![Action::CloseDialog],
            KeyCode::Enter => vec![Action::EditCellSubmit],
            KeyCode::Char('n') if ctrl => vec![Action::EditCellToggleNull],
            KeyCode::Backspace => vec![Action::EditCellBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::EditCellChar(c)],
            _ => vec![],
        },

        Dialog::InsertRow { .. } => match key.code {
            KeyCode::Esc => vec![Action::CloseDialog],
            KeyCode::Enter => vec![Action::InsertRowSubmit],
            KeyCode::Tab => vec![Action::InsertRowNextField],
            KeyCode::BackTab => vec![Action::InsertRowPrevField],
            KeyCode::Char('n') if ctrl => vec![Action::InsertRowToggleNull],
            KeyCode::Backspace => vec![Action::InsertRowBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::InsertRowChar(c)],
            _ => vec![],
        },
    }
}

fn map_connections(state: &State, key: KeyEvent, ctrl: bool) -> Vec<Action> {
    if state.pending_g {
        return match key.code {
            KeyCode::Char('g') => vec![Action::TreeJumpTop],
            _ => vec![Action::ClearPendingG],
        };
    }

    match key.code {
        KeyCode::Char('q') => vec![Action::Quit],
        KeyCode::Char('?') => vec![Action::ToggleHelp],
        KeyCode::Char(':') => vec![Action::OpenCommandPalette],
        KeyCode::Esc => vec![Action::ClearNotice],
        KeyCode::Up | KeyCode::Char('k') => vec![Action::TreeMove(-1)],
        KeyCode::Down | KeyCode::Char('j') => vec![Action::TreeMove(1)],
        KeyCode::Home => vec![Action::TreeJumpTop],
        KeyCode::End | KeyCode::Char('G') => vec![Action::TreeJumpBottom],
        KeyCode::Char('g') if !ctrl => vec![Action::SetPendingG],
        // Enter: fold-toggle on a project row, connect on a connection row.
        KeyCode::Enter => vec![Action::TreeActivate],
        KeyCode::Char(' ') | KeyCode::Tab => vec![Action::TreeToggle],
        // 'a'/'n': new connection in the selected project.
        KeyCode::Char('a') | KeyCode::Char('n') => vec![Action::OpenNewConnection],
        // 'p': new project.
        KeyCode::Char('p') => vec![Action::OpenNewProject],
        KeyCode::Char('u') => vec![Action::OpenUrlImport],
        // Context-sensitive (see Action::TreeEdit / TreeDelete).
        KeyCode::Char('e') => vec![Action::TreeEdit],
        KeyCode::Char('d') | KeyCode::Delete => vec![Action::TreeDelete],
        _ => vec![],
    }
}

fn map_workspace(state: &State, key: KeyEvent, ctrl: bool, alt: bool, shift: bool) -> Vec<Action> {
    if state.focus == Focus::Explorer
        && state
            .workspace
            .as_ref()
            .map(|w| w.explorer.searching)
            .unwrap_or(false)
    {
        return match key.code {
            KeyCode::Esc => vec![Action::ExplorerClearSearch],
            KeyCode::Enter => vec![Action::ExplorerFinishSearch],
            KeyCode::Backspace => vec![Action::ExplorerSearchBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::ExplorerSearchChar(c)],
            _ => vec![],
        };
    }

    if state.focus == Focus::Results
        && state
            .workspace
            .as_ref()
            .and_then(|w| w.active())
            .map(|t| t.viewer.searching)
            .unwrap_or(false)
    {
        return match key.code {
            KeyCode::Esc => vec![Action::ViewerClearSearch],
            KeyCode::Enter => vec![Action::ViewerFinishSearch],
            KeyCode::Backspace => vec![Action::ViewerSearchBackspace],
            KeyCode::Char(c) if !ctrl => vec![Action::ViewerSearchChar(c)],
            _ => vec![],
        };
    }

    // Global workspace ctrl/function shortcuts (available in ALL panels)
    if ctrl {
        match key.code {
            KeyCode::Char('t') => return vec![Action::NewQueryTab],
            KeyCode::Char('w') => return vec![Action::CloseTab],
            KeyCode::Char('b') => return vec![Action::ToggleSidebar],
            KeyCode::Char('s') => return vec![Action::OpenSaveQueryPrompt],
            KeyCode::Char('x') => return vec![Action::CancelQuery],
            KeyCode::Char('o') => return vec![Action::CycleConnection(1)],
            KeyCode::Tab => return vec![Action::CycleTab(1)],
            KeyCode::BackTab => return vec![Action::CycleTab(-1)],
            // Panel resizing: horizontal arrows resize the explorer sidebar,
            // vertical arrows grow/shrink the editor (results take the rest).
            KeyCode::Left => return vec![Action::ResizeExplorer(-2)],
            KeyCode::Right => return vec![Action::ResizeExplorer(2)],
            KeyCode::Up => return vec![Action::ResizeEditor(2)],
            KeyCode::Down => return vec![Action::ResizeEditor(-2)],
            _ => {}
        }
    }
    match key.code {
        KeyCode::F(5) if shift => return vec![Action::ExecuteQuery { run_all: true }],
        KeyCode::F(5) => return vec![Action::ExecuteQuery { run_all: false }],
        KeyCode::F(6) => return vec![Action::CancelQuery],
        KeyCode::F(7) => return vec![Action::ExplainAnalyze],
        _ => {}
    }

    match state.focus {
        Focus::Editor => map_editor(state, key, ctrl, alt),
        Focus::Explorer => map_explorer(state, key, ctrl),
        Focus::Results => map_results(state, key, ctrl),
    }
}

fn map_editor(state: &State, key: KeyEvent, ctrl: bool, alt: bool) -> Vec<Action> {
    // While the completion popup is visible, its navigation/accept keys win
    // over the editor. Any other character falls through to normal editing,
    // which live-filters the popup via the EditorChar pipeline.
    if state
        .workspace
        .as_ref()
        .map(|w| w.completion.visible())
        .unwrap_or(false)
    {
        let actions = match key.code {
            KeyCode::Esc => vec![Action::CompletionClose],
            KeyCode::Enter => vec![Action::CompletionAccept],
            KeyCode::Tab => vec![Action::CompletionMove(1)],
            KeyCode::BackTab => vec![Action::CompletionMove(-1)],
            KeyCode::Down => vec![Action::CompletionMove(1)],
            KeyCode::Up => vec![Action::CompletionMove(-1)],
            KeyCode::PageDown => vec![Action::CompletionMove(5)],
            KeyCode::PageUp => vec![Action::CompletionMove(-5)],
            KeyCode::Char('n') if ctrl => vec![Action::CompletionMove(1)],
            KeyCode::Char('p') if ctrl => vec![Action::CompletionMove(-1)],
            KeyCode::Char('e') if alt => vec![Action::CompletionAccept],
            KeyCode::Char(' ') if ctrl => vec![Action::CompletionAccept],
            _ => vec![],
        };
        if !actions.is_empty() {
            return actions;
        }
    }
    match key.code {
        KeyCode::Char(' ') if ctrl => vec![Action::ToggleCompletion],
        KeyCode::Esc => vec![Action::FocusNext],
        KeyCode::Enter if alt => vec![Action::ExecuteQuery { run_all: true }],
        KeyCode::Char('r') if ctrl => vec![Action::ExecuteQuery { run_all: false }],
        KeyCode::Enter => vec![Action::EditorNewline],
        KeyCode::Tab => vec![Action::EditorInsertTab],
        KeyCode::BackTab => vec![Action::FocusPrev],
        KeyCode::Backspace if alt => vec![Action::EditorDeleteWordBack],
        KeyCode::Backspace => vec![Action::EditorBackspace],
        KeyCode::Delete => vec![Action::EditorDelete],
        KeyCode::Char('u') if ctrl => vec![Action::EditorKillLineStart],
        KeyCode::Char('z') if ctrl => vec![Action::EditorUndo],
        KeyCode::Char('y') if ctrl => vec![Action::EditorRedo],
        KeyCode::Char('Z') if ctrl => vec![Action::EditorRedo],
        KeyCode::Char('a') if ctrl => vec![Action::EditorMoveHome],
        KeyCode::Char('e') if ctrl => vec![Action::EditorMoveEnd],
        KeyCode::Char('v') if ctrl => vec![Action::EditorPaste],
        KeyCode::Char('p') if ctrl => vec![Action::EditorHistoryPrev],
        KeyCode::Char('n') if ctrl => vec![Action::EditorHistoryNext],
        // Word-wise movement via Alt; Ctrl+Left/Right is reserved for the
        // global explorer-resize shortcut.
        KeyCode::Left if alt => vec![Action::EditorMoveWordLeft],
        KeyCode::Right if alt => vec![Action::EditorMoveWordRight],
        KeyCode::Up if alt => vec![Action::EditorHistoryPrev],
        KeyCode::Down if alt => vec![Action::EditorHistoryNext],
        KeyCode::Up => vec![Action::EditorMoveUp],
        KeyCode::Down => vec![Action::EditorMoveDown],
        KeyCode::Left => vec![Action::EditorMoveLeft],
        KeyCode::Right => vec![Action::EditorMoveRight],
        KeyCode::Home => vec![Action::EditorMoveHome],
        KeyCode::End => vec![Action::EditorMoveEnd],
        KeyCode::Char(c) if !ctrl && !alt => vec![Action::EditorChar(c)],
        _ => vec![],
    }
}

fn map_explorer(state: &State, key: KeyEvent, ctrl: bool) -> Vec<Action> {
    if state.pending_g {
        return match key.code {
            KeyCode::Char('g') => vec![Action::ExplorerJumpTop],
            _ => vec![Action::ClearPendingG],
        };
    }

    if let Some(global) = map_normal_global(state, key, ctrl) {
        return global;
    }

    match key.code {
        KeyCode::Up | KeyCode::Char('k') => vec![Action::ExplorerMove(-1)],
        KeyCode::Down | KeyCode::Char('j') => vec![Action::ExplorerMove(1)],
        KeyCode::Char('d') if ctrl => vec![Action::ExplorerMove(10)],
        KeyCode::Char('u') if ctrl => vec![Action::ExplorerMove(-10)],
        KeyCode::PageDown => vec![Action::ExplorerMove(15)],
        KeyCode::PageUp => vec![Action::ExplorerMove(-15)],
        KeyCode::Home => vec![Action::ExplorerJumpTop],
        KeyCode::End | KeyCode::Char('G') => vec![Action::ExplorerJumpBottom],
        KeyCode::Char('g') => vec![Action::SetPendingG],
        KeyCode::Right | KeyCode::Char('l') => vec![Action::ExplorerExpand],
        KeyCode::Left | KeyCode::Char('h') => vec![Action::ExplorerCollapse],
        KeyCode::Char(' ') => vec![Action::ExplorerToggle],
        KeyCode::Enter => {
            let is_previewable = state
                .workspace
                .as_ref()
                .and_then(|ws| ws.explorer.node_at(&ws.explorer.selected))
                .map(|n| n.node.kind.is_previewable())
                .unwrap_or(false);
            if is_previewable {
                vec![Action::OpenPreview]
            } else {
                vec![Action::ExplorerToggle]
            }
        }
        KeyCode::Char('i') => vec![Action::ExplorerDescribe],
        KeyCode::Char('s') => vec![Action::ExplorerOpenSampleQuery],
        KeyCode::Char('y') => vec![Action::ExplorerYankName],
        KeyCode::Char('r') => vec![Action::ExplorerRefresh],
        KeyCode::Char('/') => vec![Action::ExplorerStartSearch],
        KeyCode::Esc => {
            if state
                .workspace
                .as_ref()
                .map(|w| !w.explorer.search.is_empty())
                .unwrap_or(false)
            {
                vec![Action::ExplorerClearSearch]
            } else if state.workspace.as_ref().map(|w| w.zoomed).unwrap_or(false) {
                vec![Action::ToggleZoom]
            } else {
                vec![Action::ClearNotice]
            }
        }
        _ => vec![],
    }
}

fn map_results(state: &State, key: KeyEvent, ctrl: bool) -> Vec<Action> {
    if state.pending_g {
        return match key.code {
            KeyCode::Char('g') => vec![Action::ViewerJumpTop],
            KeyCode::Char('d') => vec![Action::JumpForeignKey],
            _ => vec![Action::ClearPendingG],
        };
    }

    if let Some(global) = map_normal_global(state, key, ctrl) {
        return global;
    }

    let active_kind = state
        .workspace
        .as_ref()
        .and_then(|w| w.active().map(|t| t.kind));

    match key.code {
        KeyCode::Up | KeyCode::Char('k') => vec![Action::ViewerMoveRow(-1)],
        KeyCode::Down | KeyCode::Char('j') => vec![Action::ViewerMoveRow(1)],
        KeyCode::Left | KeyCode::Char('h') => vec![Action::ViewerMoveCol(-1)],
        KeyCode::Right | KeyCode::Char('l') => vec![Action::ViewerMoveCol(1)],
        KeyCode::Char('d') if ctrl => vec![Action::ViewerMoveRow(15)],
        KeyCode::Char('u') if ctrl => vec![Action::ViewerMoveRow(-15)],
        KeyCode::Home => vec![Action::ViewerJumpTop],
        KeyCode::End | KeyCode::Char('G') => vec![Action::ViewerJumpBottom],
        KeyCode::Char('0') => vec![Action::ViewerJumpFirstCol],
        KeyCode::Char('$') => vec![Action::ViewerJumpLastCol],
        KeyCode::Char('<') => vec![Action::ViewerResizeCol(-4)],
        KeyCode::Char('>') => vec![Action::ViewerResizeCol(4)],
        KeyCode::Char('=') => vec![Action::ViewerResetColWidth],
        KeyCode::Char('F') => vec![Action::ViewerToggleFreezeCol],
        KeyCode::Char('g') => vec![Action::SetPendingG],
        KeyCode::PageDown | KeyCode::Char('n') => vec![Action::NextPage],
        KeyCode::PageUp | KeyCode::Char('p') => vec![Action::PrevPage],
        KeyCode::Enter | KeyCode::Char('v') => vec![Action::InspectCell],
        KeyCode::Char('V') => vec![Action::InspectRow],
        KeyCode::Char('E') => vec![Action::OpenEditCell],
        KeyCode::Char('D') => vec![Action::OpenDeleteRow],
        KeyCode::Char('o') => vec![Action::CycleSort],
        KeyCode::Char('f') => vec![Action::OpenFilterPrompt],
        KeyCode::Char('/') => vec![Action::ViewerStartSearch],
        KeyCode::Char('r') => vec![Action::RefreshActiveTab],
        KeyCode::Char('e') => vec![Action::EditTableAsQuery],
        KeyCode::Char('y') => vec![Action::YankCell],
        KeyCode::Char('Y') => vec![Action::YankRow],
        KeyCode::Char('x') => vec![Action::OpenExportPrompt],
        KeyCode::Char('i') => match active_kind {
            Some(TabKind::Query) => vec![Action::FocusSet(Focus::Editor)],
            // Table preview tabs: open the insert-row form.
            _ => vec![Action::OpenInsertRow],
        },
        KeyCode::Esc => {
            let has_search = state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .map(|t| !t.viewer.search.is_empty())
                .unwrap_or(false);
            if has_search {
                vec![Action::ViewerClearSearch]
            } else if state.workspace.as_ref().map(|w| w.zoomed).unwrap_or(false) {
                vec![Action::ToggleZoom]
            } else {
                vec![Action::ClearNotice]
            }
        }
        _ => vec![],
    }
}

fn map_normal_global(state: &State, key: KeyEvent, ctrl: bool) -> Option<Vec<Action>> {
    if ctrl {
        return None;
    }
    let actions = match key.code {
        KeyCode::Char('q') => vec![Action::Quit],
        KeyCode::Char('?') => vec![Action::ToggleHelp],
        KeyCode::Char(':') => vec![Action::OpenCommandPalette],
        KeyCode::Tab => vec![Action::FocusNext],
        KeyCode::BackTab => vec![Action::FocusPrev],
        KeyCode::Char('1') => vec![Action::FocusSet(Focus::Explorer)],
        KeyCode::Char('2') => {
            let has_editor = state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .map(|t| t.kind == TabKind::Query)
                .unwrap_or(false);
            if has_editor {
                vec![Action::FocusSet(Focus::Editor)]
            } else {
                vec![]
            }
        }
        KeyCode::Char('3') => vec![Action::FocusSet(Focus::Results)],
        KeyCode::Char('b') => vec![Action::ToggleSidebar],
        KeyCode::Char('z') => vec![Action::ToggleZoom],
        KeyCode::Char('t') => vec![Action::NewQueryTab],
        KeyCode::Char('R') => vec![Action::SetMode(crate::mode::DbMode::ReadOnly)],
        KeyCode::Char('W') => vec![Action::SetMode(crate::mode::DbMode::ReadWrite)],
        KeyCode::Char('M') => vec![Action::OpenConnectionsScreen],
        KeyCode::Char(']') | KeyCode::Char('}') => vec![Action::CycleTab(1)],
        KeyCode::Char('[') | KeyCode::Char('{') => vec![Action::CycleTab(-1)],
        KeyCode::Char('C') => vec![Action::Disconnect],
        _ => return None,
    };
    Some(actions)
}
