use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

use crate::app::{ConnectionEditor, EditorMode};

use super::super::theme::*;

fn centered_rect(
    width: u16,
    height: u16,
    area: Rect,
) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(height),
            Constraint::Fill(1),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Fill(1),
            Constraint::Length(width.min(area.width)),
            Constraint::Fill(1),
        ])
        .split(vertical[1])[1]
}

pub fn render_editor(
    frame: &mut Frame,
    area: Rect,
    editor: &ConnectionEditor,
    notice: Option<&str>,
) {
    let popup = centered_rect(64, 24, area);

    frame.render_widget(Clear, popup);

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(14),
            Constraint::Length(2),
            Constraint::Length(1),
        ])
        .split(popup);

    let title = match editor.mode {
        EditorMode::Create => " New Connection ",
        EditorMode::Edit => " Edit Connection ",
    };

    let border = Block::default()
        .title(title)
        .title_style(
            Style::default()
                .fg(ACCENT)
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT))
        .style(Style::default().bg(BG));

    frame.render_widget(border, popup);

    let labels = editor.fields();

    let mut rows = Vec::new();

    for (index, label) in labels.iter().enumerate() {
        let selected = editor.selected_field == index;

        let value = if index == 6 {
            "•".repeat(editor.password.chars().count())
        } else {
            editor.field_value(index).to_string()
        };

        let line = Line::from(vec![
            Span::styled(
                format!(" {:<12}", label),
                Style::default().fg(MUTED),
            ),
            Span::styled(
                if selected { "› " } else { "  " },
                Style::default().fg(ACCENT),
            ),
            Span::styled(
                value,
                Style::default().fg(if selected {
                    ACCENT
                } else {
                    FG
                }),
            ),
            if selected {
                Span::styled("█", Style::default().fg(ACCENT))
            } else {
                Span::raw("")
            },
        ]);

        rows.push(line);
        rows.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(rows),
        layout[1],
    );

    let actions = Paragraph::new(Line::from(vec![
        Span::styled(
            " Ctrl+S ",
            Style::default()
                .fg(BG)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" Save   ", Style::default().fg(FG)),
        Span::styled(" Esc ", Style::default().fg(ACCENT)),
        Span::styled(" Cancel", Style::default().fg(FG)),
    ]))
    .alignment(Alignment::Right);

    frame.render_widget(actions, layout[2]);

    let message = notice.unwrap_or(
        "Tab / ↑↓ Navigate fields   Enter Next field",
    );

    frame.render_widget(
        Paragraph::new(message)
            .style(Style::default().fg(if notice.is_some() {
                DANGER
            } else {
                MUTED
            })),
        layout[3],
    );
}

pub fn render_delete_confirmation(
    frame: &mut Frame,
    area: Rect,
    name: &str,
) {
    let popup = centered_rect(48, 7, area);

    frame.render_widget(Clear, popup);

    let block = Block::default()
        .title(" Confirm Delete ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(DANGER))
        .style(Style::default().bg(BG));

    let content = Paragraph::new(vec![
        Line::from(""),
        Line::from(format!(" Delete connection '{name}'?")),
        Line::from(""),
        Line::from(vec![
            Span::styled("  y ", Style::default().fg(DANGER)),
            Span::raw("Confirm    "),
            Span::styled(" n ", Style::default().fg(ACCENT)),
            Span::raw("Cancel"),
        ]),
    ])
    .block(block)
    .alignment(Alignment::Center);

    frame.render_widget(content, popup);
}
