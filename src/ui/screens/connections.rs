use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph},
};

use crate::state::connections::TreeRow;

/// ANSI-shadow ASCII art of "MOEDB", rendered on the connections dashboard.
const MOEDB_ART: [&str; 6] = [
    "███╗   ███╗ ██████╗ ███████╗██████╗ ██████╗ ",
    "████╗ ████║██╔═══██╗██╔════╝██╔══██╗██╔══██╗",
    "██╔████╔██║██║   ██║█████╗  ██║  ██║██████╔╝",
    "██║╚██╔╝██║██║   ██║██╔══╝  ██║  ██║██╔══██╗",
    "██║ ╚═╝ ██║╚██████╔╝███████╗██████╔╝██████╔╝",
    "╚═╝     ╚═╝ ╚═════╝ ╚══════╝╚═════╝ ╚═════╝ ",
];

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
    header(frame, layout[0], "MOEDB — CONNECTIONS", right.as_deref());

    let panels = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(20), Constraint::Percentage(80)])
        .split(layout[1]);

    let items: Vec<ListItem> = state
        .connections
        .visible_rows()
        .iter()
        .map(|row| match row {
            TreeRow::Project(p) => {
                let project = &state.connections.projects[*p];
                let expanded = state.connections.expanded.get(*p).copied().unwrap_or(true);
                let caret = if expanded { "▾" } else { "▸" };
                ListItem::new(Line::from(vec![
                    Span::styled(format!(" {caret} "), Style::default().fg(ACCENT)),
                    Span::styled(
                        project.name.clone(),
                        Style::default().fg(FG).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!(" ({})", project.connections.len()),
                        Style::default().fg(MUTED),
                    ),
                ]))
            }
            TreeRow::Conn { project, conn } => {
                let c = &state.connections.projects[*project].connections[*conn];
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
                        Span::styled("   ", Style::default()),
                        Span::styled(format!("{marker} "), Style::default().fg(marker_fg)),
                        Span::styled(c.name.clone(), Style::default().fg(FG)),
                        Span::styled(suffix, Style::default().fg(suffix_fg)),
                    ]),
                    Line::from(Span::styled(
                        format!(
                            "      {} · {}",
                            c.database.driver_key(),
                            c.database.endpoint()
                        ),
                        Style::default().fg(MUTED),
                    )),
                ])
            }
        })
        .collect();

    let mut list_state = ListState::default();
    if !state.connections.projects.is_empty() {
        list_state.select(Some(state.connections.tree_selected));
    }

    let list_title = format!("Projects ({})", state.connections.projects.len());
    let list = if items.is_empty() {
        List::new(vec![ListItem::new(Line::from(Span::styled(
            "  No projects yet. Press 'p' to create one.",
            Style::default().fg(MUTED),
        )))])
    } else {
        List::new(items)
    }
    .block(panel_block(&list_title, state.dialog.is_none()))
    .highlight_style(Style::default().fg(ACCENT).add_modifier(SELECTED_MOD))
    .highlight_symbol("› ");
    frame.render_stateful_widget(list, panels[0], &mut list_state);

    // Dashboard: ASCII art + tagline + key hints, vertically centered.
    // Connection details live in the edit dialog ('e').
    let art_width = MOEDB_ART
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0);
    let mut lines: Vec<Line> = vec![];
    for art in MOEDB_ART {
        let mut s = art.to_string();
        while s.chars().count() < art_width {
            s.push(' ');
        }
        lines.push(
            Line::styled(s, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)).centered(),
        );
    }
    lines.push(Line::from(""));
    lines.push(
        Line::from(Span::styled(
            format!(
                "terminal database explorer · v{}",
                env!("CARGO_PKG_VERSION")
            ),
            Style::default().fg(MUTED),
        ))
        .centered(),
    );
    lines.push(Line::from(""));
    let hints = [
        ("⏎", "open/connect"),
        ("Space", "fold"),
        ("a", "add conn"),
        ("p", "new project"),
        ("e", "edit"),
        ("d", "delete"),
        ("?", "help"),
        ("q", "quit"),
    ];
    let hint_spans: Vec<Span> = hints
        .iter()
        .flat_map(|(key, desc)| {
            vec![
                Span::styled(
                    format!(" {key} "),
                    Style::default().fg(SUCCESS).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("{desc}  "), Style::default().fg(MUTED)),
            ]
        })
        .collect();
    lines.push(Line::from(hint_spans).centered());
    if state.connections.projects.is_empty() {
        lines.push(
            Line::from(Span::styled(
                "no projects yet — press 'p' to create one",
                Style::default().fg(FG),
            ))
            .centered(),
        );
    }

    let top_pad = panels[1].height.saturating_sub(lines.len() as u16) / 2;
    let mut padded = vec![Line::from(""); top_pad as usize];
    padded.extend(lines);
    frame.render_widget(Paragraph::new(padded), panels[1]);

    if let Some(notice) = &state.notice {
        render_notice(frame, layout[2], notice);
    } else {
        footer(
            frame,
            layout[2],
            &[
                ("j/k", "nav"),
                ("Enter", "open/connect"),
                ("Space", "fold"),
                ("a", "add conn"),
                ("p", "project"),
                ("e", "edit"),
                ("d", "delete"),
                ("?", "help"),
                ("q", "quit"),
            ],
        );
    }
}
