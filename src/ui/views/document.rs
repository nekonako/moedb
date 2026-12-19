use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    widgets::{Block, Paragraph},
};

pub fn render(frame: &mut Frame, area: Rect, doc: &str, scroll: u16, block: Block<'_>) {
    frame.render_widget(
        Paragraph::new(doc.to_string())
            .style(Style::default())
            .scroll((scroll, 0))
            .block(block),
        area,
    );
}
