use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::state::{Focus, NoticeKind, State, TabKind};
use crate::ui::theme::{ACCENT, ERROR, MUTED, SUCCESS, WARN};

pub fn render(frame: &mut Frame, area: Rect, state: &State) {
    let (mode_label, mode_bg) = active_mode(state);

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(11), Constraint::Min(10)])
        .split(area);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!("{mode_label:^10}"),
            Style::default()
                .fg(Color::Black)
                .bg(mode_bg)
                .add_modifier(Modifier::BOLD),
        ))),
        chunks[0],
    );

    if let Some(notice) = &state.notice {
        let (prefix, color) = match notice.kind {
            NoticeKind::Info => ("ℹ ", ACCENT),
            NoticeKind::Success => ("✓ ", SUCCESS),
            NoticeKind::Error => ("✗ ", ERROR),
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    format!(" {prefix}"),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
                Span::styled(notice.message.as_str(), Style::default().fg(color)),
            ])),
            chunks[1],
        );
        return;
    }

    let hints = context_hints(state);
    let spans: Vec<Span> = hints
        .iter()
        .flat_map(|(k, d)| {
            vec![
                Span::styled(
                    format!(" {k}"),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!(" {d} "), Style::default().fg(MUTED)),
            ]
        })
        .collect();

    frame.render_widget(Paragraph::new(Line::from(spans)), chunks[1]);
}

fn active_mode(state: &State) -> (&'static str, Color) {
    if state.dialog.is_some() {
        return ("MODAL", WARN);
    }
    match state.focus {
        Focus::Explorer => {
            if state
                .workspace
                .as_ref()
                .map(|w| w.explorer.searching)
                .unwrap_or(false)
            {
                ("SEARCH", WARN)
            } else {
                ("EXPLORER", ACCENT)
            }
        }
        Focus::Editor => ("INSERT", SUCCESS),
        Focus::Results => {
            if state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .map(|t| t.viewer.searching)
                .unwrap_or(false)
            {
                ("SEARCH", WARN)
            } else {
                ("RESULTS", Color::Blue)
            }
        }
    }
}

fn context_hints(state: &State) -> &'static [(&'static str, &'static str)] {
    match state.focus {
        Focus::Explorer => &[
            ("Enter", "open"),
            ("i", "info"),
            ("s", "sql"),
            ("y", "yank"),
            ("/", "search"),
            ("^K", "palette"),
            ("?", "help"),
        ],
        Focus::Editor => &[
            ("F5/^R", "run"),
            ("F7", "explain"),
            ("^S", "save"),
            ("F6/^X", "cancel"),
            ("^P/^N", "hist"),
            ("Esc", "results"),
        ],
        Focus::Results => {
            let is_table = state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .map(|t| t.kind == TabKind::Table)
                .unwrap_or(false);
            if is_table {
                &[
                    ("hjkl", "cell"),
                    ("E/D", "edit/del"),
                    ("gd", "FK"),
                    ("F/<>", "pin/size"),
                    ("o/f", "sort/WHERE"),
                    ("x", "export"),
                    ("^K", "palette"),
                ]
            } else {
                &[
                    ("hjkl", "cell"),
                    ("Enter/V", "inspect"),
                    ("/", "search"),
                    ("F/<>", "pin/size"),
                    ("x", "export"),
                    ("i", "editor"),
                    ("^K", "palette"),
                ]
            }
        }
    }
}
