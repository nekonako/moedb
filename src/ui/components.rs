use super::theme::*;
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

pub fn panel_block(title: &str, active: bool) -> Block<'_> {
    let border = if active { ACCENT } else { MUTED };
    Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border))
}

pub fn header(frame: &mut Frame, area: Rect, title: &str) {
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!(" {title}"),
            Style::default().fg(ACCENT),
        ))),
        area,
    );
}

pub fn footer(frame: &mut Frame, area: Rect, keys: Vec<(&str, &str)>) {
    let spans: Vec<Span> = keys
        .into_iter()
        .flat_map(|(k, d)| {
            vec![
                Span::styled(format!(" {k}"), Style::default().fg(ACCENT)),
                Span::styled(format!(" {d}  "), Style::default().fg(MUTED)),
            ]
        })
        .collect();
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}
