use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::state::{Focus, QueryStatus, State};
use crate::ui::components::{panel_block, spinner_frame};
use crate::ui::theme::*;

const SQL_KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "JOIN", "INNER", "LEFT", "RIGHT", "FULL", "OUTER", "CROSS", "ON",
    "AS", "AND", "OR", "NOT", "IN", "IS", "NULL", "TRUE", "FALSE", "LIKE", "ILIKE", "BETWEEN",
    "EXISTS", "ORDER", "BY", "GROUP", "HAVING", "LIMIT", "OFFSET", "DISTINCT", "UNION", "ALL",
    "INTERSECT", "EXCEPT", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "RETURNING",
    "CREATE", "ALTER", "DROP", "TABLE", "VIEW", "MATERIALIZED", "INDEX", "SCHEMA", "DATABASE",
    "TRUNCATE", "BEGIN", "COMMIT", "ROLLBACK", "WITH", "RECURSIVE", "CASE", "WHEN", "THEN",
    "ELSE", "END", "CAST", "ASC", "DESC", "NULLS", "FIRST", "LAST", "EXPLAIN", "ANALYZE", "SHOW",
    "COUNT", "SUM", "AVG", "MIN", "MAX", "COALESCE", "NOW", "PRIMARY", "KEY", "FOREIGN",
    "REFERENCES", "DEFAULT", "CONSTRAINT", "UNIQUE", "CHECK", "CASCADE", "IF", "GRANT", "REVOKE",
];

pub fn render(frame: &mut Frame, area: Rect, state: &State) {
    let Some(tab) = state.workspace.as_ref().and_then(|ws| ws.active()) else {
        return;
    };

    let focused = state.focus == Focus::Editor;
    let status_part = match tab.execution.status {
        QueryStatus::Executing => {
            format!(" · {} Running… (F6 cancel)", spinner_frame(state.spinner_tick))
        }
        QueryStatus::Success => tab
            .execution
            .duration
            .map(|d| format!(" · ✓ {d:.2?}"))
            .unwrap_or_default(),
        QueryStatus::Failed => " · ✗ failed".into(),
        QueryStatus::Cancelled => " · ⊘ cancelled".into(),
        QueryStatus::Idle => String::new(),
    };
    let hist_part = if !tab.editor.history.is_empty() {
        format!(" · {} hist", tab.editor.history.len())
    } else {
        String::new()
    };
    let title = format!(
        "Query [{}]{status_part}{hist_part}",
        tab.editor.language.label()
    );

    let block = panel_block(&title, focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let line_count = tab.editor.lines.len();
    let gutter_digits = line_count.max(1).to_string().len().max(2);
    let gutter_w = gutter_width(gutter_digits); // digits + " │ "

    let view_h = inner.height as usize;
    let scroll_y = if tab.editor.cursor_row >= view_h {
        tab.editor.cursor_row - view_h + 1
    } else {
        0
    };

    let text_w = (inner.width as usize).saturating_sub(gutter_w);
    let scroll_x = if text_w == 0 {
        0
    } else if tab.editor.cursor_col >= text_w {
        tab.editor.cursor_col - text_w + 1
    } else {
        0
    };

    let mut rendered_lines = Vec::with_capacity(view_h);
    for (row_idx, raw_line) in tab
        .editor
        .lines
        .iter()
        .enumerate()
        .skip(scroll_y)
        .take(view_h)
    {
        let is_active = focused && row_idx == tab.editor.cursor_row;
        let line_num = format!("{:>gutter_digits$} │", row_idx + 1);
        let mut spans = vec![Span::styled(
            line_num,
            Style::default().fg(if is_active { ACCENT } else { MUTED }),
        )];
        spans.push(Span::raw(" "));

        let visible_slice: String = raw_line.chars().skip(scroll_x).take(text_w).collect();
        spans.extend(highlight_sql_line(&visible_slice));

        let mut line = Line::from(spans);
        if is_active {
            line = line.style(Style::default().bg(ACTIVE_LINE_BG));
        }
        rendered_lines.push(line);
    }

    frame.render_widget(Paragraph::new(rendered_lines), inner);

    if focused {
        let x = inner
            .x
            .saturating_add(gutter_w as u16)
            .saturating_add(tab.editor.cursor_col.saturating_sub(scroll_x) as u16);
        let y = inner
            .y
            .saturating_add(tab.editor.cursor_row.saturating_sub(scroll_y) as u16);

        if x < inner.right() && y < inner.bottom() {
            frame.set_cursor_position((x, y));
        }
    }
}

fn highlight_sql_line(line: &str) -> Vec<Span<'static>> {
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut spans = Vec::new();

    while i < len {
        let ch = chars[i];

        // Line comment `-- ...`
        if ch == '-' && i + 1 < len && chars[i + 1] == '-' {
            let rest: String = chars[i..].iter().collect();
            spans.push(Span::styled(
                rest,
                Style::default()
                    .fg(SQL_COMMENT)
                    .add_modifier(Modifier::ITALIC),
            ));
            break;
        }

        // Single-quoted string
        if ch == '\'' {
            let start = i;
            i += 1;
            while i < len {
                if chars[i] == '\'' {
                    if i + 1 < len && chars[i + 1] == '\'' {
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            let s: String = chars[start..i].iter().collect();
            spans.push(Span::styled(s, Style::default().fg(SQL_STRING)));
            continue;
        }

        // Double-quoted identifier
        if ch == '"' {
            let start = i;
            i += 1;
            while i < len {
                if chars[i] == '"' {
                    if i + 1 < len && chars[i + 1] == '"' {
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            let s: String = chars[start..i].iter().collect();
            spans.push(Span::styled(s, Style::default().fg(SQL_IDENT)));
            continue;
        }

        // Number
        if ch.is_ascii_digit() {
            let start = i;
            while i < len && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            spans.push(Span::styled(s, Style::default().fg(SQL_NUMBER)));
            continue;
        }

        // Identifier / Keyword
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let upper = word.to_ascii_uppercase();
            if SQL_KEYWORDS.contains(&upper.as_str()) {
                spans.push(Span::styled(
                    word,
                    Style::default()
                        .fg(SQL_KEYWORD)
                        .add_modifier(Modifier::BOLD),
                ));
            } else {
                spans.push(Span::styled(
            word,
            Style::default().fg(FG),
        ));
            }
            continue;
        }

        // Punctuation / whitespace
        let start = i;
        while i < len
            && !chars[i].is_ascii_alphanumeric()
            && chars[i] != '_'
            && chars[i] != '\''
            && chars[i] != '"'
            && !(chars[i] == '-' && i + 1 < len && chars[i + 1] == '-')
        {
            i += 1;
        }
        let s: String = chars[start..i].iter().collect();
        spans.push(Span::styled(s, Style::default().fg(FG)));
    }

    spans
}

fn gutter_width(gutter_digits: usize) -> usize {
    // Matches `format!("{:>gutter_digits$} │")` + trailing `" "` span.
    gutter_digits + 3
}

#[cfg(test)]
mod tests {
    use super::gutter_width;

    #[test]
    fn gutter_width_matches_rendered_prefix() {
        for digits in [2usize, 3, 4] {
            let rendered = format!("{:>digits$} │ ", 1);
            assert_eq!(gutter_width(digits), rendered.chars().count());
        }
    }
}
