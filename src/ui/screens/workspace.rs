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
    pub header: Option<Rect>,
    pub explorer: Option<Rect>,
    pub tabs: Option<Rect>,
    pub editor: Option<Rect>,
    pub results: Option<Rect>,
    /// Welcome/hints panel area, only set when there is no active tab.
    pub landing: Option<Rect>,
    pub statusbar: Option<Rect>,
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
    rects.header = Some(layout[0]);
    rects.statusbar = Some(layout[2]);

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
        // No tab open: the body below the tab strip is the landing panel.
        rects.landing = Some(right[1]);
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
                let editor_h = (u64::from(right[1].height) * u64::from(ws.editor_pct) / 100) as u16;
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

    let rects = compute_layout(frame.area(), state);

    let active_conn = ws.active_connection();
    // Mode badge: the connection's guard state; 🔒 marks config-locked modes.
    let mode_badge = {
        let mode = ws.mode_for(active_conn);
        let locked = state
            .connections
            .items
            .iter()
            .any(|c| c.name == active_conn && c.locked_mode.is_some());
        let marker = match mode {
            crate::mode::DbMode::ReadOnly if ws.caps_for(active_conn).server_read_only => {
                format!(" {}", mode.label())
            }
            // Soft read-only: the driver has no server-side enforcement.
            crate::mode::DbMode::ReadOnly => format!(" {}⚠", mode.label()),
            _ => format!(" {}", mode.label()),
        };
        format!("{marker}{}", if locked { "🔒" } else { "" })
    };
    let conn_count = if ws.open_connections.len() > 1 {
        format!(" (+{})", ws.open_connections.len() - 1)
    } else {
        String::new()
    };
    let left = format!(
        "● {active_conn}{conn_count} [{}]{mode_badge}",
        ws.language.label()
    );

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
    if let Some(header_area) = rects.header {
        header(frame, header_area, &left, Some(&right));
    }

    if let Some(explorer_area) = rects.explorer {
        views::explorer::render(frame, explorer_area, state);
    }
    if let Some(tabs_area) = rects.tabs {
        views::tabs::render(frame, tabs_area, state);
    }

    match (rects.editor, rects.results, ws.active()) {
        (None, None, None) => {
            let Some(landing) = rects.landing else {
                return;
            };
            let lines = vec![
                Line::from(""),
                Line::from(Span::styled(
                    "  Welcome to moedb",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                hint_line("Enter", "Preview selected table in Explorer"),
                hint_line(
                    "Ctrl+K / :",
                    "Command Palette (tables, tabs, saved SQL, actions)",
                ),
                hint_line("i / s", "Describe table info / open sample SQL"),
                hint_line("t / Ctrl+T", "New SQL query tab (F7 EXPLAIN ANALYZE)"),
                hint_line(
                    "i / E / D / gd",
                    "Insert row / edit cell / delete row / jump FK",
                ),
                hint_line("F / < / >", "Freeze col 1 / resize column width"),
                hint_line("M", "Add parallel DB connection"),
                hint_line("?", "Show all keybindings"),
            ];
            frame.render_widget(
                Paragraph::new(lines).block(panel_block("Workspace", false)),
                landing,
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

    if let Some(statusbar_area) = rects.statusbar {
        views::statusbar::render(frame, statusbar_area, state);
    }
}

fn hint_line<'a>(key: &'a str, desc: &'a str) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("    {key:<14}"), Style::default().fg(ACCENT)),
        Span::styled(desc, Style::default().fg(FG)),
    ])
}
