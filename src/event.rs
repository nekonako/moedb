use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::{App, AppState, Dialog, Focus, Screen};

pub fn handle_event(app: &mut App, key: KeyEvent) {
    // Search mode captures keyboard input.
    if app.screen == Screen::Workspace && app.explorer.searching {
        handle_search(app, key);
        return;
    }

    match app.dialog {
        Dialog::Editor => {
            handle_editor(app, key);
            return;
        }

        Dialog::ConfirmDelete => {
            match key.code {
                KeyCode::Char('y') => app.confirm_delete(),
                KeyCode::Char('n') | KeyCode::Esc => {
                    app.dialog = Dialog::None;
                }
                _ => {}
            }

            return;
        }

        Dialog::None => {}
    }

    // Handle query execution before forwarding keys to the editor.
    if app.screen == Screen::Workspace
        && app.focus == Focus::Query
        && key.code == KeyCode::Enter
        && key.modifiers.contains(KeyModifiers::CONTROL)
    {
        app.execute_query();
        return;
    }

    if app.screen == Screen::Workspace && app.focus == Focus::Query {
        handle_query_editor(app, key);
        return;
    }

    match key.code {
        KeyCode::Char('q') => {
            app.state = AppState::Quit;
        }

        KeyCode::Esc => match app.screen {
            Screen::Connections => {}
            Screen::Workspace => {
                app.back_to_connections();
            }
        },

        _ => match app.screen {
            Screen::Connections => {
                handle_connections(app, key);
            }
            Screen::Workspace => {
                handle_workspace(app, key);
            }
        },
    }
}

fn handle_connections(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => {
            app.selected_connection = app.selected_connection.saturating_sub(1);
        }

        KeyCode::Down | KeyCode::Char('j') => {
            if !app.connection_names.is_empty() {
                app.selected_connection =
                    (app.selected_connection + 1).min(app.connection_names.len() - 1);
            }
        }

        KeyCode::Char('n') => app.create_connection(),
        KeyCode::Char('e') => app.edit_connection(),
        KeyCode::Char('d') => app.delete_connection(),
        KeyCode::Enter => {
            if let Err(error) = app.connect_selected() {
                app.notice = Some(format!("Connection failed: {error}"));
            }
        }
        _ => {}
    }
}

fn handle_workspace(app: &mut App, key: KeyEvent) {
    if app.focus == Focus::Data && handle_data_viewer(app, key) {
        return;
    }

    match key.code {
        KeyCode::Tab => {
            app.focus = match app.focus {
                Focus::Explorer => Focus::Query,
                Focus::Query => Focus::Data,
                Focus::Data => Focus::Explorer,
                Focus::Connections => Focus::Explorer,
            };
        }

        KeyCode::BackTab => {
            app.focus = match app.focus {
                Focus::Explorer => Focus::Data,
                Focus::Query => Focus::Explorer,
                Focus::Data => Focus::Query,
                Focus::Connections => Focus::Explorer,
            };
        }

        KeyCode::Char('/') if app.focus == Focus::Explorer => {
            app.explorer.begin_search();
        }

        KeyCode::Up | KeyCode::Char('k') => match app.focus {
            Focus::Explorer => app.explorer.move_selection(-1),
            Focus::Data => {
                app.data_viewer.selected_row = app.data_viewer.selected_row.saturating_sub(1);
            }
            Focus::Connections | Focus::Query => {}
        },

        KeyCode::Down | KeyCode::Char('j') => match app.focus {
            Focus::Explorer => app.explorer.move_selection(1),
            Focus::Data => {
                if let Some(result) = &app.data_viewer.result {
                    if !result.rows.is_empty() {
                        app.data_viewer.selected_row =
                            (app.data_viewer.selected_row + 1).min(result.rows.len() - 1);
                    }
                }
            }
            Focus::Connections | Focus::Query => {}
        },

        KeyCode::Char(' ') if app.focus == Focus::Explorer => {
            expand_selected(app);
        }

        KeyCode::Backspace if app.focus == Focus::Explorer => {
            app.explorer.select_parent();
        }

        KeyCode::Enter if app.focus == Focus::Explorer => {
            if let Some(table) = app.explorer.selected_table_ref() {
                app.data_viewer.select_table(table);
                app.focus = Focus::Data;
                app.load_table_data();
            } else {
                expand_selected(app);
            }
        }

        KeyCode::Right if app.focus == Focus::Explorer => {
            expand_selected(app);
        }

        KeyCode::Left if app.focus == Focus::Explorer => {
            let node = app.explorer.selected_node();

            if node.is_some_and(|node| node.expanded) {
                app.explorer.toggle_selected();
            } else {
                app.explorer.select_parent();
            }
        }

        _ => {}
    }
}

fn handle_search(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc | KeyCode::Enter => {
            app.explorer.end_search();
        }
        KeyCode::Backspace => app.explorer.pop_search(),
        KeyCode::Char(character) => app.explorer.push_search(character),
        KeyCode::Up => app.explorer.move_selection(-1),
        KeyCode::Down => app.explorer.move_selection(1),
        _ => {}
    }
}

fn handle_editor(app: &mut App, key: KeyEvent) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('s') {
        app.save_editor();
        return;
    }

    match key.code {
        KeyCode::Esc => {
            app.dialog = Dialog::None;
            app.notice = None;
        }

        KeyCode::Tab | KeyCode::Down => {
            let field_count = app.editor.fields().len();
            app.editor.selected_field = (app.editor.selected_field + 1) % field_count;
        }

        KeyCode::BackTab | KeyCode::Up => {
            app.editor.selected_field = app.editor.selected_field.checked_sub(1).unwrap_or(6);
        }

        KeyCode::Enter => {
            if app.editor.selected_field + 1 < app.editor.fields().len() {
                app.editor.selected_field += 1;
            } else {
                app.save_editor();
            }
        }

        KeyCode::Backspace => {
            app.editor.field_value_mut(app.editor.selected_field).pop();
        }

        KeyCode::Char(character)
            if !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT) =>
        {
            app.editor
                .field_value_mut(app.editor.selected_field)
                .push(character);
        }

        _ => {}
    }
}

fn handle_query_editor(app: &mut App, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);

    match key.code {
        KeyCode::Esc => app.focus = Focus::Explorer,
        KeyCode::Tab => app.focus = Focus::Data,
        KeyCode::BackTab => app.focus = Focus::Explorer,

        KeyCode::Left => app.query.move_left(),
        KeyCode::Right => app.query.move_right(),
        KeyCode::Up => app.query.move_up(),
        KeyCode::Down => app.query.move_down(),

        KeyCode::Home => app.query.move_home(),
        KeyCode::End => app.query.move_end(),

        KeyCode::Backspace => app.query.backspace(),
        KeyCode::Delete => app.query.delete(),

        KeyCode::Enter => app.query.insert_newline(),
        KeyCode::Char('e') if ctrl => {
            app.execute_query();
        }
        KeyCode::Char(ch) if !ctrl && !alt => {
            app.query.insert_char(ch);
        }

        _ => {}
    }
}

fn expand_selected(app: &mut App) {
    if let Err(error) = app.expand_selected_node() {
        app.notice = Some(format!("Metadata loading failed: {error}"));
    }
}

fn handle_data_viewer(app: &mut App, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Up => {
            app.data_viewer.move_up();
            true
        }
        KeyCode::Down => {
            app.data_viewer.move_down();
            true
        }
        KeyCode::Left => {
            app.data_viewer.move_left();
            true
        }
        KeyCode::Right => {
            app.data_viewer.move_right();
            true
        }
        KeyCode::Home => {
            app.data_viewer.first_row();
            true
        }
        KeyCode::End => {
            app.data_viewer.last_row();
            true
        }
        KeyCode::PageUp => {
            if app.data_viewer.previous_page() {
                app.load_table_data();
            }
            true
        }
        KeyCode::PageDown => {
            if app.data_viewer.next_page() {
                app.load_table_data();
            }
            true
        }
        KeyCode::Char('r') => {
            if app.data_viewer.table.is_some() {
                app.load_table_data();
            }
            true
        }
        _ => false,
    }
}
