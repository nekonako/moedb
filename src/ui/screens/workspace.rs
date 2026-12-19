use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Tabs},
};

use crate::state::{Focus, State, explorer::TreeNode};
use crate::ui::{components::*, theme::*, views};
use crate::{database::NodeKind, state::explorer::LoadState};

pub fn render(frame: &mut Frame, state: &State) {
    let Some(ws) = &state.workspace else { return };

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(frame.area());

    header(frame, layout[0], &format!("● {}", ws.connection_name));

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(28), Constraint::Min(40)])
        .split(layout[1]);

    render_explorer(frame, body[0], state);

    let right = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(3)])
        .split(body[1]);

    let titles: Vec<Line> = ws
        .tabs
        .iter()
        .map(|t| Line::from(t.title.clone()))
        .collect();
    let tabs = Tabs::new(titles)
        .select(ws.active_tab)
        .highlight_style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        .divider("│");
    frame.render_widget(tabs, right[0]);

    if let Some(tab) = ws.active() {
        match tab.kind {
            crate::state::tab::TabKind::Table => {
                views::render_result(frame, right[1], &tab.viewer, state.focus == Focus::Results)
            }
            crate::state::tab::TabKind::Query => {
                let split = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
                    .split(right[1]);
                render_editor(frame, split[0], state);
                views::render_result(frame, split[1], &tab.viewer, state.focus == Focus::Results);
            }
        }
    } else {
        frame.render_widget(
            Paragraph::new("Ctrl-T new query · select a table in explorer")
                .style(Style::default().fg(MUTED))
                .block(panel_block("Workspace", false)),
            right[1],
        );
    }

    let footer_text = state.notice.clone().unwrap_or_else(|| {
        "Tab focus · Enter expand/open · Ctrl-⏎ run · PgUp/PgDn page · q quit".into()
    });
 
    frame.render_widget(
        Paragraph::new(format!(" {footer_text}")).style(Style::default().fg(MUTED)),
        layout[2],
    );
}

fn render_explorer(frame: &mut Frame, area: ratatui::layout::Rect, state: &State) {
    let ws = state.workspace.as_ref().unwrap();
    let focused = state.focus == Focus::Explorer;

    let mut lines = vec![];
    let visible = ws.explorer.visible_paths();
    for path in &visible {
        let Some(node) = ws.explorer.node_at(path) else {
            continue;
        };
        lines.push(node_line(
            node,
            path.len(),
            path == &ws.explorer.selected && focused,
        ));
    }

    frame.render_widget(
        Paragraph::new(lines).block(panel_block("Explorer", focused)),
        area,
    );
}

fn node_line(node: &TreeNode, depth: usize, selected: bool) -> Line<'static> {
    let indent = "  ".repeat(depth);
    let icon = match node.node.kind {
        NodeKind::Schema => "▤",
        NodeKind::Table => "▧",
        NodeKind::View => "◇",
        NodeKind::Column | NodeKind::Field => "·",
        NodeKind::Key => "⚿",
        NodeKind::Group => "▦",
    };
    let marker = if !node.node.has_children {
        "  "
    } else if node.load_state == LoadState::Loading {
        "… "
    } else if node.expanded {
        "▾ "
    } else {
        "▸ "
    };

    let mut spans = vec![
        Span::raw(format!("{indent}{marker}{icon} ")),
        Span::styled(node.node.name.clone(), Style::default().fg(FG)),
    ];
    if let Some(detail) = &node.node.detail {
        spans.push(Span::styled(
            format!(" ({detail})"),
            Style::default().fg(MUTED),
        ));
    }

    let line = Line::from(spans);
    if selected {
        line.style(Style::default().bg(SELECTED_BG))
    } else {
        line
    }
}

fn render_editor(frame: &mut Frame, area: ratatui::layout::Rect, state: &State) {
    let focused = state.focus == Focus::Editor;
    let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
        return;
    };

    let text = tab.editor.lines.join("\n");
    frame.render_widget(
        Paragraph::new(text).block(panel_block("Query (Ctrl-⏎ run)", focused)),
        area,
    );

    if focused {
        frame.set_cursor_position((
            area.x + tab.editor.cursor_col as u16 + 1,
            area.y + tab.editor.cursor_row as u16 + 1,
        ));
    }
}
