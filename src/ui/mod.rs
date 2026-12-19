pub mod components;
pub mod screens;
pub mod theme;
pub mod views;

use crate::state::{Screen, State};
use ratatui::Frame;

pub fn render(frame: &mut Frame, state: &State) {
    match state.screen {
        Screen::Connections => screens::connections::render(frame, state),
        Screen::Workspace => screens::workspace::render(frame, state),
    }

    // Render active modal dialog on top of the current screen.
    if state.dialog.is_some() {
        screens::dialogs::render(frame, state);
    }
}
