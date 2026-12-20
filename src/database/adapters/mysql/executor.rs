//! SQL executor for the MySQL/MariaDB adapter.
//!
//! Multi-statement scripts are split with the shared `split_statements`
//! helper (Postgres' splitter handles plain SQL fine) and run sequentially;
//! the last result view wins, like the PostgreSQL adapter.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use async_trait::async_trait;
use mysql_async::{Pool, prelude::Queryable};

use super::{first_keyword, is_read_sql, map_mysql_error, run_read};
use crate::database::{
    error::{DbError, DbResult},
    executor::QueryExecutor,
    result_view::ResultView,
    value::QueryResult,
};

pub struct MySqlExecutor {
    pub pool: Pool,
    pub alive: Arc<AtomicBool>,
}

#[async_trait]
impl QueryExecutor for MySqlExecutor {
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

impl MySqlExecutor {
    async fn exec_single(&self, sql: &str) -> DbResult<ResultView> {
        let mut conn = self.pool.get_conn().await.map_err(map_mysql_error)?;

        if is_read_sql(sql) {
            let (columns, rows, has_more) = run_read(&mut conn, sql, &[]).await?;
            let affected_rows = rows.len() as u64;
            return Ok(ResultView::Grid(QueryResult {
                columns,
                rows,
                affected_rows,
                has_more,
                primary_keys: vec![],
                foreign_keys: vec![],
            }));
        }

        let mut result = conn.query_iter(sql).await.map_err(map_mysql_error)?;
        // Drain the (empty) stream so the OK packet is processed.
        loop {
            match result.next().await {
                Ok(Some(_item)) => {}
                Ok(None) => break,
                Err(e) => return Err(map_mysql_error(e)),
            }
        }
        let affected = result.affected_rows();
        let last_insert_id = result.last_insert_id();
        result.drop_result().await.map_err(map_mysql_error)?;

        let verb = first_keyword(sql).unwrap_or("STATEMENT");
        let msg = match verb {
            "INSERT" | "UPDATE" | "DELETE" | "REPLACE" => {
                let mut text = format!("{verb}: {affected} row(s) affected");
                if let Some(id) = last_insert_id {
                    text.push_str(&format!(" (last insert id: {id})"));
                }
                text
            }
            _ => format!("{verb}: OK"),
        };
        Ok(ResultView::Text(msg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_classifies_as_write() {
        assert!(!is_read_sql("REPLACE INTO t VALUES (1, 2)"));
        assert_eq!(
            first_keyword("REPLACE INTO t VALUES (1, 2)"),
            Some("REPLACE")
        );
    }
}
