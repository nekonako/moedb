use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, List, ListItem, ListState, Paragraph, Row, Table, TableState},
};

use crate::{
    app::Focus,
    config::Config,
    database::{DataViewerState, QueryResult},
    ui::tree::{LoadState, TreeNode},
};

use super::super::{
    components::{footer, header, panel_block},
    theme::*,
};
use crate::query_editor::QueryEditor;
use crate::ui::tree::ExplorerState;

pub fn render(
    frame: &mut Frame,
    config: &Config,
    connection_names: &[String],
    focus: Focus,
    explorer: &ExplorerState,
    query: &QueryEditor,
    selected_connection: usize,
    data_viewer: &DataViewerState,
) {
    let connection = connection_names
        .get(selected_connection)
        .map(String::as_str)
        .unwrap_or("unknown");

    let db_name = config
        .databases
        .get(connection)
        .map(|db| db.db_name.as_str())
        .unwrap_or("unknown");

    let area = frame.area();

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(area);

    header(frame, layout[0], "DATABASE WORKSPACE");

    render_connection_info(frame, layout[1], connection, db_name);

    let panels = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(27), Constraint::Percentage(73)])
        .split(layout[2]);

    render_explorer(frame, panels[0], focus == Focus::Explorer, explorer);

    let content = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(panels[1]);

    render_query(frame, content[0], focus == Focus::Query, query);

    render_data(frame, content[1], focus == Focus::Data, data_viewer);

    footer(
        frame,
        layout[3],
        vec![
            ("↑↓", "Rows"),
            ("←→", "Columns"),
            ("PgUp/PgDn", "Pages"),
            ("Home/End", "First/Last"),
            ("r", "Refresh"),
            ("Tab", "Switch"),
            ("Ctrl+Enter", "Execute"),
            ("Esc", "Back"),
            ("q", "Quit"),
        ],
    );
}

fn render_connection_info(frame: &mut Frame, area: Rect, connection: &str, database: &str) {
    let line = Line::from(vec![
        Span::styled(" ● ", Style::default().fg(SUCCESS)),
        Span::styled(connection, Style::default().fg(FG)),
        Span::styled("  /  ", Style::default().fg(BORDER)),
        Span::styled(database, Style::default().fg(ACCENT)),
        Span::styled("  /  ", Style::default().fg(BORDER)),
        Span::styled("PostgreSQL", Style::default().fg(MUTED)),
    ]);

    frame.render_widget(Paragraph::new(line).style(Style::default().bg(PANEL)), area);
}

fn render_explorer(frame: &mut Frame, area: Rect, active: bool, explorer: &ExplorerState) {
    use crate::ui::tree::TreeNode;

    fn render_node(node: &TreeNode, depth: usize) -> ListItem<'static> {
        let indent = "  ".repeat(depth);

        let indicator = if node.kind.is_expandable() {
            match (node.load_state, node.expanded) {
                (LoadState::Loading, _) => "…",
                (LoadState::Unloaded, _) => "▸",
                (_, true) => "▾",
                (_, false) => "▸",
            }
        } else {
            " "
        };

        let icon = node.kind.icon();

        let label = render_node_label(node);

        let mut spans = vec![Span::raw(indent), Span::raw(format!("{indicator} {icon} "))];

        spans.extend(label.spans);

        ListItem::new(Line::from(spans))
    }

    let visible = explorer.visible_nodes();

    let items: Vec<ListItem<'static>> = visible
        .iter()
        .filter_map(|path| {
            let node = ExplorerState::node_at_for_render(&explorer.root, path)?;

            Some(render_node(node, path.len()))
        })
        .collect();

    let selected = visible.iter().position(|path| *path == explorer.selected);

    let mut state = ListState::default();
    state.select(selected);

    let title = if explorer.searching {
        format!(" Explorer / Search: {} ", explorer.query)
    } else {
        " Explorer ".to_string()
    };

    let list = List::new(items)
        .block(
            Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(Style::default().fg(if active { ACCENT } else { BORDER }))
                .style(Style::default().bg(BG)),
        )
        .highlight_symbol("› ")
        .highlight_style(
            Style::default()
                .fg(ACCENT)
                .bg(SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        );

    frame.render_stateful_widget(list, area, &mut state);
}

fn render_data(frame: &mut Frame, area: Rect, active: bool, state: &DataViewerState) {
    let title = state
        .table
        .as_ref()
        .map(|table| format!("{}.{}", table.schema, table.name))
        .unwrap_or_else(|| "Data Viewer".to_string());

    let block = panel_block(&title, active);

    if state.loading {
        let widget = Paragraph::new("Loading data...")
            .style(Style::default().fg(MUTED))
            .block(block);

        frame.render_widget(widget, area);
        return;
    }

    if let Some(error) = &state.error {
        let widget = Paragraph::new(error.as_str())
            .style(Style::default().fg(DANGER))
            .block(block);

        frame.render_widget(widget, area);
        return;
    }

    let Some(result) = &state.result else {
        let widget = Paragraph::new("Select a table to view its data.")
            .style(Style::default().fg(MUTED))
            .block(block);

        frame.render_widget(widget, area);
        return;
    };

    if result.columns.is_empty() {
        let widget = Paragraph::new(format!("{} rows affected", result.affected_rows))
            .style(Style::default().fg(MUTED))
            .block(block);

        frame.render_widget(widget, area);
        return;
    }

    if result.rows.is_empty() {
        let widget = Paragraph::new("No rows found.")
            .style(Style::default().fg(MUTED))
            .block(block);

        frame.render_widget(widget, area);
        return;
    }

    let inner_width = area.width.saturating_sub(2);

    let columns = visible_columns(result, state.horizontal_offset, inner_width);

    if columns.is_empty() {
        let widget = Paragraph::new("Terminal is too narrow.")
            .style(Style::default().fg(MUTED))
            .block(block);

        frame.render_widget(widget, area);
        return;
    }

    let first_column = columns.first().map(|(index, _)| index + 1).unwrap_or(0);
    let last_column = columns.last().map(|(index, _)| index + 1).unwrap_or(0);

    let table_title = format!(
        "{}  ({} rows, columns {}-{}/{})",
        title,
        result.rows.len(),
        first_column,
        last_column,
        result.columns.len(),
    );

    let header = Row::new(
        columns
            .iter()
            .map(|(index, _)| Cell::from(result.columns[*index].name.as_str())),
    )
    .style(
        Style::default()
            .fg(ACCENT)
            .bg(PANEL)
            .add_modifier(Modifier::BOLD),
    );

    let rows = result.rows.iter().map(|record| {
        let cells = columns.iter().map(|(index, _)| {
            let value = record
                .get(*index)
                .map(|value| value.display_value())
                .unwrap_or_default();

            Cell::from(value)
        });

        Row::new(cells).style(Style::default().bg(BG))
    });

    let widths = columns
        .iter()
        .map(|(_, width)| Constraint::Length(*width))
        .collect::<Vec<_>>();

    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(
            Style::default()
                .bg(SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        )
        .block(panel_block(&table_title, active));

    let mut table_state = TableState::default();

    table_state.select(Some(state.selected_row.min(result.rows.len() - 1)));

    frame.render_stateful_widget(table, area, &mut table_state);
}

fn render_query(frame: &mut Frame, area: Rect, active: bool, query: &QueryEditor) {
    let block = panel_block("Query Editor", active);
    let inner = block.inner(area);

    let gutter_width = 5usize;

    let lines: Vec<Line> = query
        .lines
        .iter()
        .enumerate()
        .map(|(index, content)| {
            Line::from(vec![
                Span::styled(format!("{:>3} ", index + 1), Style::default().fg(MUTED)),
                Span::styled(content.clone(), Style::default().fg(FG)),
            ])
        })
        .collect();

    // Keep the cursor visible vertically and horizontally.
    let scroll_y = query
        .cursor_row
        .saturating_sub(inner.height.saturating_sub(1) as usize);

    let text_width = inner.width.saturating_sub(gutter_width as u16);

    let scroll_x = query
        .cursor_col
        .saturating_sub(text_width.saturating_sub(1) as usize);

    let paragraph = Paragraph::new(lines)
        .block(block)
        .scroll((scroll_y as u16, scroll_x as u16));

    frame.render_widget(paragraph, area);

    if active && inner.width > 0 && inner.height > 0 {
        let cursor_x =
            inner.x + gutter_width as u16 + query.cursor_col.saturating_sub(scroll_x) as u16;

        let cursor_y = inner.y + query.cursor_row.saturating_sub(scroll_y) as u16;

        if cursor_x < inner.x + inner.width && cursor_y < inner.y + inner.height {
            frame.set_cursor_position((cursor_x, cursor_y));
        }
    }
}

fn render_node_label(node: &TreeNode) -> Line<'static> {
    if let Some(column) = &node.column {
        let mut spans = vec![
            Span::raw(if column.primary_key { "🔑 " } else { "" }),
            Span::raw(column.name.clone()),
            Span::styled(
                format!(" ({})", column.data_type),
                Style::default().fg(MUTED),
            ),
        ];

        spans.push(Span::styled(
            if column.nullable {
                " NULL"
            } else {
                " NOT NULL"
            },
            Style::default().fg(MUTED),
        ));

        Line::from(spans)
    } else {
        Line::from(node.name.clone())
    }
}

fn column_width(result: &QueryResult, index: usize) -> u16 {
    let header_width = result.columns[index].name.chars().count();

    let content_width = result
        .rows
        .iter()
        .map(|row| {
            row.get(index)
                .map(|value| value.display_value().chars().count())
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0);

    header_width.max(content_width).clamp(8, 24) as u16
}

fn visible_columns(result: &QueryResult, start: usize, available_width: u16) -> Vec<(usize, u16)> {
    let mut columns = Vec::new();
    let mut used_width = 0u16;

    for index in start..result.columns.len() {
        let width = column_width(result, index);

        // Ratatui table uses column spacing.
        let required = width.saturating_add(1);

        if !columns.is_empty() && used_width.saturating_add(required) > available_width {
            break;
        }

        let width = if columns.is_empty() {
            width.min(available_width.max(1))
        } else {
            width
        };

        used_width = used_width.saturating_add(width + 1);
        columns.push((index, width));

        if used_width >= available_width {
            break;
        }
    }

    columns
}
