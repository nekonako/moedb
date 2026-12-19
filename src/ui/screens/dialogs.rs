use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::database::adapters::postgres::projection::{build_update_sql, format_cell_sql};
use crate::state::connections::FORM_FIELDS;
use crate::state::{ConnectionFormState, Dialog, PaletteState, State};
use crate::ui::components::{centered_fixed, centered_rect, clear_modal, footer};
use crate::ui::theme::*;

pub fn render(frame: &mut Frame, state: &State) {
    let Some(dialog) = &state.dialog else {
        return;
    };
    let area = frame.area();

    match dialog {
        Dialog::ConnectionForm(form) => render_connection_form(frame, area, form),
        Dialog::UrlImportPrompt { url, error } => {
            render_url_import(frame, area, url, error.as_deref())
        }
        Dialog::DeleteConfirm { name, .. } => render_delete_confirm(frame, area, name),
        Dialog::Help => render_help(frame, area),
        Dialog::CommandPalette(pal) => render_palette(frame, area, pal),
        Dialog::Inspect {
            title,
            content,
            scroll,
        } => render_inspect(frame, area, title, content, *scroll),
        Dialog::ExportPrompt { path, error, .. } => {
            render_export_prompt(frame, area, path, error.as_deref())
        }
        Dialog::SaveQueryPrompt { name, error, .. } => {
            render_save_query_prompt(frame, area, name, error.as_deref())
        }
        Dialog::FilterPrompt { value, .. } => render_filter_prompt(frame, area, value),
        Dialog::EditCell {
            schema,
            table,
            column,
            pg_type,
            value,
            is_null,
            pk_conditions,
            ..
        } => render_edit_cell(
            frame,
            area,
            schema,
            table,
            column,
            pg_type,
            value,
            *is_null,
            pk_conditions,
        ),
        Dialog::DeleteRowConfirm { sql, .. } => render_delete_row_confirm(frame, area, sql),
        Dialog::ConfirmDestructiveSql { sql, reason, .. } => {
            render_destructive_confirm(frame, area, sql, reason)
        }
    }
}

fn render_connection_form(frame: &mut Frame, area: Rect, form: &ConnectionFormState) {
    let title = if form.editing_index.is_some() {
        "Edit PostgreSQL Connection"
    } else {
        "New PostgreSQL Connection"
    };
    let modal = centered_fixed(62, 19, area);
    let inner = clear_modal(frame, modal, title, ACCENT);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(10),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);

    let mut lines = Vec::new();
    for (i, label) in FORM_FIELDS.iter().enumerate() {
        let active = i == form.active_field;
        let (shown, cursor) = if i == 6 {
            (format!("‹ {} ›", form.ssl_mode.as_str()), "")
        } else if i == 5 {
            ("•".repeat(form.fields[i].chars().count()), if active { "█" } else { "" })
        } else {
            (form.fields[i].clone(), if active { "█" } else { "" })
        };
        let label_style = if active {
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(MUTED)
        };
        let value_style = if active {
            Style::default().fg(FG).bg(SELECTED_BG)
        } else {
            Style::default().fg(FG)
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {label:<10} "), label_style),
            Span::styled(format!(" {shown}{cursor} "), value_style),
        ]));
        lines.push(Line::from(""));
    }

    frame.render_widget(Paragraph::new(lines), chunks[1]);

    if let Some(err) = &form.error {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!("  ✗ {err}"),
                Style::default().fg(ERROR),
            ))),
            chunks[2],
        );
    }

    footer(
        frame,
        chunks[3],
        &[
            ("Tab/↑↓", "field"),
            ("Ctrl+L", "URL"),
            ("←/→", "ssl"),
            ("Enter", "save"),
            ("Esc", "cancel"),
        ],
    );
}

fn render_url_import(frame: &mut Frame, area: Rect, url: &str, error: Option<&str>) {
    let modal = centered_fixed(68, 9, area);
    let inner = clear_modal(frame, modal, "Import PostgreSQL URL", ACCENT);
    let mut lines = vec![
        Line::from(Span::styled(
            "  Paste postgres://user:pass@host:port/db?sslmode=disable",
            Style::default().fg(MUTED),
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("  {url}█ "),
            Style::default().fg(FG).bg(SELECTED_BG),
        )),
        Line::from(""),
    ];
    if let Some(err) = error {
        lines.push(Line::from(Span::styled(
            format!("  ✗ {err}"),
            Style::default().fg(ERROR),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            "  Enter parse · Esc back to form",
            Style::default().fg(MUTED),
        )));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_palette(frame: &mut Frame, area: Rect, pal: &PaletteState) {
    let modal = centered_rect(72, 68, area);
    let inner = clear_modal(frame, modal, "Command Palette (Ctrl+K)", ACCENT);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(inner);

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("  > ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(format!("{}█", pal.query), Style::default().fg(FG)),
        ])),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "─".repeat(chunks[1].width as usize),
            Style::default().fg(MUTED),
        ))),
        chunks[1],
    );

    let filtered = pal.filtered_indices();
    let max_rows = chunks[2].height as usize;
    let scroll_top = if pal.selected >= max_rows && max_rows > 0 {
        pal.selected - max_rows + 1
    } else {
        0
    };

    let lines: Vec<Line> = filtered
        .iter()
        .enumerate()
        .skip(scroll_top)
        .take(max_rows)
        .map(|(vis_i, &idx)| {
            let item = &pal.items[idx];
            let selected = vis_i == pal.selected;
            let cat_color = match item.category {
                "TABLE" => SUCCESS,
                "TAB" => ACCENT,
                "SAVED" => WARN,
                "CONN" => SQL_IDENT,
                "HIST" => MUTED,
                _ => FG,
            };
            let mut line = Line::from(vec![
                Span::styled(
                    format!("  {:<7}", item.category),
                    Style::default().fg(cat_color).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("{:<36}", item.label), Style::default().fg(FG)),
                Span::styled(format!(" {}", item.detail), Style::default().fg(MUTED)),
            ]);
            if selected {
                line = line.style(Style::default().bg(CELL_SELECTED_BG).add_modifier(Modifier::BOLD));
            }
            line
        })
        .collect();

    if lines.is_empty() {
        frame.render_widget(
            Paragraph::new("  No matching commands or objects").style(Style::default().fg(MUTED)),
            chunks[2],
        );
    } else {
        frame.render_widget(Paragraph::new(lines), chunks[2]);
    }

    footer(
        frame,
        chunks[3],
        &[("↑↓/^P^N", "move"), ("Enter", "run"), ("Esc", "close")],
    );
}

fn render_delete_confirm(frame: &mut Frame, area: Rect, name: &str) {
    let modal = centered_fixed(50, 7, area);
    let inner = clear_modal(frame, modal, "Delete Connection", ERROR);
    let text = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Delete ", Style::default().fg(FG)),
            Span::styled(name, Style::default().fg(ERROR).add_modifier(Modifier::BOLD)),
            Span::styled(" from config.toml?", Style::default().fg(FG)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("  y / Enter", Style::default().fg(ERROR).add_modifier(Modifier::BOLD)),
            Span::styled(" delete    ", Style::default().fg(MUTED)),
            Span::styled("n / Esc", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(" cancel", Style::default().fg(MUTED)),
        ]),
    ];
    frame.render_widget(Paragraph::new(text), inner);
}

#[allow(clippy::too_many_arguments)]
fn render_edit_cell(
    frame: &mut Frame,
    area: Rect,
    schema: &str,
    table: &str,
    column: &str,
    pg_type: &str,
    value: &str,
    is_null: bool,
    pk_conditions: &[(String, String)],
) {
    let modal = centered_fixed(72, 12, area);
    let title = format!("Edit Cell: {column} ({pg_type})");
    let inner = clear_modal(frame, modal, &title, WARN);

    let val_sql = format_cell_sql(value, is_null, pg_type);
    let sql_preview = build_update_sql(schema, table, column, &val_sql, pk_conditions);
    let displayed = if is_null {
        "NULL".to_string()
    } else {
        format!("{value}█")
    };

    let lines = vec![
        Line::from(Span::styled("  New value:", Style::default().fg(MUTED))),
        Line::from(Span::styled(
            format!("  {displayed} "),
            Style::default().fg(if is_null { WARN } else { FG }).bg(SELECTED_BG),
        )),
        Line::from(""),
        Line::from(Span::styled("  SQL Preview:", Style::default().fg(MUTED))),
        Line::from(Span::styled(
            format!("  {sql_preview}"),
            Style::default().fg(ACCENT),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "  Ctrl+N toggle NULL · Enter execute & refresh · Esc cancel",
            Style::default().fg(MUTED),
        )),
    ];
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn render_delete_row_confirm(frame: &mut Frame, area: Rect, sql: &str) {
    let modal = centered_fixed(72, 9, area);
    let inner = clear_modal(frame, modal, "Delete Row", ERROR);
    let lines = vec![
        Line::from(Span::styled(
            "  Execute the following DELETE statement?",
            Style::default().fg(FG).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(format!("  {sql}"), Style::default().fg(ERROR))),
        Line::from(""),
        Line::from(vec![
            Span::styled("  y / Enter", Style::default().fg(ERROR).add_modifier(Modifier::BOLD)),
            Span::styled(" delete & refresh    ", Style::default().fg(MUTED)),
            Span::styled("n / Esc", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(" cancel", Style::default().fg(MUTED)),
        ]),
    ];
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn render_destructive_confirm(frame: &mut Frame, area: Rect, sql: &str, reason: &str) {
    let modal = centered_fixed(74, 11, area);
    let inner = clear_modal(frame, modal, "⚠ Destructive SQL Guard", ERROR);
    let preview: String = sql.lines().take(3).collect::<Vec<_>>().join(" ");
    let lines = vec![
        Line::from(Span::styled(
            format!("  {reason}"),
            Style::default().fg(WARN).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("  {preview}"),
            Style::default().fg(ERROR),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("  y", Style::default().fg(ERROR).add_modifier(Modifier::BOLD)),
            Span::styled(" run anyway    ", Style::default().fg(MUTED)),
            Span::styled("n / Esc", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(" cancel (safe)", Style::default().fg(MUTED)),
        ]),
    ];
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn render_inspect(frame: &mut Frame, area: Rect, title: &str, content: &str, scroll: u16) {
    let modal = centered_rect(78, 72, area);
    let inner = clear_modal(frame, modal, title, ACCENT);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(1)])
        .split(inner);

    let total = content.lines().count().max(1);
    let p = Paragraph::new(content.to_string())
        .style(Style::default().fg(FG))
        .wrap(Wrap { trim: false })
        .scroll((scroll, 0));
    frame.render_widget(p, chunks[0]);

    let hint = format!(
        "j/k scroll · PgUp/PgDn jump · Esc close    line {}/{total}",
        (scroll as usize + 1).min(total)
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(hint, Style::default().fg(MUTED)))),
        chunks[1],
    );
}

fn render_export_prompt(frame: &mut Frame, area: Rect, path: &str, error: Option<&str>) {
    let modal = centered_fixed(58, 9, area);
    let inner = clear_modal(frame, modal, "Export Result", ACCENT);
    let mut lines = vec![
        Line::from(Span::styled(
            "  Output path (.csv or .json):",
            Style::default().fg(MUTED),
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("  {path}█ "),
            Style::default().fg(FG).bg(SELECTED_BG),
        )),
        Line::from(""),
    ];
    if let Some(err) = error {
        lines.push(Line::from(Span::styled(
            format!("  ✗ {err}"),
            Style::default().fg(ERROR),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            "  Enter export · Esc cancel",
            Style::default().fg(MUTED),
        )));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_save_query_prompt(frame: &mut Frame, area: Rect, name: &str, error: Option<&str>) {
    let modal = centered_fixed(58, 9, area);
    let inner = clear_modal(frame, modal, "Save Query Snippet", ACCENT);
    let mut lines = vec![
        Line::from(Span::styled(
            "  Snippet name (access later via Ctrl+K):",
            Style::default().fg(MUTED),
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("  {name}█ "),
            Style::default().fg(FG).bg(SELECTED_BG),
        )),
        Line::from(""),
    ];
    if let Some(err) = error {
        lines.push(Line::from(Span::styled(
            format!("  ✗ {err}"),
            Style::default().fg(ERROR),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            "  Enter save · Esc cancel",
            Style::default().fg(MUTED),
        )));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_filter_prompt(frame: &mut Frame, area: Rect, value: &str) {
    let modal = centered_fixed(64, 8, area);
    let inner = clear_modal(frame, modal, "SQL WHERE Filter", ACCENT);
    let lines = vec![
        Line::from(Span::styled(
            "  Condition (leave empty to clear):",
            Style::default().fg(MUTED),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("  WHERE ", Style::default().fg(SQL_KEYWORD).add_modifier(Modifier::BOLD)),
            Span::styled(format!("{value}█ "), Style::default().fg(FG).bg(SELECTED_BG)),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "  e.g. status = 'active' AND id > 10   ·  Ctrl+U clear · Enter apply",
            Style::default().fg(MUTED),
        )),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_help(frame: &mut Frame, area: Rect) {
    let modal = centered_rect(84, 86, area);
    let inner = clear_modal(frame, modal, "Keybindings", ACCENT);

    let sections = vec![
        section("GLOBAL / LAYOUT"),
        kv("Ctrl+K / :", "Command Palette (tables, tabs, saved SQL, history)"),
        kv("1/2/3  Tab/S-Tab", "Focus Explorer / Editor / Results"),
        kv("t / Ctrl+T / ^W", "New query tab / close active tab"),
        kv("[ / ]  Ctrl+Tab", "Previous / next tab (multi-connection aware)"),
        kv("b / z / T / M", "Sidebar / zoom / toggle TX / add parallel DB"),
        kv("C / q / Ctrl+C", "Disconnect active DB / quit dbx"),
        Line::from(""),
        section("CONNECTIONS"),
        kv("j/k  Enter  u", "Navigate / connect / import postgres:// URL"),
        kv("a / e / d", "Add / edit / delete connection (Ctrl+L URL in form)"),
        Line::from(""),
        section("EXPLORER"),
        kv("h/j/k/l  Space", "Move / collapse / expand / toggle"),
        kv("Enter / i / s / y", "Preview / schema info / sample SQL / yank name"),
        kv("/  r", "Live search / refresh node"),
        Line::from(""),
        section("QUERY EDITOR"),
        kv("F5/^R/^↵  Alt+↵", "Run stmt at cursor / run all statements"),
        kv("F7 / F6 / ^S", "EXPLAIN ANALYZE / cancel query / save snippet"),
        kv("Ctrl+P / Ctrl+N", "Persistent query history prev / next"),
        kv("Ctrl+V / Ctrl+U", "Paste register / kill line start"),
        Line::from(""),
        section("RESULTS GRID (Mouse click & scroll enabled)"),
        kv("h/j/k/l  0/$  gg/G", "Move cell / jump columns & rows"),
        kv("gd / E / D", "Jump Foreign Key / edit cell / delete row (PK)"),
        kv("< / > / = / F", "Shrink / widen / reset col / freeze col 1"),
        kv("o / f / / / n/p", "Sort / WHERE filter / search / DB page"),
        kv("v / V / y / Y / x", "Inspect cell/row / yank cell/row / export CSV/JSON"),
    ];

    frame.render_widget(Paragraph::new(sections), inner);
}

fn section(title: &str) -> Line<'static> {
    Line::from(Span::styled(
        format!("  {title}"),
        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
    ))
}

fn kv(key: &str, desc: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("    {key:<20}"), Style::default().fg(WARN)),
        Span::styled(desc.to_string(), Style::default().fg(FG)),
    ])
}
