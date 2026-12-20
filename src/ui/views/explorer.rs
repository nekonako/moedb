use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::database::NodeKind;
use crate::state::explorer::{LoadState, TreeNode};
use crate::state::{Focus, State};
use crate::ui::components::{panel_block, spinner_frame};
use crate::ui::theme::{ACCENT, FG, MUTED, SELECTED_MOD, WARN};

pub fn render(frame: &mut Frame, area: Rect, state: &State) {
    let Some(ws) = &state.workspace else {
        return;
    };

    let focused = state.focus == Focus::Explorer;
    let show_search = ws.explorer.searching || !ws.explorer.search.is_empty();
    let title = if !ws.explorer.search.is_empty() {
        format!("Explorer [/{}]", ws.explorer.search)
    } else {
        "Explorer".to_string()
    };

    let block = panel_block(&title, focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let (tree_area, search_area) = if show_search && inner.height > 2 {
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(1), Constraint::Length(1)])
            .split(inner);
        (split[0], Some(split[1]))
    } else {
        (inner, None)
    };

    let visible = ws.explorer.visible_paths();
    let selected_idx = visible.iter().position(|p| p == &ws.explorer.selected);

    // Keep the selected node vertically centered/in view.
    let height = tree_area.height as usize;
    let scroll_top = match selected_idx {
        Some(idx) if height > 0 && idx >= height => idx - height + 1,
        _ => 0,
    };

    let needle = ws.explorer.search.trim().to_ascii_lowercase();
    let lines: Vec<Line> = visible
        .iter()
        .skip(scroll_top)
        .take(height)
        .filter_map(|path| {
            let node = ws.explorer.node_at(path)?;
            Some(node_line(node, path.len(), state.spinner_tick, &needle))
        })
        .collect();

    if lines.is_empty() && !needle.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No matching objects",
                Style::default().fg(MUTED),
            ))),
            tree_area,
        );
    } else {
        let rendered_len = lines.len();
        frame.render_widget(Paragraph::new(lines), tree_area);
        // Selection chip applied after render across the full row width —
        // same mechanism `List` uses for highlights. It overwrites every
        // cell's fg, so the chip stays uniform (no per-span color bleed)
        // and reaches the panel edge instead of stopping at the text.
        if let Some(sel_idx) = selected_idx {
            let sel_off = sel_idx - scroll_top;
            if sel_off < rendered_len {
                frame.buffer_mut().set_style(
                    Rect::new(
                        tree_area.left(),
                        tree_area.top() + sel_off as u16,
                        tree_area.width,
                        1,
                    ),
                    Style::default().fg(ACCENT).add_modifier(SELECTED_MOD),
                );
            }
        }
    }

    if let Some(s_area) = search_area {
        let cursor = if ws.explorer.searching { "█" } else { "" };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    "/",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("{}{cursor}", ws.explorer.search),
                    Style::default().fg(FG),
                ),
            ]))
            .style(Style::default()),
            s_area,
        );
    }
}

fn node_line(node: &TreeNode, depth: usize, spinner_tick: usize, needle: &str) -> Line<'static> {
    let indent = "  ".repeat(depth);

    let (icon, icon_color) = match node.node.kind {
        NodeKind::Schema => ("▤", ACCENT),
        NodeKind::Table => ("▧", FG),
        NodeKind::View => ("◇", WARN),
        NodeKind::Column | NodeKind::Field => ("·", MUTED),
        NodeKind::Key => ("⚿", WARN),
        NodeKind::Group => ("▦", ACCENT),
    };

    let marker = if !node.node.has_children {
        "  ".to_string()
    } else if node.load_state == LoadState::Loading {
        format!("{} ", spinner_frame(spinner_tick))
    } else if node.expanded {
        "▾ ".to_string()
    } else {
        "▸ ".to_string()
    };

    let name_matched = !needle.is_empty() && node.node.name.to_ascii_lowercase().contains(needle);
    let name_style = if name_matched {
        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
    } else if matches!(node.node.kind, NodeKind::Column | NodeKind::Field) {
        Style::default().fg(MUTED)
    } else {
        Style::default().fg(FG)
    };

    let mut spans = vec![
        Span::styled(format!("{indent}{marker}"), Style::default().fg(MUTED)),
        Span::styled(format!("{icon} "), Style::default().fg(icon_color)),
        Span::styled(node.node.name.clone(), name_style),
    ];

    if let Some(detail) = &node.node.detail {
        spans.push(Span::styled(
            format!(" ({detail})"),
            Style::default().fg(MUTED),
        ));
    }

    Line::from(spans)
}
