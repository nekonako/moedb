use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::database::DbCapabilities;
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

/// Editor hints for full-SQL connections (PostgreSQL): EXPLAIN + cancel.
const EDITOR_HINTS_FULL: &[(&str, &str)] = &[
    ("F5/^R", "run"),
    ("F7", "explain"),
    ("^S", "save"),
    ("F6/^X", "cancel"),
    ("^P/^N", "hist"),
    ("Esc", "results"),
];
/// Same, minus cancellation (driver has no query canceller).
const EDITOR_HINTS_NO_CANCEL: &[(&str, &str)] = &[
    ("F5/^R", "run"),
    ("F7", "explain"),
    ("^S", "save"),
    ("^P/^N", "hist"),
    ("Esc", "results"),
];
/// Same, minus EXPLAIN (driver has no EXPLAIN ANALYZE).
const EDITOR_HINTS_NO_EXPLAIN: &[(&str, &str)] = &[
    ("F5/^R", "run"),
    ("^S", "save"),
    ("F6/^X", "cancel"),
    ("^P/^N", "hist"),
    ("Esc", "results"),
];
/// Console-only drivers (Redis & friends): run/save/history/results only.
const EDITOR_HINTS_PLAIN: &[(&str, &str)] = &[
    ("F5/^R", "run"),
    ("^S", "save"),
    ("^P/^N", "hist"),
    ("Esc", "results"),
];

fn editor_hints(caps: DbCapabilities) -> &'static [(&'static str, &'static str)] {
    match (caps.explain_analyze, caps.cancel) {
        (true, true) => EDITOR_HINTS_FULL,
        (true, false) => EDITOR_HINTS_NO_CANCEL,
        (false, true) => EDITOR_HINTS_NO_EXPLAIN,
        (false, false) => EDITOR_HINTS_PLAIN,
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
        Focus::Editor => {
            let caps = state
                .workspace
                .as_ref()
                .map(|ws| {
                    let conn = ws
                        .active()
                        .map(|t| t.connection_name.as_str())
                        .unwrap_or(ws.connection_name.as_str());
                    ws.caps_for(conn)
                })
                .unwrap_or_default();
            editor_hints(caps)
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_hints_gate_driver_features() {
        let pg = DbCapabilities {
            explain_analyze: true,
            cancel: true,
            ..DbCapabilities::default()
        };
        let hints = editor_hints(pg);
        assert!(hints.iter().any(|(k, _)| *k == "F7"));
        assert!(hints.iter().any(|(k, _)| *k == "F6/^X"));

        let redis = DbCapabilities::default();
        let hints = editor_hints(redis);
        assert!(!hints.iter().any(|(k, _)| *k == "F7"));
        assert!(!hints.iter().any(|(k, _)| *k == "F6/^X"));
        assert!(hints.iter().any(|(k, _)| *k == "F5/^R"));

        let mixed = DbCapabilities {
            cancel: true,
            ..DbCapabilities::default()
        };
        let hints = editor_hints(mixed);
        assert!(hints.iter().any(|(k, _)| *k == "F6/^X"));
        assert!(!hints.iter().any(|(k, _)| *k == "F7"));
    }
}
