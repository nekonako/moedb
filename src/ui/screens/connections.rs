use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph},
};

use crate::state::State;
use crate::ui::{components::*, theme::*};

pub fn render(frame: &mut Frame, state: &State) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(frame.area());

    header(frame, layout[0], "DBX — CONNECTIONS");

    let panels = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(layout[1]);

    let items: Vec<ListItem> = state
        .connections
        .items
        .iter()
        .map(|c| {
            let connecting = state.connections.connecting.as_deref() == Some(c.name.as_str());
            let suffix = if connecting { "  (connecting…)" } else { "" };
            ListItem::new(vec![
                Line::from(Span::styled(
                    format!("  {}{}", c.name, suffix),
                    Style::default().fg(FG),
                )),
                Line::from(Span::styled(
                    format!("    {}", c.database.driver_name()),
                    Style::default().fg(MUTED),
                )),
            ])
        })
        .collect();

    let mut list_state = ListState::default();
    if !state.connections.items.is_empty() {
        list_state.select(Some(state.connections.selected));
    }

    let list = List::new(items)
        .block(panel_block("Connections", true))
        .highlight_style(
            Style::default()
                .bg(SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    frame.render_stateful_widget(list, panels[0], &mut list_state);

    let detail = match state.connections.selected_config() {
        Some(c) => Paragraph::new(vec![
            Line::from(""),
            Line::from(vec![
                Span::styled("  DRIVER   ", Style::default().fg(MUTED)),
                Span::styled(c.database.driver_name(), Style::default().fg(FG)),
            ]),
            Line::from(vec![
                Span::styled("  ENDPOINT ", Style::default().fg(MUTED)),
                Span::styled(c.database.endpoint(), Style::default().fg(FG)),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                "  Enter to connect",
                Style::default().fg(SUCCESS),
            )),
        ])
        .block(panel_block("Details", false)),
        None => Paragraph::new("No connections.\n\nAdd [[connections]] to config.toml")
            .style(Style::default().fg(MUTED))
            .block(panel_block("Details", false)),
    };
    frame.render_widget(detail, panels[1]);

    footer(
        frame,
        layout[2],
        vec![("↑↓", "navigate"), ("Enter", "connect"), ("q", "quit")],
    );
}
