use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, List, ListItem, ListState, Paragraph, Row, Table, TableState},
};

use crate::{app::Focus, config::Config, ui::tree::{LoadState, NodeKind}};

use super::super::{
    components::{footer, header, panel_block},
    theme::*,
};
use crate::app::QueryEditor;
use crate::ui::tree::ExplorerState;

const TABLES: [&str; 3] = ["users", "posts", "comments"];

const USERS: [[&str; 4]; 5] = [
    ["01901", "nekonako", "neko@example.com", "admin"],
    ["01902", "alice", "alice@example.com", "user"],
    ["01903", "bob", "bob@example.com", "user"],
    ["01904", "charlie", "charlie@example.com", "editor"],
    ["01905", "david", "david@example.com", "user"],
];

const POSTS: [[&str; 4]; 5] = [
    ["001", "Hello World", "nekonako", "published"],
    ["002", "Rust Tutorial", "alice", "published"],
    ["003", "Database Design", "bob", "draft"],
    ["004", "TUI Development", "charlie", "published"],
    ["005", "Go Backend", "david", "draft"],
];

const COMMENTS: [[&str; 4]; 5] = [
    ["001", "Great article", "alice", "001"],
    ["002", "Very useful", "bob", "001"],
    ["003", "Nice tutorial", "david", "002"],
    ["004", "Thanks!", "alice", "003"],
    ["005", "Interesting", "charlie", "004"],
];

pub fn render(
    frame: &mut Frame,
    config: &Config,
    connection_names: &[String],
    focus: Focus,
    explorer: &ExplorerState,
    query: &QueryEditor,
    selected_connection: usize,
    selected_table: usize,
    selected_row: usize,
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

    render_data(
        frame,
        content[1],
        focus == Focus::Data,
        selected_table,
        selected_row,
    );

    footer(
        frame,
        layout[3],
        vec![
            ("↑↓", "Navigate"),
            ("Space", "Expand"),
            ("Enter", "Open"),
            ("/", "Search"),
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

        let marker = if node.is_expandable() {
            if node.expanded { "▾ " } else { "▸ " }
        } else {
            "  "
        };

        let icon = node.kind.icon();

        let indicator = match node.load_state {
            LoadState::Unloaded => "",
            LoadState::Loading => " ...",
            LoadState::Loaded => "",
        };

        let color = match node.kind {
            NodeKind::Database => ACCENT,
            NodeKind::Table => FG,
            NodeKind::View => Color::Cyan,
            NodeKind::Columns => ACCENT,
            _ => MUTED,
        };

        ListItem::new(Line::from(vec![
            Span::raw(format!("{indent}{marker}")),
            Span::styled(format!("{icon} "), Style::default().fg(color)),
            Span::styled(
                format!("{}{indicator}", node.name),
                Style::default().fg(color),
            ),
        ]))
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

fn render_data(
    frame: &mut Frame,
    area: Rect,
    active: bool,
    selected_table: usize,
    selected_row: usize,
) {
    let table_name = TABLES.get(selected_table).copied().unwrap_or("users");

    let (headers, data): ([&str; 4], &[[&str; 4]; 5]) = match selected_table {
        1 => (["id", "title", "author", "status"], &POSTS),
        2 => (["id", "content", "author", "post_id"], &COMMENTS),
        _ => (["id", "username", "email", "role"], &USERS),
    };

    let header = Row::new(headers.iter().map(|name| Cell::from(*name))).style(
        Style::default()
            .fg(ACCENT)
            .bg(PANEL)
            .add_modifier(Modifier::BOLD),
    );

    let rows = data.iter().map(|record| {
        let cells = record.iter().enumerate().map(|(i, value)| {
            Cell::from(*value).style(Style::default().fg(match i {
                0 => MUTED,
                1 => FG,
                2 => ACCENT,
                _ => Color::Rgb(170, 155, 144),
            }))
        });

        Row::new(cells).style(Style::default().bg(BG))
    });

    let fmt = &format!("public.{}  (5 rows)", table_name);
    let table = Table::new(
        rows,
        [
            Constraint::Percentage(15),
            Constraint::Percentage(30),
            Constraint::Percentage(35),
            Constraint::Percentage(20),
        ],
    )
    .header(header)
    .row_highlight_style(
        Style::default()
            .bg(SELECTED_BG)
            .add_modifier(Modifier::BOLD),
    )
    .block(panel_block(fmt, active));

    let mut state = TableState::default();
    state.select(Some(selected_row));

    frame.render_stateful_widget(table, area, &mut state);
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
