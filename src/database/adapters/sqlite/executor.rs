//! SQL executor for the SQLite adapter.
//!
//! Multi-statement scripts are split with the shared `split_statements`
//! helper and run sequentially; the last result view wins. All work runs
//! on tokio-rusqlite's background thread via `Connection::call`.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use async_trait::async_trait;
use tokio_rusqlite::rusqlite;

use super::{map_rusqlite_error, map_tokio_error};
use crate::database::{
    Value,
    error::{DbError, DbResult},
    executor::QueryExecutor,
    result_view::ResultView,
    value::{Column, QueryResult},
};

pub struct SqliteExecutor {
    pub conn: tokio_rusqlite::Connection,
    pub alive: Arc<AtomicBool>,
}

#[async_trait]
impl QueryExecutor for SqliteExecutor {
    async fn query(&mut self, input: &str) -> DbResult<ResultView> {
        if !self.alive.load(Ordering::Relaxed) {
            return Err(DbError::Connection(
                "connection closed — press C to reconnect".into(),
            ));
        }

        let statements = crate::database::adapters::postgres::sql_split::split_statements(input);
        if statements.is_empty() {
            return Ok(ResultView::Text("Empty query".into()));
        }

        if statements.len() == 1 {
            return self.exec_single(statements[0].text).await;
        }

        let mut logs = Vec::with_capacity(statements.len());
        let mut last_view = None;
        for (idx, stmt) in statements.iter().enumerate() {
            match self.exec_single(stmt.text).await {
                Ok(ResultView::Text(msg)) => {
                    logs.push(format!("[{}] {msg}", idx + 1));
                    last_view = Some(ResultView::Text(logs.join("\n")));
                }
                Ok(view) => {
                    logs.push(format!("[{}] OK", idx + 1));
                    last_view = Some(view);
                }
                Err(e) => {
                    return Err(match e {
                        DbError::Query {
                            message,
                            position,
                            code,
                            detail,
                            hint,
                        } => DbError::Query {
                            message: format!("Statement {}: {message}", idx + 1),
                            position,
                            code,
                            detail,
                            hint,
                        },
                        other => other,
                    });
                }
            }
        }
        Ok(last_view.unwrap_or_else(|| ResultView::Text(logs.join("\n"))))
    }
}

impl SqliteExecutor {
    async fn exec_single(&self, sql: &str) -> DbResult<ResultView> {
        let sql = sql.to_string();
        if super::is_read_sql(&sql) {
            return self.exec_read(&sql).await;
        }
        self.exec_write(&sql).await
    }

    async fn exec_read(&self, sql: &str) -> DbResult<ResultView> {
        let sql = sql.to_string();
        let (columns, rows, has_more) = self
            .conn
            .call(
                move |c| -> Result<(Vec<Column>, Vec<Vec<Value>>, bool), DbError> {
                    let mut stmt = c.prepare(&sql).map_err(map_rusqlite_error)?;
                    let col_count = stmt.column_count();
                    let mut columns = Vec::with_capacity(col_count);
                    for i in 0..col_count {
                        columns.push(Column {
                            name: stmt.column_name(i).unwrap_or("?").to_string(),
                            data_type: String::new(),
                        });
                    }
                    let mut rows = Vec::new();
                    let mut has_more = false;
                    let mut rs = stmt
                        .query(rusqlite::params![])
                        .map_err(map_rusqlite_error)?;
                    while let Some(row) = rs.next().map_err(map_rusqlite_error)? {
                        if rows.len() >= super::MAX_QUERY_ROWS {
                            has_more = true;
                            break;
                        }
                        let mut vals = Vec::with_capacity(col_count);
                        for i in 0..col_count {
                            let v = row
                                .get::<usize, rusqlite::types::Value>(i)
                                .map_err(map_rusqlite_error)?;
                            vals.push(super::decode_value(v));
                        }
                        rows.push(vals);
                    }
                    Ok((columns, rows, has_more))
                },
            )
            .await
            .map_err(map_tokio_error)?;

        let affected_rows = rows.len() as u64;
        Ok(ResultView::Grid(QueryResult {
            columns,
            rows,
            affected_rows,
            has_more,
            primary_keys: vec![],
            foreign_keys: vec![],
        }))
    }

    async fn exec_write(&self, sql: &str) -> DbResult<ResultView> {
        let sql = sql.to_string();
        // Computed before `sql` moves into the closure.
        let verb = super::first_keyword(&sql).unwrap_or("STATEMENT");
        let (affected, last_insert_id) = self
            .conn
            .call(move |c| -> Result<(u64, i64), DbError> {
                let affected = c
                    .execute(&sql, rusqlite::params![])
                    .map_err(map_rusqlite_error)?;
                let id = if sql.to_ascii_uppercase().starts_with("INSERT") {
                    c.last_insert_rowid()
                } else {
                    0
                };
                Ok((affected as u64, id))
            })
            .await
            .map_err(map_tokio_error)?;

        let mut msg = format!("{verb}: {affected} row(s) affected");
        if last_insert_id != 0 {
            msg.push_str(&format!(" (last insert id: {last_insert_id})"));
        }
        Ok(ResultView::Text(msg))
    }
}
