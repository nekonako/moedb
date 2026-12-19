use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Tabs},
};

use crate::state::{QueryStatus, State, TabKind};
use crate::ui::components::spinner_frame;
use crate::ui::theme::{ACCENT, ERROR, MUTED, SELECTED_BG, SUCCESS, WARN};

pub fn render(frame: &mut Frame, area: Rect, state: &State) {
    let Some(ws) = &state.workspace else {
        return;
    };

    if ws.tabs.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No open tabs  (t / Ctrl+T new query · Ctrl+K palette)",
                Style::default().fg(MUTED),
            ))),
            area,
        );
        return;
    }

    let multi_conn = ws.open_connections.len() > 1;
    let titles: Vec<Line> = ws
        .tabs
        .iter()
        .map(|tab| {
            let icon = match tab.kind {
                TabKind::Table => "▦ ",
                TabKind::Query => "✎ ",
                TabKind::Info => "ℹ ",
                TabKind::Plan => "⚡ ",
            };
            let title = if multi_conn {
                format!("{}@{}", tab.title, tab.connection_name)
            } else {
                tab.title.clone()
            };
            let status_span = if tab.viewer.loading || tab.execution.status == QueryStatus::Executing
            {
                Span::styled(
                    format!(" {}", spinner_frame(state.spinner_tick)),
                    Style::default().fg(WARN),
                )
            } else {
                match tab.execution.status {
                    QueryStatus::Success => Span::styled(" ✓", Style::default().fg(SUCCESS)),
                    QueryStatus::Failed => Span::styled(" ✗", Style::default().fg(ERROR)),
                    QueryStatus::Cancelled => Span::styled(" ⊘", Style::default().fg(MUTED)),
                    _ => Span::raw(""),
                }
            };
            Line::from(vec![
                Span::raw(icon),
                Span::raw(title),
                status_span,
            ])
        })
        .collect();

    let tabs = Tabs::new(titles)
        .select(ws.active_tab)
        .highlight_style(
            Style::default()
                .fg(ACCENT)
                .bg(SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        )
        .divider("│")
        .style(Style::default().fg(MUTED));

    frame.render_widget(tabs, area);
}
