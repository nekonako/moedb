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

use crate::completion::SQL_KEYWORDS;

pub fn render(frame: &mut Frame, area: Rect, state: &State) {
    let Some(tab) = state.workspace.as_ref().and_then(|ws| ws.active()) else {
        return;
    };

    let focused = state.focus == Focus::Editor;
    let status_part = match tab.execution.status {
        QueryStatus::Executing => {
            let cancel_hint = state
                .workspace
                .as_ref()
                .map(|ws| ws.caps_for(&tab.connection_name).cancel)
                .unwrap_or(false);
            format!(
                " · {} Running…{}",
                spinner_frame(state.spinner_tick),
                if cancel_hint { " (F6 cancel)" } else { "" }
            )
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

        // No background band on the active line — it matches the editor
        // background; the ACCENT line number is the sole active-line cue.
        rendered_lines.push(Line::from(spans));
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

    // ── SQL Completion Popup ────────────────────────────────────────────
    if let Some(comp) = state
        .workspace
        .as_ref()
        .map(|w| &w.completion)
        .filter(|c| c.visible())
    {
        const POPUP_ROWS: usize = 8;

        let cursor_x =
            inner.x + gutter_w as u16 + tab.editor.cursor_col.saturating_sub(scroll_x) as u16;
        let cursor_y = inner.y + tab.editor.cursor_row.saturating_sub(scroll_y) as u16;

        let popup_w = comp
            .items
            .iter()
            .map(|i| i.label.chars().count() + i.detail.chars().count() + 6)
            .max()
            .unwrap_or(14)
            .clamp(14, inner.width.saturating_sub(2) as usize) as u16;
        let popup_h = comp.items.len().min(POPUP_ROWS) as u16 + 2;

        // Prefer below the cursor; flip above when there is no room.
        let mut y = cursor_y.saturating_add(1);
        if y.saturating_add(popup_h) > inner.bottom() {
            y = cursor_y.saturating_sub(popup_h);
        }
        let x = cursor_x.min(inner.right().saturating_sub(popup_w));

        let popup_area = Rect::new(x, y, popup_w, popup_h);
        let start = comp.selected.saturating_sub(POPUP_ROWS - 1);

        let rows: Vec<Line> = comp
            .items
            .iter()
            .enumerate()
            .skip(start)
            .take(POPUP_ROWS)
            .map(|(idx, item)| {
                let selected = idx == comp.selected;
                let row_style = if selected {
                    // Uniform selection chip.
                    Style::default().fg(ACCENT).add_modifier(SELECTED_MOD)
                } else {
                    Style::default()
                };
                let detail_span = if item.detail.is_empty() {
                    Span::raw("")
                } else {
                    let pad = (popup_w as usize).saturating_sub(
                        4 + item.label.chars().count() + item.detail.chars().count(),
                    );
                    let detail_style = if selected {
                        Style::default().fg(ACCENT).add_modifier(SELECTED_MOD)
                    } else {
                        Style::default().fg(MUTED)
                    };
                    Span::styled(format!("{}{}", " ".repeat(pad), item.detail), detail_style)
                };
                Line::from(vec![
                    Span::styled(format!("{} ", item.kind.icon()), row_style),
                    Span::styled(item.label.clone(), row_style),
                    detail_span,
                ])
            })
            .collect();

        frame.render_widget(ratatui::widgets::Clear, popup_area);
        // Render the frame first (border + background), then the rows on top of
        // the inner area — otherwise the Block's background style would paint
        // over the rows and hide the selected row's highlight.
        let popup_block = ratatui::widgets::Block::bordered()
            .border_style(Style::default().fg(MUTED))
            .title(Span::styled(" completion ", Style::default().fg(MUTED)))
            .style(Style::default().bg(PANEL_BG));
        let popup_inner = popup_block.inner(popup_area);
        frame.render_widget(popup_block, popup_area);
        frame.render_widget(Paragraph::new(rows), popup_inner);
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
                spans.push(Span::styled(word, Style::default().fg(FG)));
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
