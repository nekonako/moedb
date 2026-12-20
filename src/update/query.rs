//! Action handlers for the query domain, split out of the
//! `update()` dispatcher in `src/update.rs`.

use super::db_caps;
use crate::action::Action;
use crate::database::adapters::postgres::sql_split::statement_at_offset;
use crate::database::sql_safety;
use crate::effect::Effect;
use crate::state::{Dialog, Focus, NoticeKind, QueryStatus, State, TabKind};

pub(super) fn handle(state: &mut State, action: Action) -> Option<Vec<Effect>> {
    match action {
        Action::ExecuteQuery { run_all } => Some({
            let (conn, tab_id, full_sql, sql_to_run, label) = {
                let Some(ws) = &state.workspace else {
                    return Some(vec![]);
                };
                let Some(tab) = ws.active() else {
                    return Some(vec![]);
                };
                if tab.kind != TabKind::Query {
                    return Some(vec![]);
                }
                if run_all && !db_caps(state, &tab.connection_name).multi_statement {
                    state.set_notice(
                        NoticeKind::Info,
                        "Run-all scripts require multi-statement support on this connection",
                    );
                    return Some(vec![]);
                }
                let full_sql = tab.editor.text();
                if full_sql.trim().is_empty() {
                    return Some(vec![]);
                }
                let (sql_to_run, label) = if run_all {
                    (full_sql.clone(), "Running script…".to_string())
                } else {
                    let offset = tab.editor.cursor_byte_offset();
                    match statement_at_offset(&full_sql, offset) {
                        Some((idx, total, stmt)) if total > 1 => (
                            stmt.to_string(),
                            format!("Running statement {idx}/{total}…"),
                        ),
                        Some((_, _, stmt)) => (stmt.to_string(), "Running query…".to_string()),
                        None => (full_sql.clone(), "Running query…".to_string()),
                    }
                };
                (
                    tab.connection_name.clone(),
                    tab.id,
                    full_sql,
                    sql_to_run,
                    label,
                )
            };

            // Mode guard: read-only connections refuse write statements
            // (fail-closed classification; Redis uses its command whitelist).
            let write = {
                let mode = state
                    .workspace
                    .as_ref()
                    .map(|w| w.mode_for(&conn))
                    .unwrap_or(crate::mode::DbMode::ReadWrite);
                let language = state
                    .workspace
                    .as_ref()
                    .map(|w| w.language.clone())
                    .unwrap_or(crate::database::QueryLanguage::Sql);
                let write = match language {
                    crate::database::QueryLanguage::RedisCli => {
                        !sql_safety::redis_command_is_read(&sql_to_run)
                    }
                    crate::database::QueryLanguage::MongoShell => {
                        !sql_safety::mongo_command_is_read(&sql_to_run)
                    }
                    crate::database::QueryLanguage::Sql => {
                        sql_safety::classify_write(&sql_to_run).is_some()
                    }
                };
                if mode == crate::mode::DbMode::ReadOnly && write {
                    state.set_notice(
                        NoticeKind::Error,
                        "Read-only mode blocks write statements — press W for read-write",
                    );
                    return Some(vec![]);
                }
                write
            };

            state.record_global_history(&full_sql);
            let req_id = {
                let ws = state.workspace.as_mut().unwrap();
                let tab = ws.tab_by_id_mut(tab_id).unwrap();
                tab.editor.push_history(&full_sql);
                tab.execution.begin()
            };

            // Safety guard for destructive statements (SQL dialects only).
            if db_caps(state, &conn).sql_guards
                && let Some(reason) = sql_safety::classify_destructive(&sql_to_run)
            {
                state.dialog = Some(Dialog::ConfirmDestructiveSql {
                    tab_id,
                    connection_name: conn,
                    sql: sql_to_run,
                    reason: reason.to_string(),
                });
                // Undo Executing indicator until confirmed.
                if let Some(tab) = state
                    .workspace
                    .as_mut()
                    .and_then(|w| w.tab_by_id_mut(tab_id))
                {
                    tab.execution.status = QueryStatus::Idle;
                }
                return Some(vec![Effect::SaveHistory {
                    entries: state.global_history.clone(),
                    path: state.history_path.clone(),
                }]);
            }

            // Read-write mode wraps write statements in an automatic
            // transaction (BEGIN … COMMIT, rolled back on failure) when the
            // driver supports it. Plain reads run as-is. Drivers without
            // transaction support (e.g. Redis) degrade to autocommit and
            // say so, instead of silently pretending writes are atomic.
            let tx_supported = db_caps(state, &conn).transactions;
            let auto_tx = write && tx_supported;
            if write && !tx_supported {
                state.set_notice(
                    NoticeKind::Info,
                    format!(
                        "{label} — driver has no transaction support, running without atomicity guarantee"
                    ),
                );
            }

            if let Some(tab) = state
                .workspace
                .as_mut()
                .and_then(|w| w.tab_by_id_mut(tab_id))
            {
                tab.viewer.begin();
            }
            if !(write && !tx_supported) {
                state.set_notice(NoticeKind::Info, label);
            }
            vec![
                Effect::SaveHistory {
                    entries: state.global_history.clone(),
                    path: state.history_path.clone(),
                },
                Effect::RunQuery {
                    connection_name: conn,
                    tab_id,
                    request_id: req_id,
                    sql: sql_to_run,
                    auto_tx,
                },
            ]
        }),
        Action::ConfirmDestructiveSql => Some({
            let Some(Dialog::ConfirmDestructiveSql {
                tab_id,
                connection_name,
                sql,
                ..
            }) = state.dialog.take()
            else {
                return Some(vec![]);
            };
            let req_id = if let Some(tab) = state
                .workspace
                .as_mut()
                .and_then(|w| w.tab_by_id_mut(tab_id))
            {
                let id = tab.execution.begin();
                tab.viewer.begin();
                id
            } else {
                return Some(vec![]);
            };
            // Confirmed destructive SQL is always a write: run it inside an
            // automatic transaction when the driver supports it.
            let auto_tx = sql_safety::classify_write(&sql).is_some()
                && db_caps(state, &connection_name).transactions;
            state.set_notice(NoticeKind::Info, "Executing confirmed SQL…");
            vec![Effect::RunQuery {
                connection_name,
                tab_id,
                request_id: req_id,
                sql,
                auto_tx,
            }]
        }),
        Action::ExplainAnalyze => Some({
            let (conn, title, sql) = {
                let Some(ws) = &state.workspace else {
                    return Some(vec![]);
                };
                let Some(tab) = ws.active() else {
                    return Some(vec![]);
                };
                if tab.kind != TabKind::Query {
                    state.set_notice(NoticeKind::Info, "EXPLAIN ANALYZE requires a query tab");
                    return Some(vec![]);
                }
                let full_sql = tab.editor.text();
                let offset = tab.editor.cursor_byte_offset();
                let Some((_, _, stmt)) = statement_at_offset(&full_sql, offset) else {
                    return Some(vec![]);
                };
                (
                    tab.connection_name.clone(),
                    tab.title.clone(),
                    stmt.to_string(),
                )
            };
            if !db_caps(state, &conn).explain_analyze {
                state.set_notice(
                    NoticeKind::Info,
                    "EXPLAIN ANALYZE is not supported by this connection",
                );
                return Some(vec![]);
            }
            let ws = state.workspace.as_mut().unwrap();
            let tab_id = ws.open_plan_tab(conn.clone(), title);
            let req_id = ws.tab_by_id_mut(tab_id).unwrap().viewer.begin();
            state.focus = Focus::Results;
            state.set_notice(NoticeKind::Info, "Running EXPLAIN (ANALYZE, BUFFERS)…");
            vec![Effect::RunExplain {
                connection_name: conn,
                tab_id,
                request_id: req_id,
                sql,
            }]
        }),
        Action::CancelQuery => Some({
            let conn = {
                let Some(ws) = &state.workspace else {
                    return Some(vec![]);
                };
                let Some(tab) = ws.active() else {
                    return Some(vec![]);
                };
                if tab.execution.status != QueryStatus::Executing {
                    // Fallback: Ctrl+X should always dismiss a stuck results
                    // spinner, even when no cancellable query is executing.
                    if tab.viewer.loading {
                        let tab_id = tab.id;
                        if let Some(t) = state
                            .workspace
                            .as_mut()
                            .and_then(|w| w.tab_by_id_mut(tab_id))
                        {
                            t.viewer.loading = false;
                        }
                    }
                    return Some(vec![]);
                }
                tab.connection_name.clone()
            };
            state.set_notice(NoticeKind::Info, "Cancelling query…");
            vec![Effect::CancelQuery {
                connection_name: conn,
            }]
        }),
        Action::CancelFinished { result } => Some({
            if let Err(e) = result {
                state.set_notice(NoticeKind::Error, format!("Cancel failed: {e}"));
            }
            vec![]
        }),
        _ => None,
    }
}
