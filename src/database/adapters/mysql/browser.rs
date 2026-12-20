//! Object browser for MySQL/MariaDB: flat tree over the connected database.
//!
//! Root lists tables and views, tables expand into columns. Foreign-key
//! references are reported with `ref_schema` set to the connected database so
//! the viewer's `gd` jump (path `[schema, table]`) resolves here.

use std::fmt::Write as _;

use async_trait::async_trait;
use mysql_async::Pool;

use super::{map_mysql_error, run_read, run_read_limited};
use crate::database::{
    Node, NodeKind, QueryResult, ResultView, Value,
    browser::{Browser, PreviewOptions},
    error::{DbError, DbResult},
    value::ForeignKeyRef,
};

pub struct MySqlBrowser {
    pub pool: Pool,
    pub db: String,
}

/// Backtick-quote an identifier for the text protocol.
fn quote_ident(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

#[async_trait]
impl Browser for MySqlBrowser {
    async fn children(&mut self, path: &[String]) -> DbResult<Vec<Node>> {
        match path.len() {
            // Root: tables+views of the connected db. `[db]` (a FK jump root)
            // shows the same list.
            0 | 1 if path.is_empty() || path[0] == self.db => self.list_tables().await,
            1 => self.list_columns(&path[0]).await,
            // `[schema, table]` — FK-jump shape; the table is the last element.
            2 => self.list_columns(&path[1]).await,
            _ => Ok(vec![]),
        }
    }

    async fn preview(&mut self, path: &[String], opts: &PreviewOptions) -> DbResult<QueryResult> {
        let table = path
            .last()
            .ok_or_else(|| DbError::Internal("preview: empty path".into()))?;

        let mut sql = format!("SELECT * FROM {}", quote_ident(table));
        if let Some(filter) = opts.filter.as_deref().map(str::trim)
            && !filter.is_empty()
        {
            sql.push_str(" WHERE ");
            sql.push_str(filter);
        }
        if let Some((col, dir)) = &opts.order_by {
            sql.push_str(&format!(" ORDER BY {} {}", quote_ident(col), dir.as_sql()));
        }
        // Fetch one extra row to detect "has more", like the PG adapter.
        let fetch_limit = opts.limit.saturating_add(1).max(1);
        let mut conn = self.pool.get_conn().await.map_err(map_mysql_error)?;
        let (columns, mut rows, _has_more) =
            run_read_limited(&mut conn, &sql, &[], fetch_limit).await?;
        let has_more = rows.len() > opts.limit;
        rows.truncate(opts.limit);
        let affected_rows = rows.len() as u64;

        let primary_keys = self.fetch_primary_keys(table).await.unwrap_or_default();
        let foreign_keys = self.fetch_foreign_keys(table).await.unwrap_or_default();
        Ok(QueryResult {
            columns,
            rows,
            affected_rows,
            has_more,
            primary_keys,
            foreign_keys,
        })
    }

    async fn describe(&mut self, path: &[String]) -> DbResult<ResultView> {
        let table = path.last().cloned().unwrap_or_default();
        let mut conn = self.pool.get_conn().await.map_err(map_mysql_error)?;
        let mut doc = String::new();

        // Summary row from information_schema.tables.
        let summary: Vec<Vec<Value>> = {
            let (cols, rows, _) = run_read(
                &mut conn,
                "SELECT ENGINE, TABLE_ROWS, TABLE_COLLATION, TABLE_COMMENT \
                 FROM information_schema.tables \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? LIMIT 1",
                &[table.as_str()],
            )
            .await?;
            let _ = cols;
            rows
        };
        let _ = writeln!(doc, "TABLE: {}.{}", self.db, quote_ident(&table));
        if let Some(row) = summary.first() {
            let engine = row.first().map(Value::to_pretty_string).unwrap_or_default();
            let est_rows = row.get(1).map(Value::to_pretty_string).unwrap_or_default();
            let collation = row.get(2).map(Value::to_pretty_string).unwrap_or_default();
            let comment = row.get(3).map(Value::to_pretty_string).unwrap_or_default();
            let mut parts = vec![format!("Engine: {engine}")];
            if !est_rows.is_empty() && est_rows != "0" {
                parts.push(format!("~{est_rows} rows"));
            }
            if !collation.is_empty() {
                parts.push(format!("Collation: {collation}"));
            }
            let _ = writeln!(doc, "{}", parts.join(" | "));
            if !comment.is_empty() && comment != "NULL" {
                let _ = writeln!(doc, "Comment: {comment}");
            }
        }

        // Columns.
        let cols: Vec<Vec<Value>> = {
            let (col_meta, rows, _) = run_read(
                &mut conn,
                "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_KEY, EXTRA, COLUMN_COMMENT \
                 FROM information_schema.columns \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? \
                 ORDER BY ORDINAL_POSITION",
                &[table.as_str()],
            )
            .await?;
            let _ = col_meta;
            rows
        };
        let _ = writeln!(doc, "\nCOLUMNS ({})", cols.len());
        for row in &cols {
            let name = row.first().map(Value::to_pretty_string).unwrap_or_default();
            let ty = row.get(1).map(Value::to_pretty_string).unwrap_or_default();
            let nullable = row.get(2).map(Value::to_pretty_string).unwrap_or_default();
            let key = row.get(3).map(Value::to_pretty_string).unwrap_or_default();
            let extra = row.get(4).map(Value::to_pretty_string).unwrap_or_default();
            let comment = row.get(5).map(Value::to_pretty_string).unwrap_or_default();
            let mut flags = Vec::new();
            if key == "PRI" {
                flags.push("PK".to_string());
            } else if key == "UNI" {
                flags.push("UNIQUE".to_string());
            } else if key == "MUL" {
                flags.push("INDEX".to_string());
            }
            if nullable == "NO" {
                flags.push("NOT NULL".to_string());
            }
            if !extra.is_empty() && extra != "" {
                flags.push(extra);
            }
            if !comment.is_empty() && comment != "NULL" {
                flags.push(format!("-- {comment}"));
            }
            let _ = writeln!(doc, "  {name:<20} {ty:<20} {}", flags.join(", "));
        }

        // Indexes.
        let idx: Vec<Vec<Value>> = {
            let (col_meta, rows, _) = run_read(
                &mut conn,
                "SELECT INDEX_NAME, NON_UNIQUE, SEQ_IN_INDEX, COLUMN_NAME \
                 FROM information_schema.statistics \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? \
                 ORDER BY INDEX_NAME, SEQ_IN_INDEX",
                &[table.as_str()],
            )
            .await?;
            let _ = col_meta;
            rows
        };
        if !idx.is_empty() {
            let _ = writeln!(doc, "\nINDEXES");
            let mut current = String::new();
            let mut cols_buf: Vec<String> = Vec::new();
            let mut unique = true;
            for row in &idx {
                let name = row.first().map(Value::to_pretty_string).unwrap_or_default();
                if name != current {
                    if !current.is_empty() {
                        let _ = writeln!(
                            doc,
                            "  {current}{} ({})",
                            if unique { " (UNIQUE)" } else { "" },
                            cols_buf.join(", ")
                        );
                    }
                    current = name;
                    unique = row.get(1).map(Value::to_pretty_string).unwrap_or_default() == "0";
                    cols_buf.clear();
                }
                cols_buf.push(row.get(3).map(Value::to_pretty_string).unwrap_or_default());
            }
            if !current.is_empty() {
                let _ = writeln!(
                    doc,
                    "  {current}{} ({})",
                    if unique { " (UNIQUE)" } else { "" },
                    cols_buf.join(", ")
                );
            }
        }

        Ok(ResultView::Text(doc))
    }

    fn sample_query(&self, path: &[String], limit: usize) -> DbResult<String> {
        let table = path
            .last()
            .ok_or_else(|| DbError::Internal("sample_query: empty path".into()))?;
        Ok(format!(
            "SELECT * FROM {} LIMIT {limit}",
            quote_ident(table)
        ))
    }
}

impl MySqlBrowser {
    async fn list_tables(&mut self) -> DbResult<Vec<Node>> {
        let mut conn = self.pool.get_conn().await.map_err(map_mysql_error)?;
        let (_cols, rows, _) = run_read(
            &mut conn,
            "SELECT TABLE_NAME, TABLE_TYPE, TABLE_ROWS \
             FROM information_schema.tables \
             WHERE TABLE_SCHEMA = DATABASE() \
             ORDER BY TABLE_TYPE, TABLE_NAME",
            &[],
        )
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let name = row.first().map(Value::to_pretty_string)?;
                let ty = row.get(1).map(Value::to_pretty_string).unwrap_or_default();
                let est = row.get(2).map(Value::to_pretty_string).unwrap_or_default();
                let detail = if est.is_empty() || est == "0" || est == "NULL" {
                    None
                } else {
                    Some(format!("~{est} rows"))
                };
                Some(if ty == "VIEW" {
                    Node::view(name, detail)
                } else {
                    Node::table(name, detail)
                })
            })
            .collect())
    }

    async fn list_columns(&mut self, table: &str) -> DbResult<Vec<Node>> {
        let mut conn = self.pool.get_conn().await.map_err(map_mysql_error)?;
        let (_cols, rows, _) = run_read(
            &mut conn,
            "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_KEY \
             FROM information_schema.columns \
             WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? \
             ORDER BY ORDINAL_POSITION",
            &[table],
        )
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let name = row.first().map(Value::to_pretty_string)?;
                let ty = row.get(1).map(Value::to_pretty_string).unwrap_or_default();
                let nullable = row.get(2).map(Value::to_pretty_string).unwrap_or_default();
                let key = row.get(3).map(Value::to_pretty_string).unwrap_or_default();
                let mut detail = vec![ty];
                if key == "PRI" {
                    detail.push("PK".to_string());
                }
                if nullable == "NO" && key != "PRI" {
                    detail.push("NOT NULL".to_string());
                }
                Some(Node {
                    name,
                    kind: NodeKind::Column,
                    detail: Some(detail.join(" ")),
                    has_children: false,
                })
            })
            .collect())
    }

    async fn fetch_primary_keys(&mut self, table: &str) -> DbResult<Vec<String>> {
        let mut conn = self.pool.get_conn().await.map_err(map_mysql_error)?;
        // Same source of truth as the explorer tree (`COLUMN_KEY = 'PRI'`), so
        // the inline-edit gate always agrees with the "(int PK)" badge users
        // see. The old table_constraints ⋈ key_column_usage join lacked a
        // `k.TABLE_NAME = t.TABLE_NAME` predicate: every InnoDB PK constraint
        // is named 'PRIMARY', so the join returned the PK columns of EVERY
        // table in the schema; foreign PK names then made the edit gate
        // reject rows ("requires a Primary Key") on multi-table databases.
        let (_cols, rows, _) = run_read(
            &mut conn,
            "SELECT COLUMN_NAME \
             FROM information_schema.columns \
             WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? \
               AND COLUMN_KEY = 'PRI' \
             ORDER BY ORDINAL_POSITION",
            &[table],
        )
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| row.first().map(Value::to_pretty_string))
            .collect())
    }

    async fn fetch_foreign_keys(&mut self, table: &str) -> DbResult<Vec<ForeignKeyRef>> {
        let mut conn = self.pool.get_conn().await.map_err(map_mysql_error)?;
        let (_cols, rows, _) = run_read(
            &mut conn,
            "SELECT COLUMN_NAME, REFERENCED_TABLE_SCHEMA, REFERENCED_TABLE_NAME, REFERENCED_COLUMN_NAME \
             FROM information_schema.key_column_usage \
             WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? \
               AND REFERENCED_TABLE_NAME IS NOT NULL",
            &[table],
        )
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let column = row.first().map(Value::to_pretty_string)?;
                Some(ForeignKeyRef {
                    column,
                    ref_schema: row
                        .get(1)
                        .map(Value::to_pretty_string)
                        .unwrap_or_else(|| self.db.clone()),
                    ref_table: row.get(2).map(Value::to_pretty_string).unwrap_or_default(),
                    ref_column: row.get(3).map(Value::to_pretty_string).unwrap_or_default(),
                })
            })
            .collect())
    }
}
