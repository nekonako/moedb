use super::value::decode_value;
use crate::database::{
    browser::Browser,
    error::{DbError, DbResult},
    node::Node,
    value::{Column, QueryResult},
};
use async_trait::async_trait;
use std::sync::Arc;
use tokio_postgres::Client;

pub struct PostgresBrowser {
    pub client: Arc<Client>,
}

#[async_trait]
impl Browser for PostgresBrowser {
    async fn children(&mut self, path: &[String]) -> DbResult<Vec<Node>> {
        match path.len() {
            0 => self.list_schemas().await,
            1 => self.list_relations(&path[0]).await,
            2 => self.list_columns(&path[0], &path[1]).await,
            _ => Ok(vec![]),
        }
    }

    async fn preview(
        &mut self,
        path: &[String],
        limit: usize,
        offset: usize,
    ) -> DbResult<QueryResult> {
        let (schema, table) = match path {
            [s, t] => (s.as_str(), t.as_str()),
            _ => {
                return Err(DbError::Internal(
                    "preview path must be [schema, table]".into(),
                ));
            }
        };

        let sql = format!(
            "SELECT * FROM {}.{} LIMIT {} OFFSET {}",
            quote_ident(schema),
            quote_ident(table),
            limit + 1,
            offset
        );

        let stmt = self.client.prepare(&sql).await.map_err(map_err)?;
        let columns: Vec<Column> = stmt
            .columns()
            .iter()
            .map(|c| Column {
                name: c.name().to_string(),
                data_type: c.type_().name().to_string(),
            })
            .collect();

        let mut rows = self.client.query(&stmt, &[]).await.map_err(map_err)?;
        let has_more = rows.len() > limit;
        rows.truncate(limit);

        let values = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                (0..row.len())
                    .map(|j| decode_value(row, i, j))
                    .collect::<DbResult<Vec<_>>>()
            })
            .collect::<DbResult<Vec<_>>>()?;

        Ok(QueryResult {
            columns,
            rows: values,
            affected_rows: 0,
            has_more,
        })
    }
}

impl PostgresBrowser {
    async fn list_schemas(&mut self) -> DbResult<Vec<Node>> {
        let rows = self
            .client
            .query(
                "SELECT schema_name FROM information_schema.schemata  
                 WHERE schema_name NOT IN ('pg_catalog','information_schema')  
                   AND schema_name NOT LIKE 'pg_toast%'  
                 ORDER BY schema_name",
                &[],
            )
            .await
            .map_err(map_err)?;

        Ok(rows
            .iter()
            .map(|r| Node::schema(r.get::<_, String>(0)))
            .collect())
    }

    async fn list_relations(&mut self, schema: &str) -> DbResult<Vec<Node>> {
        let rows = self
            .client
            .query(
                "SELECT c.relname, c.relkind  
                 FROM pg_class c  
                 JOIN pg_namespace n ON n.oid = c.relnamespace  
                 WHERE n.nspname = $1 AND c.relkind IN ('r','v','m','f')  
                 ORDER BY c.relkind, c.relname",
                &[&schema],
            )
            .await
            .map_err(map_err)?;

        Ok(rows
            .iter()
            .map(|r| {
                let name: String = r.get(0);
                match r.get::<_, i8>(1) as u8 as char {
                    'v' | 'm' => Node::view(name),
                    _ => Node::table(name),
                }
            })
            .collect())
    }

    async fn list_columns(&mut self, schema: &str, table: &str) -> DbResult<Vec<Node>> {
        let rows = self
            .client
            .query(
                "SELECT column_name, data_type  
                 FROM information_schema.columns  
                 WHERE table_schema = $1 AND table_name = $2  
                 ORDER BY ordinal_position",
                &[&schema, &table],
            )
            .await
            .map_err(map_err)?;

        Ok(rows
            .iter()
            .map(|r| Node::column(r.get::<_, String>(0), r.get::<_, String>(1)))
            .collect())
    }
}

fn quote_ident(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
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
