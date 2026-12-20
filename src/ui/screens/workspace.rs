use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::{
    state::{Focus, State, TabKind},
    ui::{
        components::{header, panel_block, spinner_frame},
        theme::{ACCENT, FG},
        views,
    },
};

#[derive(Default)]
pub struct WorkspaceRects {
    pub explorer: Option<Rect>,
    pub tabs: Option<Rect>,
    pub editor: Option<Rect>,
    pub results: Option<Rect>,
}

/// Shared pure layout computation used by both rendering and mouse hit-testing.
pub fn compute_layout(area: Rect, state: &State) -> WorkspaceRects {
    let mut rects = WorkspaceRects::default();
    let Some(ws) = &state.workspace else {
        return rects;
    };

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(area);

    let main_area = if ws.zoomed && state.focus == Focus::Explorer {
        rects.explorer = Some(layout[1]);
        return rects;
    } else if ws.zoomed || !ws.show_explorer {
        layout[1]
    } else {
        let sidebar_w = (u64::from(layout[1].width) * u64::from(ws.explorer_pct) / 100) as u16;
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(sidebar_w), Constraint::Min(30)])
            .split(layout[1]);
        rects.explorer = Some(body[0]);
        body[1]
    };

    let right = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(3)])
        .split(main_area);
    rects.tabs = Some(right[0]);

    let Some(tab) = ws.active() else {
        return rects;
    };

    match tab.kind {
        TabKind::Table | TabKind::Info | TabKind::Plan => {
            rects.results = Some(right[1]);
        }
        TabKind::Query => {
            if ws.zoomed && state.focus == Focus::Editor {
                rects.editor = Some(right[1]);
            } else if ws.zoomed && state.focus == Focus::Results {
                rects.results = Some(right[1]);
            } else {
                let editor_h =
                    (u64::from(right[1].height) * u64::from(ws.editor_pct) / 100) as u16;
                let split = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Length(editor_h), Constraint::Min(3)])
                    .split(right[1]);
                rects.editor = Some(split[0]);
                rects.results = Some(split[1]);
            }
        }
    }

    rects
}

pub fn render(frame: &mut Frame, state: &State) {
    let Some(ws) = &state.workspace else {
        return;
    };

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(frame.area());

    let active_conn = ws.active_connection();
    let tx_badge = if ws.in_transaction(active_conn) {
        " [TX]"
    } else {
        " [AUTO]"
    };
    let conn_count = if ws.open_connections.len() > 1 {
        format!(" (+{})", ws.open_connections.len() - 1)
    } else {
        String::new()
    };
    let left = format!("● {active_conn}{conn_count} [{}]{tx_badge}", ws.language.label());

    let mut right_parts = Vec::new();
    if state.is_busy() {
        right_parts.push(format!("{} working", spinner_frame(state.spinner_tick)));
    }
    if ws.zoomed {
        right_parts.push("ZOOM".into());
    }
    if ws.open_connections.len() > 1 {
        right_parts.push("Ctrl+O switch DB".into());
    }
    right_parts.push("Ctrl+K palette · ? help".into());
    let right = right_parts.join(" · ");
    header(frame, layout[0], &left, Some(&right));

    let rects = compute_layout(frame.area(), state);

    if let Some(explorer_area) = rects.explorer {
        views::explorer::render(frame, explorer_area, state);
    }
    if let Some(tabs_area) = rects.tabs {
        views::tabs::render(frame, tabs_area, state);
    }

    match (rects.editor, rects.results, ws.active()) {
        (None, None, None) => {
            let main_area = if ws.zoomed || !ws.show_explorer {
                layout[1]
            } else {
                let sidebar_w = (u64::from(layout[1].width) * u64::from(ws.explorer_pct) / 100) as u16;
                Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Length(sidebar_w), Constraint::Min(30)])
                    .split(layout[1])[1]
            };
            let right = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(1), Constraint::Min(3)])
                .split(main_area);

            let lines = vec![
                Line::from(""),
                Line::from(Span::styled(
                    "  Welcome to dbx",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                hint_line("Enter", "Preview selected table in Explorer"),
                hint_line("Ctrl+K / :", "Command Palette (tables, tabs, saved SQL, actions)"),
                hint_line("i / s", "Describe table info / open sample SQL"),
                hint_line("t / Ctrl+T", "New SQL query tab (F7 EXPLAIN ANALYZE)"),
                hint_line("E / D / gd", "Edit cell / delete row / jump Foreign Key"),
                hint_line("F / < / >", "Freeze col 1 / resize column width"),
                hint_line("T / M", "Toggle TX mode / add parallel DB connection"),
                hint_line("?", "Show all keybindings"),
            ];
            frame.render_widget(
                Paragraph::new(lines).block(panel_block("Workspace", false)),
                right[1],
            );
        }
        (editor_area, results_area, Some(tab)) => {
            if let Some(ea) = editor_area {
                views::editor::render(frame, ea, state);
            }
            if let Some(ra) = results_area {
                views::render_result(
                    frame,
                    ra,
                    tab,
                    state.focus == Focus::Results,
                    state.spinner_tick,
                    state
                        .workspace
                        .as_ref()
                        .is_some_and(|ws| ws.caps_for(&tab.connection_name).cancel),
                );
            }
        }
        _ => {}
    }

    views::statusbar::render(frame, layout[2], state);
}

fn hint_line<'a>(key: &'a str, desc: &'a str) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("    {key:<14}"), Style::default().fg(ACCENT)),
        Span::styled(desc, Style::default().fg(FG)),
    ])
}
