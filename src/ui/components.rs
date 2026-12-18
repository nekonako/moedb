use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use super::theme::*;

pub fn header(frame: &mut Frame, area: Rect, subtitle: &str) {
    let line = Line::from(vec![
        Span::styled(
            " AFDOL ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" / ", Style::default().fg(BORDER)),
        Span::styled(subtitle, Style::default().fg(MUTED)),
    ]);

    let widget = Paragraph::new(line)
        .style(Style::default().bg(PANEL))
        .block(
            Block::default()
                .borders(Borders::BOTTOM)
                .border_style(Style::default().fg(BORDER)),
        );

    frame.render_widget(widget, area);
}

pub fn footer(frame: &mut Frame, area: Rect, hints: Vec<(&str, &str)>) {
    let mut spans = Vec::new();

    for (i, (key, description)) in hints.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled("   ", Style::default().fg(BORDER)));
        }

        spans.push(Span::styled(
            format!(" {} ", key),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));

        spans.push(Span::styled(*description, Style::default().fg(MUTED)));
    }

    let widget = Paragraph::new(Line::from(spans)).style(Style::default().bg(PANEL));

    frame.render_widget(widget, area);
}

pub fn panel_block(title: &str, active: bool) -> Block<'_> {
    Block::default()
        .title(format!(" {} ", title))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if active { ACCENT } else { BORDER }))
        .style(Style::default().bg(BG))
}
