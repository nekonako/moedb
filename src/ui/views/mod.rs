pub mod document;
pub mod grid;

use crate::state::{DataViewerState, ResultView};
use crate::ui::{components::panel_block, theme::*};
use ratatui::{Frame, layout::Rect, style::Style, widgets::Paragraph};

pub fn render_result(frame: &mut Frame, area: Rect, viewer: &DataViewerState, focused: bool) {
    let block = panel_block("Results", focused);

    if viewer.loading {
        frame.render_widget(Paragraph::new("Loading…").block(block), area);
        return;
    }
    if let Some(e) = &viewer.error {
        frame.render_widget(
            Paragraph::new(e.clone())
                .style(Style::default().fg(ERROR))
                .block(block),
            area,
        );
        return;
    }

    match &viewer.view {
        Some(ResultView::Grid(g)) => grid::render(frame, area, g, viewer, block),
        Some(ResultView::Scalar(v)) => {
            frame.render_widget(Paragraph::new(v.to_string()).block(block), area)
        }
        Some(ResultView::List(items)) => {
            let text: Vec<String> = items.iter().map(|v| v.to_string()).collect();
            frame.render_widget(Paragraph::new(text.join("\n")).block(block), area)
        }
        Some(ResultView::Map(pairs)) => {
            let text: Vec<String> = pairs.iter().map(|(k, v)| format!("{k}: {v}")).collect();
            frame.render_widget(Paragraph::new(text.join("\n")).block(block), area)
        }
        Some(ResultView::Text(t)) => {
            frame.render_widget(Paragraph::new(t.clone()).block(block), area)
        }
        None => frame.render_widget(
            Paragraph::new("No data")
                .style(Style::default().fg(MUTED))
                .block(block),
            area,
        ),
    }
}
