use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph},
};

use crate::config::Config;

use super::super::{
    components::{footer, header, panel_block},
    theme::*,
};

pub fn render(frame: &mut Frame, config: &Config, connection_names: &[String], selected: usize) {
    let area = frame.area();

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(area);

    header(frame, layout[0], "CONNECTION MANAGER");

    let panels = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(layout[1]);

    render_connections(frame, panels[0], connection_names, selected);

    render_details(frame, panels[1], config, connection_names.get(selected));

    footer(
        frame,
        layout[2],
        vec![
            ("↑↓", "Navigate"),
            ("Enter", "Connect"),
            ("n", "New"),
            ("e", "Edit"),
            ("d", "Delete"),
            ("q", "Quit"),
        ],
    );
}

fn render_connections(frame: &mut Frame, area: Rect, connection_names: &[String], selected: usize) {
    let items: Vec<ListItem> = connection_names
        .iter()
        .map(|name| {
            ListItem::new(vec![
                Line::from(Span::styled(format!("  {}", name), Style::default().fg(FG))),
                Line::from(Span::styled("  PostgreSQL", Style::default().fg(MUTED))),
            ])
        })
        .collect();

    let mut state = ListState::default();

    if !connection_names.is_empty() {
        state.select(Some(selected));
    }

    let list = List::new(items)
        .block(panel_block("Saved Connections", true))
        .highlight_style(
            Style::default()
                .fg(ACCENT)
                .bg(SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_details(frame: &mut Frame, area: Rect, config: &Config, selected_name: Option<&String>) {
    let Some(name) = selected_name else {
        let empty =
            Paragraph::new("No connections configured.\n\nAdd a connection in config.toml.")
                .style(Style::default().fg(MUTED))
                .block(panel_block("Connection Details", false));

        frame.render_widget(empty, area);
        return;
    };

    let Some(db) = config.databases.get(name) else {
        return;
    };

    let fields = [
        ("NAME", name.clone()),
        ("DRIVER", db.driver.clone()),
        ("HOST", db.host.clone()),
        ("PORT", db.port.to_string()),
        ("DATABASE", db.db_name.clone()),
        ("USERNAME", db.username.clone()),
    ];

    let mut lines = vec![
        Line::from(Span::styled(
            "  CONNECTION CONFIGURATION",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];

    for (label, value) in fields {
        lines.push(Line::from(vec![
            Span::styled(format!("  {:<12}", label), Style::default().fg(MUTED)),
            Span::styled(value, Style::default().fg(FG)),
        ]));

        lines.push(Line::from(""));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  Ready to open workspace",
        Style::default().fg(SUCCESS),
    )));

    let details = Paragraph::new(lines).block(panel_block("Connection Details", false));

    frame.render_widget(details, area);
}
