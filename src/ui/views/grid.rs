use ratatui::{
    Frame,
    layout::{Constraint, Rect},
    style::Style,
    widgets::{Block, Cell, Row, Table},
};

use crate::database::QueryResult;
use crate::state::DataViewerState;
use crate::ui::theme::*;

pub fn render(
    frame: &mut Frame,
    area: Rect,
    grid: &QueryResult,
    viewer: &DataViewerState,
    block: Block<'_>,
) {
    if grid.columns.is_empty() {
        frame.render_widget(
            ratatui::widgets::Paragraph::new("Empty result")
                .style(Style::default().fg(MUTED))
                .block(block),
            area,
        );
        return;
    }

    let header = Row::new(
        grid.columns
            .iter()
            .map(|c| Cell::from(c.name.clone()))
            .collect::<Vec<_>>(),
    )
    .style(Style::default().fg(ACCENT));

    let rows = grid.rows.iter().enumerate().map(|(i, r)| {
        let style = if i == viewer.selected_row {
            Style::default().bg(SELECTED_BG)
        } else {
            Style::default()
        };
        Row::new(
            r.iter()
                .map(|v| Cell::from(v.to_string()))
                .collect::<Vec<_>>(),
        )
        .style(style)
    });

    let widths: Vec<Constraint> = (0..grid.columns.len())
        .map(|i| Constraint::Length(column_width(grid, i)))
        .collect();

    let table = Table::new(rows, widths).header(header).block(block);

    frame.render_widget(table, area);
}

fn column_width(grid: &QueryResult, index: usize) -> u16 {
    let header_width = grid.columns[index].name.chars().count();

    let content_width = grid
        .rows
        .iter()
        .map(|row| {
            row.get(index)
                .map(|v| v.to_string().chars().count())
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0);

    header_width.max(content_width).clamp(8, 24) as u16
}
