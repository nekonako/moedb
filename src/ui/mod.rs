pub mod components;
pub mod screens;
pub mod theme;
pub mod tree;

use crate::app::Dialog;
use crate::connections::ConnectionEditor;
use crate::database::DataViewerState;
use crate::query_editor::QueryEditor;
use crate::ui::tree::ExplorerState;
use crate::{
    app::{Focus, Screen},
    config::Config,
};
use ratatui::Frame;
use screens::dialogs;

pub fn render(
    frame: &mut Frame,
    config: &Config,
    connection_names: &[String],
    screen: Screen,
    focus: Focus,
    explorer: &ExplorerState,
    query: &QueryEditor,
    selected_connection: usize,
    dialog: Dialog,
    editor: &ConnectionEditor,
    notice: Option<&str>,

    data_viewer: &DataViewerState,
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
                data_viewer,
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
