pub mod document;
pub mod editor;
pub mod explorer;
pub mod grid;
pub mod statusbar;
pub mod tabs;

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    widgets::{Paragraph, Wrap},
};

use crate::database::ResultView;
use crate::state::{QueryTab, TabKind};
use crate::ui::{
    components::{panel_block, spinner_frame},
    theme::*,
};

pub fn render_result(
    frame: &mut Frame,
    area: Rect,
    tab: &QueryTab,
    focused: bool,
    spinner_tick: usize,
    can_cancel: bool,
) {
    let viewer = &tab.viewer;
    let title = build_results_title(tab);
    let block = panel_block(&title, focused);

    if viewer.loading {
        let msg = if can_cancel {
            format!(
                " {} Loading… (Ctrl+X to cancel)",
                spinner_frame(spinner_tick)
            )
        } else {
            format!(" {} Loading…", spinner_frame(spinner_tick))
        };
        frame.render_widget(
            Paragraph::new(msg)
                .style(Style::default().fg(WARN))
                .block(block),
            area,
        );
        return;
    }

    if let Some(e) = &viewer.error {
        let msg = format!("{e}\n\nPress Enter to inspect full error.");
        frame.render_widget(
            Paragraph::new(msg)
                .style(Style::default().fg(ERROR))
                .wrap(Wrap { trim: false })
                .block(block),
            area,
        );
        return;
    }

    match &viewer.view {
        Some(ResultView::Grid(g)) => grid::render(frame, area, g, viewer, block),
        Some(ResultView::Document(doc)) => {
            document::render(frame, area, doc, viewer.doc_scroll, block)
        }
        Some(ResultView::Scalar(v)) => frame.render_widget(
            Paragraph::new(v.to_pretty_string())
                .wrap(Wrap { trim: false })
                .block(block),
            area,
        ),
        Some(ResultView::List(items)) => {
            let text: Vec<String> = items.iter().map(|v| v.to_string()).collect();
            frame.render_widget(
                Paragraph::new(text.join("\n"))
                    .scroll((viewer.doc_scroll, 0))
                    .block(block),
                area,
            );
        }
        Some(ResultView::Map(pairs)) => {
            let text: Vec<String> = pairs.iter().map(|(k, v)| format!("{k}: {v}")).collect();
            frame.render_widget(
                Paragraph::new(text.join("\n"))
                    .scroll((viewer.doc_scroll, 0))
                    .block(block),
                area,
            );
        }
        Some(ResultView::Text(t)) => frame.render_widget(
            Paragraph::new(t.clone())
                .style(Style::default().fg(SUCCESS))
                .wrap(Wrap { trim: false })
                .scroll((viewer.doc_scroll, 0))
                .block(block),
            area,
        ),
        None => {
            let empty_msg = match tab.kind {
                TabKind::Query => "Run a query with F5 / Ctrl+R / Alt+Enter  ·  F7 EXPLAIN ANALYZE",
                TabKind::Table => "No rows",
                TabKind::Info => "Loading schema info…",
                TabKind::Plan => "Loading query plan…",
            };
            frame.render_widget(
                Paragraph::new(empty_msg)
                    .style(Style::default().fg(MUTED))
                    .block(block),
                area,
            );
        }
    }
}

fn build_results_title(tab: &QueryTab) -> String {
    let viewer = &tab.viewer;
    let mut parts = vec![match tab.kind {
        TabKind::Info => "Schema Info".to_string(),
        TabKind::Plan => "Query Plan".to_string(),
        _ => "Results".to_string(),
    }];

    if let Some(ResultView::Grid(g)) = &viewer.view {
        let visible_rows = viewer.row_count();
        let total_rows = g.rows.len();
        if visible_rows == 0 {
            parts.push("0 rows".into());
        } else if visible_rows < total_rows {
            parts.push(format!(
                "R {}/{} (filtered from {total_rows})",
                viewer.selected_row + 1,
                visible_rows
            ));
        } else {
            parts.push(format!("R {}/{total_rows}", viewer.selected_row + 1));
        }

        if let Some((col, ty)) = viewer.selected_cell_meta() {
            if let Some(fk) = viewer.fk_for_column(col) {
                parts.push(format!(
                    "{col}:{ty} ↗{}.{} (gd)",
                    fk.ref_table, fk.ref_column
                ));
            } else {
                parts.push(format!("{col}:{ty}"));
            }
        }

        if viewer.freeze_first_col {
            parts.push("FREEZE".into());
        }

        if tab.kind == TabKind::Table {
            let page = (viewer.offset / viewer.limit) + 1;
            let more = if viewer.has_more { "+" } else { "" };
            parts.push(format!("p{page}{more}"));
        } else if viewer.has_more {
            parts.push("truncated".into());
        }
    }

    if let Some(f) = &viewer.filter {
        let short: String = f.chars().take(24).collect();
        parts.push(format!("WHERE {short}"));
    }

    if !viewer.search.is_empty() {
        let cursor = if viewer.searching { "█" } else { "" };
        parts.push(format!("/{}{cursor}", viewer.search));
    } else if viewer.searching {
        parts.push("/█".into());
    }

    parts.join(" · ")
}
