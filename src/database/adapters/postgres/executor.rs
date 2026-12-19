use std::sync::Arc;

use async_trait::async_trait;
use futures::{StreamExt, pin_mut};
use tokio_postgres::Client;

use super::map_err;
use super::sql_split::split_statements;
use super::value::decode_value;
use crate::database::{
    error::{DbError, DbResult},
    executor::QueryExecutor,
    result_view::ResultView,
    value::{Column, QueryResult},
};

/// Upper bound of rows streamed into memory for arbitrary SQL queries.
const MAX_QUERY_ROWS: usize = 2000;

pub struct PostgresExecutor {
    pub client: Arc<Client>,
}

#[async_trait]
impl QueryExecutor for PostgresExecutor {
    async fn query(&mut self, input: &str) -> DbResult<ResultView> {
        if self.client.is_closed() {
            return Err(DbError::Connection(
                "connection closed — press C to reconnect".into(),
            ));
        }

        let statements = split_statements(input);
        if statements.is_empty() {
            return Ok(ResultView::Text("Empty query".into()));
        }

        if statements.len() == 1 {
            return self.exec_single(statements[0].text).await;
        }

        // Execute multi-statement scripts sequentially and report summary / last grid.
        let mut logs = Vec::with_capacity(statements.len());
        let mut last_view = None;

        for (idx, stmt) in statements.iter().enumerate() {
            match self.exec_single(stmt.text).await {
                Ok(ResultView::Text(msg)) => {
                    logs.push(format!("[{}] {}", idx + 1, msg));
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

impl PostgresExecutor {
    async fn exec_single(&self, sql: &str) -> DbResult<ResultView> {
        let stmt = self.client.prepare(sql).await.map_err(map_err)?;

        let columns: Vec<Column> = stmt
            .columns()
            .iter()
            .map(|c| Column {
                name: c.name().to_string(),
                data_type: c.type_().name().to_string(),
            })
            .collect();

        if columns.is_empty() {
            let affected = self.client.execute(&stmt, &[]).await.map_err(map_err)?;
            let verb = first_keyword(sql).unwrap_or("STATEMENT");
            let msg = if matches!(verb, "INSERT" | "UPDATE" | "DELETE" | "MERGE" | "COPY") {
                format!("{verb}: {affected} row(s) affected")
            } else {
                format!("{verb}: OK")
            };
            return Ok(ResultView::Text(msg));
        }

        let empty_params: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[];
        let stream = self
            .client
            .query_raw(&stmt, empty_params.iter().copied())
            .await
            .map_err(map_err)?;
        pin_mut!(stream);

        let mut values = Vec::new();
        let mut has_more = false;
        let mut row_i = 0usize;

        while let Some(item) = stream.next().await {
            let row = item.map_err(map_err)?;
            if values.len() >= MAX_QUERY_ROWS {
                has_more = true;
                break;
            }
            let decoded = (0..row.len())
                .map(|j| decode_value(&row, row_i, j))
                .collect::<DbResult<Vec<_>>>()?;
            values.push(decoded);
            row_i += 1;
        }

        let affected_rows = values.len() as u64;
        Ok(ResultView::Grid(QueryResult {
            columns,
            rows: values,
            affected_rows,
            has_more,
            primary_keys: vec![],
            foreign_keys: vec![],
        }))
    }
}

fn first_keyword(sql: &str) -> Option<&'static str> {
    let word = sql
        .split_whitespace()
        .find(|w| !w.starts_with("--"))?
        .to_ascii_uppercase();
    Some(match word.as_str() {
        "INSERT" => "INSERT",
        "UPDATE" => "UPDATE",
        "DELETE" => "DELETE",
        "MERGE" => "MERGE",
        "CREATE" => "CREATE",
        "ALTER" => "ALTER",
        "DROP" => "DROP",
        "TRUNCATE" => "TRUNCATE",
        "GRANT" => "GRANT",
        "REVOKE" => "REVOKE",
        "BEGIN" => "BEGIN",
        "COMMIT" => "COMMIT",
        "ROLLBACK" => "ROLLBACK",
        "SET" => "SET",
        "RESET" => "RESET",
        "VACUUM" => "VACUUM",
        "ANALYZE" => "ANALYZE",
        "COPY" => "COPY",
        "COMMENT" => "COMMENT",
        _ => "OK",
    })
}
