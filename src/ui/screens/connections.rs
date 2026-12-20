use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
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

    let right = if let Some(name) = &state.connections.connecting {
        Some(format!(
            "{} Connecting to {name}…",
            spinner_frame(state.spinner_tick)
        ))
    } else {
        Some("? help".to_string())
    };
    header(frame, layout[0], "DBX — CONNECTIONS", right.as_deref());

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
            let connected = !connecting
                && state
                    .workspace
                    .as_ref()
                    .is_some_and(|ws| ws.open_connections.iter().any(|n| n == &c.name));
            let (marker, marker_fg, suffix, suffix_fg) = if connecting {
                (
                    spinner_frame(state.spinner_tick).to_string(),
                    WARN,
                    " connecting…".to_string(),
                    WARN,
                )
            } else if connected {
                ("●".to_string(), SUCCESS, " connected".to_string(), SUCCESS)
            } else {
                ("○".to_string(), MUTED, String::new(), MUTED)
            };
            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(format!(" {marker} "), Style::default().fg(marker_fg)),
                    Span::styled(c.name.clone(), Style::default().fg(FG)),
                    Span::styled(suffix, Style::default().fg(suffix_fg)),
                ]),
                Line::from(Span::styled(
                    format!(
                        "    {} · {}",
                        c.database.driver_key(),
                        c.database.endpoint()
                    ),
                    Style::default().fg(MUTED),
                )),
            ])
        })
        .collect();

    let mut list_state = ListState::default();
    if !state.connections.items.is_empty() {
        list_state.select(Some(state.connections.selected));
    }

    let list_title = format!("Connections ({})", state.connections.items.len());
    let list = if items.is_empty() {
        List::new(vec![ListItem::new(Line::from(Span::styled(
            "  No saved connections. Press 'a' to add one.",
            Style::default().fg(MUTED),
        )))])
    } else {
        List::new(items)
    }
    .block(panel_block(&list_title, state.dialog.is_none()))
    .highlight_style(Style::default().fg(ACCENT).add_modifier(SELECTED_MOD))
    .highlight_symbol("› ");
    frame.render_stateful_widget(list, panels[0], &mut list_state);

    let config_path = state.config_path.display().to_string();
    let detail = match state.connections.selected_config() {
        Some(c) => Paragraph::new(vec![
            Line::from(""),
            Line::from(vec![
                Span::styled("  NAME      ", Style::default().fg(MUTED)),
                Span::styled(
                    c.name.as_str(),
                    Style::default().fg(FG).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("  DRIVER    ", Style::default().fg(MUTED)),
                Span::styled(
                    format!("{} ({})", c.database.driver_name(), c.database.driver_key()),
                    Style::default().fg(FG),
                ),
            ]),
            Line::from(vec![
                Span::styled("  ENDPOINT  ", Style::default().fg(MUTED)),
                Span::styled(c.database.endpoint(), Style::default().fg(ACCENT)),
            ]),
            Line::from(vec![
                Span::styled("  CONFIG    ", Style::default().fg(MUTED)),
                Span::styled(config_path, Style::default().fg(MUTED)),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                "  Enter connect · a add · e edit · d delete",
                Style::default().fg(SUCCESS),
            )),
        ])
        .wrap(Wrap { trim: false })
        .block(panel_block("Details", false)),
        None => Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                "  No connections configured yet.",
                Style::default().fg(FG),
            )),
            Line::from(""),
            Line::from(Span::styled(
                "  Press 'a' to create a PostgreSQL connection.",
                Style::default().fg(SUCCESS),
            )),
            Line::from(""),
            Line::from(Span::styled(
                format!("  Config file: {config_path}"),
                Style::default().fg(MUTED),
            )),
        ])
        .wrap(Wrap { trim: false })
        .block(panel_block("Details", false)),
    };
    frame.render_widget(detail, panels[1]);

    if let Some(notice) = &state.notice {
        render_notice(frame, layout[2], notice);
    } else {
        footer(
            frame,
            layout[2],
            &[
                ("j/k", "nav"),
                ("Enter", "connect"),
                ("a", "add"),
                ("e", "edit"),
                ("d", "delete"),
                ("?", "help"),
                ("q", "quit"),
            ],
        );
    }
}
