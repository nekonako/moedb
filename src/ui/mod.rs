pub mod components;
pub mod screens;
pub mod theme;
pub mod tree;

use crate::app::{ConnectionEditor, Dialog};
use crate::ui::tree::ExplorerState;
use crate::{
    app::{Focus, Screen},
    config::Config,
};
use ratatui::Frame;
use screens::dialogs;
use crate::app::QueryEditor;

pub fn render(
    frame: &mut Frame,
    config: &Config,
    connection_names: &[String],
    screen: Screen,
    focus: Focus,
    explorer: &ExplorerState,
    query: &QueryEditor,
    selected_connection: usize,
    selected_table: usize,
    selected_row: usize,
    dialog: Dialog,
    editor: &ConnectionEditor,
    notice: Option<&str>,
) {
    match screen {
        Screen::Connections => {
            screens::connections::render(frame, config, connection_names, selected_connection);
        }

        Screen::Workspace => {
            screens::workspace::render(
                frame,
                config,
                connection_names,
                focus,
                explorer,
                query,
                selected_connection,
                selected_table,
                selected_row,
            );
        }
    }

    match dialog {
        Dialog::Editor => {
            dialogs::render_editor(frame, frame.area(), editor, notice);
        }

        Dialog::ConfirmDelete => {
            if let Some(name) = connection_names.get(selected_connection) {
                dialogs::render_delete_confirmation(frame, frame.area(), name);
            }
        }

        Dialog::None => {}
    }
}
