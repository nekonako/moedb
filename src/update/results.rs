//! Action handlers for the results domain, split out of the
//! `update()` dispatcher in `src/update.rs`.

use crate::action::Action;
use crate::database::ResultView;
use crate::effect::Effect;
use crate::state::{NoticeKind, State};
use std::time::Duration;

pub(super) fn handle(state: &mut State, action: Action) -> Option<Vec<Effect>> {
    match action {
        // ── Async Results ───────────────────────────────────
        Action::PreviewLoaded {
            tab_id,
            request_id,
            result,
        } => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return Some(vec![]);
            };
            if tab.viewer.request_id != request_id {
                return Some(vec![]);
            }
            match result {
                Ok(grid) => {
                    let has_more = grid.has_more;
                    let row_count = grid.rows.len();
                    tab.viewer.set_view(ResultView::Grid(grid), has_more);
                    let page = (tab.viewer.offset / tab.viewer.limit) + 1;
                    state.set_notice(
                        NoticeKind::Success,
                        format!("Loaded {row_count} row(s) (page {page})"),
                    );
                }
                Err(e) => {
                    tab.viewer.set_error(e.clone());
                    state.set_notice(NoticeKind::Error, format!("Preview failed: {e}"));
                }
            }
            vec![]
        }),
        Action::InfoLoaded {
            tab_id,
            request_id,
            result,
        } => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return Some(vec![]);
            };
            if tab.viewer.request_id != request_id {
                return Some(vec![]);
            }
            match result {
                Ok(view) => {
                    tab.viewer.set_view(view, false);
                    state.set_notice(NoticeKind::Success, "Schema info loaded");
                }
                Err(e) => {
                    tab.viewer.set_error(e.clone());
                    state.set_notice(NoticeKind::Error, format!("Describe failed: {e}"));
                }
            }
            vec![]
        }),
        Action::PlanLoaded {
            tab_id,
            request_id,
            result,
            duration_ms,
        } => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return Some(vec![]);
            };
            if tab.viewer.request_id != request_id {
                return Some(vec![]);
            }
            let d = Duration::from_millis(duration_ms as u64);
            match result {
                Ok(view) => {
                    tab.viewer.set_view(view, false);
                    state.set_notice(NoticeKind::Success, format!("Query plan ready ({d:.2?})"));
                }
                Err(e) => {
                    tab.viewer.set_error(e.clone());
                    state.set_notice(NoticeKind::Error, format!("Explain failed: {e}"));
                }
            }
            vec![]
        }),
        Action::DmlFinished {
            tab_id,
            request_id,
            result,
            refresh_result,
        } => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return Some(vec![]);
            };
            if tab.viewer.request_id != request_id {
                return Some(vec![]);
            }
            match result {
                Ok(msg) => {
                    if let Some(Ok(grid)) = refresh_result {
                        let has_more = grid.has_more;
                        tab.viewer.set_view(ResultView::Grid(grid), has_more);
                    } else {
                        tab.viewer.loading = false;
                    }
                    state.set_notice(NoticeKind::Success, msg);
                }
                Err(e) => {
                    tab.viewer.loading = false;
                    state.set_notice(NoticeKind::Error, e);
                }
            }
            vec![]
        }),
        Action::QueryFinished {
            tab_id,
            request_id,
            result,
            cancelled,
            duration_ms,
        } => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return Some(vec![]);
            };
            if tab.execution.request_id != request_id {
                return Some(vec![]);
            }
            let d = Duration::from_millis(duration_ms as u64);
            match result {
                Ok(view) => {
                    let has_more = matches!(&view, ResultView::Grid(g) if g.has_more);
                    let summary = match &view {
                        ResultView::Grid(g) if g.has_more => {
                            format!("{} rows (truncated) in {d:.2?}", g.rows.len())
                        }
                        ResultView::Grid(g) => format!("{} row(s) in {d:.2?}", g.rows.len()),
                        ResultView::Text(t) => format!("{t} ({d:.2?})"),
                        _ => format!("Query ok in {d:.2?}"),
                    };
                    tab.execution.succeed(d);
                    tab.viewer.set_view(view, has_more);
                    state.set_notice(NoticeKind::Success, summary);
                }
                Err(e) => {
                    if cancelled {
                        tab.execution.cancel(d);
                        tab.viewer.set_error("Query cancelled".into());
                        state.set_notice(NoticeKind::Info, format!("Query cancelled ({d:.2?})"));
                    } else {
                        tab.execution.fail(d, e.clone());
                        tab.viewer.set_error(e.clone());
                        let first_line = e.lines().next().unwrap_or(&e);
                        state.set_notice(NoticeKind::Error, first_line.to_string());
                    }
                }
            }
            vec![]
        }),
        _ => None,
    }
}
