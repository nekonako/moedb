//! Action handlers for the viewer domain, split out of the
//! `update()` dispatcher in `src/update.rs`.

use super::{db_caps, open_preview, trigger_page_load, update};
use crate::action::Action;
use crate::database::result_view::ResultView;
use crate::effect::Effect;
use crate::state::{Dialog, Focus, InsertField, NoticeKind, State, TabKind};
use std::path::PathBuf;

/// Mutable reference to the field currently focused in the Insert-Row dialog.
fn active_field_mut(dialog: &mut Option<Dialog>) -> Option<&mut InsertField> {
    match dialog {
        Some(Dialog::InsertRow { fields, active, .. }) => fields.get_mut(*active),
        _ => None,
    }
}

pub(super) fn handle(state: &mut State, action: Action) -> Option<Vec<Effect>> {
    match action {
        // ── Viewer & Table Controls ─────────────────────────
        Action::OpenPreview => Some(open_preview(state)),
        Action::RefreshActiveTab => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let Some(tab) = ws.active_mut() else {
                return Some(vec![]);
            };
            let conn = tab.connection_name.clone();
            match tab.kind {
                TabKind::Table => {
                    let Some(name_path) = tab.preview_path.clone() else {
                        return Some(vec![]);
                    };
                    let opts = tab.viewer.preview_options();
                    let req_id = tab.viewer.begin();
                    let tab_id = tab.id;
                    state.set_notice(NoticeKind::Info, "Refreshing table…");
                    vec![Effect::LoadPreview {
                        connection_name: conn,
                        tab_id,
                        request_id: req_id,
                        name_path,
                        opts,
                    }]
                }
                TabKind::Info => {
                    let Some(name_path) = tab.preview_path.clone() else {
                        return Some(vec![]);
                    };
                    let req_id = tab.viewer.begin();
                    let tab_id = tab.id;
                    vec![Effect::LoadInfo {
                        connection_name: conn,
                        tab_id,
                        request_id: req_id,
                        name_path,
                    }]
                }
                TabKind::Query => update(state, Action::ExecuteQuery { run_all: false }),
                TabKind::Plan => vec![],
            }
        }),
        Action::EditTableAsQuery => Some({
            let Some(ws) = &state.workspace else {
                return Some(vec![]);
            };
            let Some(tab) = ws.active() else {
                return Some(vec![]);
            };
            if tab.kind != TabKind::Table && tab.kind != TabKind::Info {
                return Some(vec![]);
            }
            let Some(name_path) = tab.preview_path.clone() else {
                return Some(vec![]);
            };
            let title = format!("sql:{}", name_path.last().cloned().unwrap_or_default());
            vec![Effect::BuildSampleQuery {
                connection_name: tab.connection_name.clone(),
                name_path,
                title,
                limit: 50,
            }]
        }),
        Action::ViewerMoveRow(d) => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.move_row(d);
            }
            vec![]
        }),
        Action::ViewerMoveCol(d) => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.move_col(d);
            }
            vec![]
        }),
        Action::ViewerSelectCell { row, col } => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                let row_count = t.viewer.row_count();
                let col_count = t.viewer.col_count();
                if row_count > 0 {
                    t.viewer.selected_row = row.min(row_count - 1);
                }
                if col_count > 0 {
                    t.viewer.selected_col = col.min(col_count - 1);
                }
            }
            vec![]
        }),
        Action::ViewerJumpTop => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.jump_top();
            }
            vec![]
        }),
        Action::ViewerJumpBottom => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.jump_bottom();
            }
            vec![]
        }),
        Action::ViewerJumpFirstCol => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.jump_first_col();
            }
            vec![]
        }),
        Action::ViewerJumpLastCol => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.jump_last_col();
            }
            vec![]
        }),
        Action::ViewerResizeCol(delta) => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.resize_selected_col(delta, 16);
            }
            vec![]
        }),
        Action::ViewerResetColWidth => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.reset_selected_col_width();
            }
            vec![]
        }),
        Action::ViewerToggleFreezeCol => Some({
            let frozen = if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.toggle_freeze_first_col();
                Some(t.viewer.freeze_first_col)
            } else {
                None
            };
            if let Some(f) = frozen {
                state.set_notice(
                    NoticeKind::Info,
                    if f {
                        "First column frozen"
                    } else {
                        "First column unfrozen"
                    },
                );
            }
            vec![]
        }),
        Action::NextPage => Some(trigger_page_load(state, true)),
        Action::PrevPage => Some(trigger_page_load(state, false)),
        Action::CycleSort => Some({
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let Some(tab) = ws.active_mut() else {
                return Some(vec![]);
            };
            if tab.kind != TabKind::Table {
                state.set_notice(NoticeKind::Info, "Sort is available on table preview tabs");
                return Some(vec![]);
            }
            let Some(name_path) = tab.preview_path.clone() else {
                return Some(vec![]);
            };
            if !tab.viewer.cycle_sort_on_selected() {
                return Some(vec![]);
            }
            let conn = tab.connection_name.clone();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            let tab_id = tab.id;
            let sort_msg = match &tab.viewer.sort {
                Some((col, dir)) => format!("Sorting by {col} {}", dir.as_sql()),
                None => "Sort cleared".into(),
            };
            state.set_notice(NoticeKind::Info, sort_msg);
            vec![Effect::LoadPreview {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path,
                opts,
            }]
        }),
        Action::ViewerStartSearch => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.searching = true;
            }
            vec![]
        }),
        Action::ViewerFinishSearch => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.searching = false;
            }
            vec![]
        }),
        Action::ViewerSearchChar(c) => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.search.push(c);
                t.viewer.clamp_selection();
            }
            vec![]
        }),
        Action::ViewerSearchBackspace => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.search.pop();
                t.viewer.clamp_selection();
            }
            vec![]
        }),
        Action::ViewerClearSearch => Some({
            if let Some(t) = state.workspace.as_mut().and_then(|w| w.active_mut()) {
                t.viewer.searching = false;
                t.viewer.search.clear();
                t.viewer.clamp_selection();
            }
            vec![]
        }),
        Action::OpenFilterPrompt => Some({
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return Some(vec![]);
            };
            if tab.kind != TabKind::Table {
                state.set_notice(
                    NoticeKind::Info,
                    "WHERE filter is available on table preview tabs",
                );
                return Some(vec![]);
            }
            state.dialog = Some(Dialog::FilterPrompt {
                value: tab.viewer.filter.clone().unwrap_or_default(),
                tab_id: tab.id,
            });
            vec![]
        }),
        Action::FilterChar(c) => Some({
            if let Some(Dialog::FilterPrompt { value, .. }) = &mut state.dialog {
                value.push(c);
            }
            vec![]
        }),
        Action::FilterBackspace => Some({
            if let Some(Dialog::FilterPrompt { value, .. }) = &mut state.dialog {
                value.pop();
            }
            vec![]
        }),
        Action::FilterClear => Some({
            if let Some(Dialog::FilterPrompt { value, .. }) = &mut state.dialog {
                value.clear();
            }
            vec![]
        }),
        Action::FilterApply => Some({
            let Some(Dialog::FilterPrompt { value, tab_id }) = state.dialog.take() else {
                return Some(vec![]);
            };
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return Some(vec![]);
            };
            let trimmed = value.trim().to_string();
            tab.viewer.filter = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            };
            tab.viewer.offset = 0;
            let Some(name_path) = tab.preview_path.clone() else {
                return Some(vec![]);
            };
            let conn = tab.connection_name.clone();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            vec![Effect::LoadPreview {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path,
                opts,
            }]
        }),
        Action::InspectCell => Some({
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return Some(vec![]);
            };
            if let Some(err) = &tab.viewer.error {
                state.dialog = Some(Dialog::Inspect {
                    title: "Error Details".into(),
                    content: err.clone(),
                    scroll: 0,
                });
                return Some(vec![]);
            }
            if let (Some((col, ty)), Some(val)) = (
                tab.viewer.selected_cell_meta(),
                tab.viewer.selected_cell_value(),
            ) {
                state.dialog = Some(Dialog::Inspect {
                    title: format!("{col} ({ty})"),
                    content: val.to_pretty_string(),
                    scroll: 0,
                });
            }
            vec![]
        }),
        Action::InspectRow => Some({
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return Some(vec![]);
            };
            if let Some(json) = tab.viewer.selected_row_json() {
                let row_num = tab.viewer.selected_row + 1;
                state.dialog = Some(Dialog::Inspect {
                    title: format!("Row #{row_num} (JSON)"),
                    content: json,
                    scroll: 0,
                });
            }
            vec![]
        }),
        Action::InspectScroll(d) => Some({
            if let Some(Dialog::Inspect {
                scroll, content, ..
            }) = &mut state.dialog
            {
                let max = content.lines().count().saturating_sub(1) as u16;
                if d < 0 {
                    *scroll = scroll.saturating_sub((-d) as u16);
                } else {
                    *scroll = scroll.saturating_add(d as u16).min(max);
                }
            }
            vec![]
        }),
        Action::YankCell => Some({
            let val = state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .and_then(|t| t.viewer.selected_cell_value())
                .map(|v| v.to_pretty_string());
            if let Some(text) = val {
                let preview: String = text.chars().take(40).collect();
                state.clipboard = Some(text.clone());
                state.set_notice(NoticeKind::Success, format!("Copied cell: {preview}"));
                return Some(vec![Effect::CopyToClipboard { text }]);
            }
            vec![]
        }),
        Action::YankRow => Some({
            let json = state
                .workspace
                .as_ref()
                .and_then(|w| w.active())
                .and_then(|t| t.viewer.selected_row_json());
            if let Some(text) = json {
                state.clipboard = Some(text.clone());
                state.set_notice(NoticeKind::Success, "Copied row as JSON");
                return Some(vec![Effect::CopyToClipboard { text }]);
            }
            vec![]
        }),
        // ── Foreign Key Jump (`gd`) ─────────────────────────
        Action::JumpForeignKey => Some({
            let active_conn = state
                .workspace
                .as_ref()
                .map(|ws| ws.active_connection().to_string());
            let fk_caps = db_caps(state, active_conn.as_deref().unwrap_or(""));
            if !fk_caps.foreign_keys {
                state.set_notice(
                    NoticeKind::Info,
                    "Foreign-key navigation is not supported by this connection",
                );
                return Some(vec![]);
            }
            let Some(dialect) = fk_caps.sql_dialect else {
                state.set_notice(
                    NoticeKind::Info,
                    "Foreign-key navigation requires a SQL dialect",
                );
                return Some(vec![]);
            };
            let jump = state.workspace.as_ref().and_then(|ws| {
                let tab = ws.active()?;
                let (fk, val) = tab.viewer.selected_fk()?;
                if matches!(val, crate::database::Value::Null) {
                    return None;
                }
                let filter = format!(
                    "{} = {}",
                    dialect.quote_ident(&fk.ref_column),
                    dialect.value_literal(val)
                );
                Some((
                    tab.connection_name.clone(),
                    vec![fk.ref_schema.clone(), fk.ref_table.clone()],
                    format!("{}→{}", fk.ref_table, val),
                    filter,
                ))
            });
            let Some((conn, path, title, filter)) = jump else {
                state.set_notice(
                    NoticeKind::Info,
                    "Selected cell is not a non-NULL foreign key",
                );
                return Some(vec![]);
            };
            let ws = state.workspace.as_mut().unwrap();
            let tab_id = ws.open_table_tab_with_filter(conn.clone(), path.clone(), title, filter);
            let tab = ws.tab_by_id_mut(tab_id).unwrap();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            state.focus = Focus::Results;
            vec![Effect::LoadPreview {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path: path,
                opts,
            }]
        }),
        // ── Inline Edit & Delete Row ────────────────────────
        Action::OpenEditCell => Some({
            let active_conn = state
                .workspace
                .as_ref()
                .map(|ws| ws.active_connection().to_string());
            let caps = db_caps(state, active_conn.as_deref().unwrap_or(""));
            if !caps.inline_row_editing {
                state.set_notice(
                    NoticeKind::Info,
                    "Inline row editing is not supported by this connection",
                );
                return Some(vec![]);
            }
            let Some(dialect) = caps.sql_dialect else {
                state.set_notice(
                    NoticeKind::Info,
                    "Inline row editing requires a SQL dialect",
                );
                return Some(vec![]);
            };
            let edit = state.workspace.as_ref().and_then(|ws| {
                let tab = ws.active()?;
                if tab.kind != TabKind::Table {
                    return None;
                }
                let path = tab.preview_path.clone()?;
                if path.is_empty() {
                    return None;
                }
                let pk_conditions = tab
                    .viewer
                    .pk_conditions_for_selected_row()?
                    .into_iter()
                    .map(|(col, val)| (col, dialect.value_literal(&val)))
                    .collect::<Vec<_>>();
                let (col, ty) = tab.viewer.selected_cell_meta()?;
                let val = tab.viewer.selected_cell_value()?;
                let is_null = matches!(val, crate::database::Value::Null);
                let value = if is_null {
                    String::new()
                } else {
                    val.to_string()
                };
                let column = col.to_string();
                let col_type = ty.to_string();
                let sql_preview = dialect.build_update(
                    &path,
                    &column,
                    &dialect.cell_literal(&value, is_null, &col_type),
                    &pk_conditions,
                );
                Some(Dialog::EditCell {
                    tab_id: tab.id,
                    path,
                    column,
                    col_type,
                    value,
                    is_null,
                    pk_conditions,
                    sql_preview,
                })
            });
            if let Some(dialog) = edit {
                state.dialog = Some(dialog);
            } else {
                state.set_notice(
                    NoticeKind::Info,
                    "Inline edit requires a table preview tab with a Primary Key",
                );
            }
            vec![]
        }),
        Action::EditCellChar(c) => Some({
            if let Some(Dialog::EditCell { value, is_null, .. }) = &mut state.dialog {
                *is_null = false;
                value.push(c);
            }
            vec![]
        }),
        Action::EditCellBackspace => Some({
            if let Some(Dialog::EditCell { value, is_null, .. }) = &mut state.dialog {
                *is_null = false;
                value.pop();
            }
            vec![]
        }),
        Action::EditCellToggleNull => Some({
            if let Some(Dialog::EditCell { is_null, .. }) = &mut state.dialog {
                *is_null = !*is_null;
            }
            vec![]
        }),
        Action::EditCellSubmit => Some({
            let Some(Dialog::EditCell {
                tab_id,
                path,
                column,
                col_type,
                value,
                is_null,
                pk_conditions,
                ..
            }) = state.dialog.take()
            else {
                return Some(vec![]);
            };
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            // Mode guard: read-only connections refuse row edits (fail-closed).
            // Runs BEFORE `viewer.begin()` so a refused edit never leaves the
            // loading spinner stuck (no effect would ever report back).
            let ro =
                ws.tabs.iter().find(|t| t.id == tab_id).is_some_and(|t| {
                    ws.mode_for(&t.connection_name) == crate::mode::DbMode::ReadOnly
                });
            if ro {
                state.set_notice(
                    NoticeKind::Error,
                    "Read-only mode blocks row edits — press W for read-write",
                );
                return Some(vec![]);
            }
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return Some(vec![]);
            };
            let Some(name_path) = tab.preview_path.clone() else {
                return Some(vec![]);
            };
            let conn = tab.connection_name.clone();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            // Dialect-aware SQL is built after `viewer.begin()`; building it
            // cannot fail and the read-only guard already ran, so the spinner
            // is never left stuck.
            let dialect = db_caps(state, &conn).sql_dialect.unwrap_or_default();
            let val_sql = dialect.cell_literal(&value, is_null, &col_type);
            let sql = dialect.build_update(&path, &column, &val_sql, &pk_conditions);
            state.set_notice(NoticeKind::Info, "Updating row…");
            // Row edits are writes: run them inside an automatic transaction
            // when the driver supports it.
            let auto_tx = db_caps(state, &conn).transactions;
            vec![Effect::RunDmlAndRefresh {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path,
                sql,
                opts,
                auto_tx,
            }]
        }),
        // ── Insert Row (`i` on a table preview) ─────────────
        Action::OpenInsertRow => Some({
            let active_conn = state
                .workspace
                .as_ref()
                .map(|ws| ws.active_connection().to_string());
            let caps = db_caps(state, active_conn.as_deref().unwrap_or(""));
            if !caps.inline_row_editing {
                state.set_notice(
                    NoticeKind::Info,
                    "Row insertion is not supported by this connection",
                );
                return Some(vec![]);
            }
            let opened = state.workspace.as_ref().and_then(|ws| {
                let tab = ws.active()?;
                if tab.kind != TabKind::Table {
                    return None;
                }
                let path = tab.preview_path.as_ref()?;
                if path.is_empty() {
                    return None;
                }
                let Some(ResultView::Grid(g)) = &tab.viewer.view else {
                    return None;
                };
                if g.columns.is_empty() {
                    return None;
                }
                let fields = g
                    .columns
                    .iter()
                    .map(|c| InsertField {
                        name: c.name.clone(),
                        col_type: c.data_type.clone(),
                        input: String::new(),
                        null: false,
                    })
                    .collect();
                Some(Dialog::InsertRow {
                    tab_id: tab.id,
                    path: path.clone(),
                    fields,
                    active: 0,
                })
            });
            if let Some(dialog) = opened {
                state.dialog = Some(dialog);
            } else {
                state.set_notice(
                    NoticeKind::Info,
                    "Row insert requires a table preview tab with columns",
                );
            }
            vec![]
        }),
        Action::InsertRowNextField => Some({
            if let Some(Dialog::InsertRow { fields, active, .. }) = &mut state.dialog {
                let len = fields.len();
                if len > 0 {
                    *active = (*active + 1) % len;
                }
            }
            vec![]
        }),
        Action::InsertRowPrevField => Some({
            if let Some(Dialog::InsertRow { fields, active, .. }) = &mut state.dialog {
                let len = fields.len();
                if len > 0 {
                    *active = (*active + len - 1) % len;
                }
            }
            vec![]
        }),
        Action::InsertRowChar(c) => Some({
            let target = active_field_mut(&mut state.dialog);
            if let Some(f) = target {
                f.input.push(c);
            }
            vec![]
        }),
        Action::InsertRowBackspace => Some({
            let target = active_field_mut(&mut state.dialog);
            if let Some(f) = target {
                f.input.pop();
            }
            vec![]
        }),
        Action::InsertRowToggleNull => Some({
            let target = active_field_mut(&mut state.dialog);
            if let Some(f) = target {
                f.null = !f.null;
            }
            vec![]
        }),
        Action::InsertRowSubmit => Some({
            let Some(Dialog::InsertRow {
                tab_id,
                path,
                fields,
                ..
            }) = state.dialog.take()
            else {
                return Some(vec![]);
            };
            // Refuse empty forms BEFORE touching viewer state so no effect is
            // needed and the spinner is never left stuck.
            if !fields.iter().any(|f| f.null || !f.input.trim().is_empty()) {
                state.set_notice(
                    NoticeKind::Error,
                    "Nothing to insert — fill at least one field (Ctrl+N for NULL)",
                );
                return Some(vec![]);
            }
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            // Mode guard: read-only connections refuse row inserts (fail-closed).
            let ro =
                ws.tabs.iter().find(|t| t.id == tab_id).is_some_and(|t| {
                    ws.mode_for(&t.connection_name) == crate::mode::DbMode::ReadOnly
                });
            if ro {
                state.set_notice(
                    NoticeKind::Error,
                    "Read-only mode blocks row inserts — press W for read-write",
                );
                return Some(vec![]);
            }
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return Some(vec![]);
            };
            let Some(name_path) = tab.preview_path.clone() else {
                return Some(vec![]);
            };
            let conn = tab.connection_name.clone();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            // Empty, non-NULL fields are omitted so the server applies DEFAULT.
            let dialect = db_caps(state, &conn).sql_dialect.unwrap_or_default();
            let sets: Vec<(String, String)> = fields
                .iter()
                .filter_map(|f| {
                    if f.null {
                        Some((f.name.clone(), "NULL".to_string()))
                    } else if f.input.trim().is_empty() {
                        None
                    } else {
                        Some((
                            f.name.clone(),
                            dialect.cell_literal(&f.input, false, &f.col_type),
                        ))
                    }
                })
                .collect();
            let sql = dialect.build_insert(&path, &sets);
            state.set_notice(NoticeKind::Info, "Inserting row…");
            // Row inserts are writes: run them inside an automatic transaction
            // when the driver supports it.
            let auto_tx = db_caps(state, &conn).transactions;
            vec![Effect::RunDmlAndRefresh {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path,
                sql,
                opts,
                auto_tx,
            }]
        }),
        Action::OpenDeleteRow => Some({
            let active_conn = state
                .workspace
                .as_ref()
                .map(|ws| ws.active_connection().to_string());
            let caps = db_caps(state, active_conn.as_deref().unwrap_or(""));
            if !caps.inline_row_editing {
                state.set_notice(
                    NoticeKind::Info,
                    "Row deletion is not supported by this connection",
                );
                return Some(vec![]);
            }
            let Some(dialect) = caps.sql_dialect else {
                state.set_notice(NoticeKind::Info, "Row deletion requires a SQL dialect");
                return Some(vec![]);
            };
            let del = state.workspace.as_ref().and_then(|ws| {
                let tab = ws.active()?;
                if tab.kind != TabKind::Table {
                    return None;
                }
                let path = tab.preview_path.as_ref()?;
                if path.is_empty() {
                    return None;
                }
                let pk_conditions = tab
                    .viewer
                    .pk_conditions_for_selected_row()?
                    .into_iter()
                    .map(|(col, val)| (col, dialect.value_literal(&val)))
                    .collect::<Vec<_>>();
                let sql = dialect.build_delete(path, &pk_conditions);
                Some(Dialog::DeleteRowConfirm {
                    tab_id: tab.id,
                    sql,
                })
            });
            if let Some(dialog) = del {
                state.dialog = Some(dialog);
            } else {
                state.set_notice(
                    NoticeKind::Info,
                    "Row delete requires a table preview tab with a Primary Key",
                );
            }
            vec![]
        }),
        Action::DeleteRowConfirm => Some({
            let Some(Dialog::DeleteRowConfirm { tab_id, sql }) = state.dialog.take() else {
                return Some(vec![]);
            };
            let Some(ws) = &mut state.workspace else {
                return Some(vec![]);
            };
            // Mode guard: read-only connections refuse row deletion (fail-closed).
            // Runs BEFORE `viewer.begin()` so a refused delete never leaves the
            // loading spinner stuck (no effect would ever report back).
            let ro =
                ws.tabs.iter().find(|t| t.id == tab_id).is_some_and(|t| {
                    ws.mode_for(&t.connection_name) == crate::mode::DbMode::ReadOnly
                });
            if ro {
                state.set_notice(
                    NoticeKind::Error,
                    "Read-only mode blocks row deletion — press W for read-write",
                );
                return Some(vec![]);
            }
            let Some(tab) = ws.tab_by_id_mut(tab_id) else {
                return Some(vec![]);
            };
            let Some(name_path) = tab.preview_path.clone() else {
                return Some(vec![]);
            };
            let conn = tab.connection_name.clone();
            let opts = tab.viewer.preview_options();
            let req_id = tab.viewer.begin();
            state.set_notice(NoticeKind::Info, "Deleting row…");
            // Row deletes are writes: run them inside an automatic transaction
            // when the driver supports it.
            let auto_tx = db_caps(state, &conn).transactions;
            vec![Effect::RunDmlAndRefresh {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                name_path,
                sql,
                opts,
                auto_tx,
            }]
        }),
        // ── Export ──────────────────────────────────────────
        Action::OpenExportPrompt => Some({
            let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) else {
                return Some(vec![]);
            };
            if tab.viewer.view.is_none() {
                state.set_notice(NoticeKind::Info, "Nothing to export");
                return Some(vec![]);
            }
            let safe_title: String = tab
                .title
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let default_path = format!("{safe_title}.csv");
            state.dialog = Some(Dialog::ExportPrompt {
                path: default_path,
                tab_id: tab.id,
                error: None,
            });
            vec![]
        }),
        Action::ExportChar(c) => Some({
            if let Some(Dialog::ExportPrompt { path, error, .. }) = &mut state.dialog {
                path.push(c);
                *error = None;
            }
            vec![]
        }),
        Action::ExportBackspace => Some({
            if let Some(Dialog::ExportPrompt { path, error, .. }) = &mut state.dialog {
                path.pop();
                *error = None;
            }
            vec![]
        }),
        Action::ExportSubmit => Some({
            let Some(Dialog::ExportPrompt { path, tab_id, .. }) = state.dialog.clone() else {
                return Some(vec![]);
            };
            let trimmed = path.trim();
            if trimmed.is_empty() {
                if let Some(Dialog::ExportPrompt { error, .. }) = &mut state.dialog {
                    *error = Some("Path is required".into());
                }
                return Some(vec![]);
            }
            let view = state
                .workspace
                .as_ref()
                .and_then(|ws| ws.tabs.iter().find(|t| t.id == tab_id))
                .and_then(|t| t.viewer.view.clone());
            state.dialog = None;
            if let Some(view) = view {
                vec![Effect::ExportResult {
                    view,
                    path: PathBuf::from(trimmed),
                }]
            } else {
                vec![]
            }
        }),
        Action::ExportFinished { path, result } => Some({
            match result {
                Ok(bytes) => state.set_notice(
                    NoticeKind::Success,
                    format!("Exported {bytes} bytes → {path}"),
                ),
                Err(err) => state.set_notice(NoticeKind::Error, format!("Export failed: {err}")),
            }
            vec![]
        }),
        _ => None,
    }
}
