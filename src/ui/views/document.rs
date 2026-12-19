use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
};

use crate::ui::theme::{ACCENT, ERROR, FG, MUTED, SUCCESS, WARN};

pub fn render(frame: &mut Frame, area: Rect, doc: &str, scroll: u16, block: Block<'_>) {
    let lines: Vec<Line> = doc
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            if line.starts_with("RELATION:")
                || line.starts_with("TYPE:")
                || line.starts_with("EST ROWS:")
                || line.starts_with("SIZE:")
                || line.starts_with("COLUMNS ")
                || line.starts_with("INDEXES ")
                || line.starts_with("FOREIGN KEYS ")
                || line.starts_with("QUERY PLAN")
            {
                Line::from(Span::styled(
                    line.to_string(),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ))
            } else if trimmed.starts_with('─') {
                Line::from(Span::styled(line.to_string(), Style::default().fg(MUTED)))
            } else if trimmed.starts_with("Execution Time:") || trimmed.starts_with("Planning Time:")
            {
                Line::from(Span::styled(
                    line.to_string(),
                    Style::default().fg(SUCCESS).add_modifier(Modifier::BOLD),
                ))
            } else if trimmed.contains("Seq Scan") {
                Line::from(Span::styled(line.to_string(), Style::default().fg(ERROR)))
            } else if trimmed.contains("Index Scan")
                || trimmed.contains("Index Only Scan")
                || trimmed.contains("Bitmap Heap Scan")
            {
                Line::from(Span::styled(line.to_string(), Style::default().fg(SUCCESS)))
            } else if trimmed.contains("Hash Join")
                || trimmed.contains("Nested Loop")
                || trimmed.contains("Merge Join")
                || trimmed.contains("Sort ")
            {
                Line::from(Span::styled(line.to_string(), Style::default().fg(WARN)))
            } else if trimmed.starts_with("Buffers:") {
                Line::from(Span::styled(line.to_string(), Style::default().fg(ACCENT)))
            } else {
                Line::from(Span::styled(line.to_string(), Style::default().fg(FG)))
            }
        })
        .collect();

    frame.render_widget(
        Paragraph::new(lines).scroll((scroll, 0)).block(block),
        area,
    );
}
