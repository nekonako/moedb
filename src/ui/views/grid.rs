use ratatui::{
    Frame,
    layout::{Constraint, Rect},
    style::{Modifier, Style},
    text::Span,
    widgets::{Block, Cell, Paragraph, Row, Table},
};

use crate::database::{QueryResult, Value};
use crate::state::DataViewerState;
use crate::ui::theme::*;

/// Visual separator between adjacent columns (`" │ "` / `"─┼─"`).
const SEP_W: u16 = 3;

pub fn render(
    frame: &mut Frame,
    area: Rect,
    grid: &QueryResult,
    viewer: &DataViewerState,
    block: Block<'_>,
) {
    if grid.columns.is_empty() {
        frame.render_widget(
            Paragraph::new("Empty result")
                .style(Style::default().fg(MUTED))
                .block(block),
            area,
        );
        return;
    }

    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height < 2 || inner.width == 0 {
        return;
    }

    let all_widths: Vec<u16> = (0..grid.columns.len())
        .map(|i| column_width(grid, viewer, i))
        .collect();

    let visible_cols = compute_visible_cols(
        &all_widths,
        viewer.selected_col,
        inner.width,
        viewer.freeze_first_col,
    );
    if visible_cols.is_empty() {
        return;
    }

    let sep_style = Style::default().fg(MUTED);
    let frozen_sep_style = Style::default().fg(ACCENT);

    let col_display_w = |col_i: usize| -> u16 {
        if visible_cols.len() == 1 {
            all_widths[col_i].min(inner.width)
        } else {
            all_widths[col_i]
        }
    };

    let mut constraints: Vec<Constraint> = Vec::with_capacity(visible_cols.len() * 2);
    for (idx, &col_i) in visible_cols.iter().enumerate() {
        if idx > 0 {
            constraints.push(Constraint::Length(SEP_W));
        }
        constraints.push(Constraint::Length(col_display_w(col_i)));
    }

    let mut header_cells: Vec<Cell<'static>> = Vec::with_capacity(visible_cols.len() * 2);
    for (idx, &col_i) in visible_cols.iter().enumerate() {
        if idx > 0 {
            let is_freeze_edge = viewer.freeze_first_col && idx == 1;
            let (glyph, st) = if is_freeze_edge {
                (" ┃ ", frozen_sep_style)
            } else {
                (" │ ", sep_style)
            };
            header_cells.push(Cell::from(Span::styled(glyph, st)));
        }
        let col = &grid.columns[col_i];
        let mut label = col.name.clone();
        if grid.foreign_keys.iter().any(|fk| fk.column == col.name) {
            label.push('↗');
        }
        if let Some((sort_col, dir)) = &viewer.sort
            && sort_col == &col.name
        {
            label.push(' ');
            label.push_str(dir.symbol());
        }
        let is_selected_col = col_i == viewer.selected_col;
        // No background chip for the active column: the status bar already
        // reports the exact coordinates (R n · col:type), so a chip that
        // jumps around on every h/l move would be redundant noise. Column
        // hierarchy lives in the FOREGROUND instead — active header glows
        // in ACCENT, the rest stay MUTED.
        let style = if is_selected_col {
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(MUTED).add_modifier(Modifier::BOLD)
        };
        let w = col_display_w(col_i) as usize;
        let padded = format!("{:<width$}", truncate(&label, w), width = w);
        header_cells.push(Cell::from(Span::styled(padded, style)));
    }
    let header = Row::new(header_cells).height(1);

    let visible_indices = viewer.visible_row_indices();
    if visible_indices.is_empty() {
        frame.render_widget(
            Paragraph::new(if viewer.search.is_empty() {
                "No rows"
            } else {
                "No rows match search filter"
            })
            .style(Style::default().fg(MUTED)),
            inner,
        );
        return;
    }

    let show_header_rule = inner.height >= 3;
    let body_height = if show_header_rule {
        inner.height.saturating_sub(2) as usize
    } else {
        inner.height.saturating_sub(1) as usize
    };
    let row_start = if viewer.selected_row >= body_height && body_height > 0 {
        viewer.selected_row - body_height + 1
    } else {
        0
    };

    let mut rows: Vec<Row<'static>> = Vec::with_capacity(body_height + 1);

    if show_header_rule {
        let mut rule_cells: Vec<Cell<'static>> = Vec::with_capacity(visible_cols.len() * 2);
        for (idx, &col_i) in visible_cols.iter().enumerate() {
            if idx > 0 {
                let is_freeze_edge = viewer.freeze_first_col && idx == 1;
                let (glyph, st) = if is_freeze_edge {
                    ("─╂─", frozen_sep_style)
                } else {
                    ("─┼─", sep_style)
                };
                rule_cells.push(Cell::from(Span::styled(glyph, st)));
            }
            let w = col_display_w(col_i) as usize;
            rule_cells.push(Cell::from(Span::styled("─".repeat(w), sep_style)));
        }
        rows.push(Row::new(rule_cells).height(1));
    }

    for (vis_i, &actual_i) in visible_indices
        .iter()
        .enumerate()
        .skip(row_start)
        .take(body_height)
    {
        let row = &grid.rows[actual_i];
        let is_selected_row = vis_i == viewer.selected_row;
        // Rows render normally (bg + type colors). The selection chip lives
        // ONLY on the cursor cell (accent background + bold), so the exact
        // coordinate pops without a band obscuring the row's type colors.

        let mut cells: Vec<Cell<'static>> = Vec::with_capacity(visible_cols.len() * 2);
        for (idx, &col_i) in visible_cols.iter().enumerate() {
            if idx > 0 {
                let is_freeze_edge = viewer.freeze_first_col && idx == 1;
                let glyph = if is_freeze_edge { " ┃ " } else { " │ " };
                let base_fg = if is_freeze_edge { ACCENT } else { MUTED };
                cells.push(Cell::from(Span::styled(
                    glyph,
                    Style::default().fg(base_fg),
                )));
            }
            let val = row.get(col_i).unwrap_or(&Value::Null);
            let is_selected_cell = is_selected_row && col_i == viewer.selected_col;
            let w = col_display_w(col_i) as usize;
            cells.push(format_cell(val, w, is_selected_cell));
        }

        rows.push(Row::new(cells));
    }

    let table = Table::new(rows, constraints)
        .header(header)
        .column_spacing(0);

    frame.render_widget(table, inner);
}

fn format_cell(val: &Value, max_width: usize, cursor: bool) -> Cell<'static> {
    let raw = match val {
        Value::Null => "NULL".to_string(),
        other => other.to_string().replace(['\n', '\r', '\t'], " "),
    };
    let text = format!("{:<width$}", truncate(&raw, max_width), width = max_width);

    if cursor {
        // Cursor cell = the selection chip: accent background + bold text,
        // no band across the row and no underline.
        return Cell::from(Span::styled(
            text,
            Style::default()
                .fg(ACCENT)
                .add_modifier(SELECTED_MOD | Modifier::BOLD),
        ));
    }

    let style = match val {
        Value::Null => Style::default().fg(MUTED).add_modifier(Modifier::ITALIC),
        Value::Boolean(true) => Style::default().fg(BOOL_TRUE),
        Value::Boolean(false) => Style::default().fg(BOOL_FALSE),
        Value::Integer(_) | Value::Float(_) | Value::Decimal(_) => Style::default().fg(SQL_NUMBER),
        Value::Json(_) => Style::default().fg(ACCENT),
        Value::Unsupported { .. } => Style::default().fg(WARN),
        _ => Style::default().fg(FG),
    };
    Cell::from(Span::styled(text, style))
}

fn truncate(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max_width {
        return s.to_string();
    }
    if max_width == 1 {
        return "…".to_string();
    }
    let mut out: String = s.chars().take(max_width - 1).collect();
    out.push('…');
    out
}

fn column_width(grid: &QueryResult, viewer: &DataViewerState, index: usize) -> u16 {
    let col = &grid.columns[index];
    if let Some(&override_w) = viewer.col_width_overrides.get(&col.name) {
        return override_w.clamp(4, 80);
    }

    let mut header_width = col.name.chars().count();
    if grid.foreign_keys.iter().any(|fk| fk.column == col.name) {
        header_width += 1;
    }
    if matches!(&viewer.sort, Some((c, _)) if c == &col.name) {
        header_width += 2;
    }

    let content_width = grid
        .rows
        .iter()
        .take(200)
        .map(|row| {
            row.get(index)
                .map(|v| match v {
                    Value::Null => 4,
                    other => other
                        .to_string()
                        .lines()
                        .next()
                        .map(|l| l.chars().count())
                        .unwrap_or(0),
                })
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0);

    header_width.max(content_width).clamp(6, 32) as u16
}

fn compute_visible_cols(
    widths: &[u16],
    selected_col: usize,
    avail_width: u16,
    freeze_first: bool,
) -> Vec<usize> {
    if widths.is_empty() || avail_width == 0 {
        return vec![];
    }

    if !freeze_first || widths.len() == 1 {
        let (start, end) = compute_col_window(widths, selected_col, avail_width);
        return (start..end).collect();
    }

    // Reserve column 0 + its separator, then fit a scrollable window over columns 1..
    let first_w = widths[0].min(avail_width);
    let remaining = avail_width.saturating_sub(first_w.saturating_add(SEP_W));
    let mut out = vec![0];
    if remaining == 0 {
        return out;
    }

    let rest_sel = selected_col.saturating_sub(1);
    let (start, end) = compute_col_window(&widths[1..], rest_sel, remaining);
    for i in start..end {
        out.push(i + 1);
    }
    out
}

fn compute_col_window(widths: &[u16], selected_col: usize, avail_width: u16) -> (usize, usize) {
    if widths.is_empty() || avail_width == 0 {
        return (0, 0);
    }
    let sel = selected_col.min(widths.len() - 1);

    let mut start = sel;
    let mut end = sel + 1;
    let mut used = widths[sel].min(avail_width);

    while start > 0 {
        let needed = widths[start - 1].saturating_add(SEP_W);
        if used.saturating_add(needed) > avail_width {
            break;
        }
        start -= 1;
        used = used.saturating_add(needed);
    }

    while end < widths.len() {
        let needed = widths[end].saturating_add(SEP_W);
        if used.saturating_add(needed) > avail_width {
            break;
        }
        used = used.saturating_add(needed);
        end += 1;
    }

    (start, end)
}

#[cfg(test)]
mod tests {
    use super::{SEP_W, compute_col_window, compute_visible_cols};

    #[test]
    fn col_window_accounts_for_divider_width() {
        let widths = [10, 10, 10];
        assert_eq!(compute_col_window(&widths, 0, 22), (0, 1));
        assert_eq!(compute_col_window(&widths, 0, 23), (0, 2));
        assert_eq!(compute_col_window(&widths, 2, 23), (1, 3));
        assert_eq!(compute_col_window(&widths, 1, 36), (0, 3));
        assert_eq!(SEP_W, 3);
    }

    #[test]
    fn freeze_first_col_pins_index_zero() {
        let widths = [6, 10, 10, 10];
        let vis = compute_visible_cols(&widths, 3, 32, true);
        assert_eq!(vis[0], 0);
        assert!(vis.contains(&3));
    }
}
