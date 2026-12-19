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
}
