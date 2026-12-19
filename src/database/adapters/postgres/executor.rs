use std::sync::Arc;

use async_trait::async_trait;
use tokio_postgres::Client;

use crate::database::{
    adapters::postgres::value::decode_value,
    error::{DbError, DbResult},
    executor::SqlExecutor,
    value::{Column, QueryResult},
};
use crate::state::ResultView;

pub struct PostgresExecutor {
    pub client: Arc<Client>,
}

#[async_trait]
impl SqlExecutor for PostgresExecutor {
    async fn query(&mut self, input: &str) -> DbResult<ResultView> {
        let stmt = self.client.prepare(input).await.map_err(map_err)?;

        let columns: Vec<Column> = stmt
            .columns()
            .iter()
            .map(|c| Column {
                name: c.name().to_string(),
                data_type: c.type_().name().to_string(),
            })
            .collect();

        let rows = self.client.query(&stmt, &[]).await.map_err(map_err)?;
        // TODO: add something magic with limit
        let limit = 10;
        let has_more = rows.len() > limit;
        if columns.is_empty() {
            return Ok(ResultView::Text(format!("{} rows", rows.len())));
        }

        let values = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                (0..row.len())
                    .map(|j| decode_value(row, i, j))
                    .collect::<DbResult<Vec<_>>>()
            })
            .collect::<DbResult<Vec<_>>>()?;

        Ok(ResultView::Grid(QueryResult {
            columns,
            rows: values,
            affected_rows: 0,
            has_more,
        }))
    }
}

fn map_err(e: tokio_postgres::Error) -> DbError {
    let position = e.as_db_error().and_then(|d| match d.position() {
        Some(tokio_postgres::error::ErrorPosition::Original(p)) => Some(*p as usize),
        _ => None,
    });
    DbError::Query {
        message: e.to_string(),
        position,
    }
}
