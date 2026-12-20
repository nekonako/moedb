//! Object browser for SQLite: flat tree over the file's default schema.
//!
//! Root lists tables and views (internal `sqlite_%` tables hidden), each
//! expanding into columns via `PRAGMA table_info`. Foreign keys come from
//! `PRAGMA foreign_key_list` and are reported with an empty `ref_schema` so
//! the viewer's `gd` jump resolves within this file.

use std::{
    fmt::Write as _,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use async_trait::async_trait;
use tokio_rusqlite::Connection;
use tokio_rusqlite::rusqlite;

use super::{map_rusqlite_error, map_tokio_error, quote_ident};
use crate::database::{
    Node, NodeKind, QueryResult, ResultView, Value,
    browser::{Browser, PreviewOptions},
    error::{DbError, DbResult},
    value::{Column, ForeignKeyRef},
};

pub struct SqliteBrowser {
    pub conn: Connection,
    pub path: String,
    pub alive: Arc<AtomicBool>,
}

impl SqliteBrowser {
    fn ensure_alive(&self) -> DbResult<()> {
        if !self.alive.load(Ordering::Relaxed) {
            return Err(DbError::Connection(format!(
                "connection to {} closed — press C to reconnect",
                self.path
            )));
        }
        Ok(())
    }
}

/// Run a query on the background thread, collecting up to `max_rows` rows.
async fn run_query(conn: &Connection, sql: &str, max_rows: usize) -> DbResult<Vec<Vec<Value>>> {
    let sql = sql.to_string();
    conn.call(move |c| -> Result<Vec<Vec<Value>>, DbError> {
        let mut stmt = c.prepare(&sql).map_err(map_rusqlite_error)?;
        let col_count = stmt.column_count();
        let mut rows = Vec::new();
        let mut rs = stmt
            .query(rusqlite::params![])
            .map_err(map_rusqlite_error)?;
        while let Some(row) = rs.next().map_err(map_rusqlite_error)? {
            if rows.len() >= max_rows {
                break;
            }
            let mut vals = Vec::with_capacity(col_count);
            for i in 0..col_count {
                vals.push(super::decode_value(
                    row.get::<usize, rusqlite::types::Value>(i)
                        .map_err(map_rusqlite_error)?,
                ));
            }
            rows.push(vals);
        }
        Ok(rows)
    })
    .await
    .map_err(map_tokio_error)
}

#[async_trait]
impl Browser for SqliteBrowser {
    async fn children(&mut self, path: &[String]) -> DbResult<Vec<Node>> {
        self.ensure_alive()?;
        if path.is_empty() {
            self.list_tables().await
        } else {
            // Both [table] (root click) and [schema, table] (gd jump) land
            // here; SQLite has no schema layer, so the last element is it.
            let table = path.last().cloned().unwrap_or_default();
            self.list_columns(&table).await
        }
    }

    async fn preview(&mut self, path: &[String], opts: &PreviewOptions) -> DbResult<QueryResult> {
        self.ensure_alive()?;
        let table = path
            .last()
            .cloned()
            .ok_or_else(|| DbError::Internal("preview: empty path".into()))?;

        let mut sql = format!("SELECT * FROM {}", quote_ident(&table));
        if let Some(filter) = &opts.filter {
            if !filter.trim().is_empty() {
                sql.push_str(" WHERE ");
                sql.push_str(filter);
            }
        }
        if let Some((col, dir)) = &opts.order_by {
            sql.push_str(&format!(" ORDER BY {} {}", quote_ident(col), dir.as_sql()));
        }
        // Fetch one extra row to detect "has more".
        let fetch_limit = opts.limit.saturating_add(1).max(1);
        sql.push_str(&format!(" LIMIT {fetch_limit} OFFSET {}", opts.offset));

        let mut rows = run_query(&self.conn, &sql, opts.limit + 1).await?;
        let has_more = rows.len() > opts.limit;
        rows.truncate(opts.limit);
        let affected_rows = rows.len() as u64;

        // The grid wants column metadata too; derive it from the table's
        // declared columns so the viewer can render headers.
        let columns = self.table_columns_meta(&table).await.unwrap_or_default();

        let primary_keys = self.fetch_primary_keys(&table).await.unwrap_or_default();
        let foreign_keys = self.fetch_foreign_keys(&table).await.unwrap_or_default();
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
        self.ensure_alive()?;
        let table = path
            .last()
            .cloned()
            .ok_or_else(|| DbError::Internal("describe: empty path".into()))?;

        let mut doc = String::new();
        let _ = writeln!(doc, "TABLE: {}", table);

        // Original DDL, when we can find it.
        let ddl_rows = run_query(
            &self.conn,
            &format!(
                "SELECT sql FROM sqlite_master WHERE name = {} LIMIT 1",
                sql_str(&table)
            ),
            1,
        )
        .await?;
        if let Some(sql) = ddl_rows.first().and_then(|r| r.first()) {
            if let Value::String(s) = sql {
                let _ = writeln!(doc, "\nSCHEMA:\n{s}");
            }
        }

        // Columns (cid, name, type, notnull, dflt_value, pk).
        let cols = run_query(
            &self.conn,
            &format!("PRAGMA table_info({})", quote_ident(&table)),
            1000,
        )
        .await?;
        let _ = writeln!(doc, "\nCOLUMNS ({})", cols.len());
        for row in &cols {
            let name = row.get(1).map(Value::to_pretty_string).unwrap_or_default();
            let ty = row.get(2).map(Value::to_pretty_string).unwrap_or_default();
            let notnull = row.get(3).map(Value::to_pretty_string).unwrap_or_default();
            let pk = row.get(5).map(Value::to_pretty_string).unwrap_or_default();
            let mut flags = Vec::new();
            if !pk.is_empty() && pk != "0" {
                flags.push("PK".to_string());
            }
            if notnull == "1" && pk.is_empty() {
                flags.push("NOT NULL".to_string());
            }
            let ty = if ty.is_empty() { "-".to_string() } else { ty };
            let _ = writeln!(doc, "  {name:<20} {ty:<20} {}", flags.join(", "));
        }

        // Indexes.
        let idx_rows = run_query(
            &self.conn,
            &format!("PRAGMA index_list({})", quote_ident(&table)),
            100,
        )
        .await?;
        if !idx_rows.is_empty() {
            let _ = writeln!(doc, "\nINDEXES");
            for row in &idx_rows {
                let name = row.get(1).map(Value::to_pretty_string).unwrap_or_default();
                let unique = row.get(2).map(Value::to_pretty_string).unwrap_or_default();
                let partial = row.get(4).map(Value::to_pretty_string).unwrap_or_default();
                let cols = run_query(
                    &self.conn,
                    &format!("PRAGMA index_info({})", sql_str(&name)),
                    100,
                )
                .await
                .unwrap_or_default();
                let col_names: Vec<String> = cols
                    .iter()
                    .filter_map(|r| r.get(1).map(Value::to_pretty_string))
                    .collect();
                let mut flags = Vec::new();
                if unique == "1" {
                    flags.push("UNIQUE".to_string());
                }
                if partial == "1" {
                    flags.push("PARTIAL".to_string());
                }
                let _ = writeln!(
                    doc,
                    "  {name}{} ({})",
                    if flags.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}]", flags.join(", "))
                    },
                    col_names.join(", ")
                );
            }
        }

        // Foreign keys.
        let fks = self.fetch_foreign_keys(&table).await.unwrap_or_default();
        if !fks.is_empty() {
            let _ = writeln!(doc, "\nFOREIGN KEYS");
            for fk in &fks {
                let _ = writeln!(doc, "  {} → {}.{}", fk.column, fk.ref_table, fk.ref_column);
            }
        }

        Ok(ResultView::Text(doc))
    }

    fn sample_query(&self, path: &[String], limit: usize) -> DbResult<String> {
        let table = path
            .last()
            .cloned()
            .ok_or_else(|| DbError::Internal("sample_query: empty path".into()))?;
        Ok(format!(
            "SELECT * FROM {} LIMIT {limit}",
            quote_ident(&table)
        ))
    }
}

impl SqliteBrowser {
    async fn list_tables(&mut self) -> DbResult<Vec<Node>> {
        let rows = run_query(
            &self.conn,
            "SELECT name, type FROM sqlite_master \
             WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite_%' \
             ORDER BY type, name",
            10_000,
        )
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let name = row.first().map(Value::to_pretty_string)?;
                let ty = row.get(1).map(Value::to_pretty_string).unwrap_or_default();
                Some(Node {
                    name,
                    kind: if ty == "view" {
                        NodeKind::View
                    } else {
                        NodeKind::Table
                    },
                    detail: None,
                    has_children: true,
                })
            })
            .collect())
    }

    async fn list_columns(&mut self, table: &str) -> DbResult<Vec<Node>> {
        let rows = run_query(
            &self.conn,
            &format!("PRAGMA table_info({})", quote_ident(table)),
            1000,
        )
        .await?;
        // PRAGMA table_info columns: cid, name, type, notnull, dflt_value, pk
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let name = row.get(1).map(Value::to_pretty_string)?;
                let ty = row.get(2).map(Value::to_pretty_string).unwrap_or_default();
                let notnull = row.get(3).map(Value::to_pretty_string).unwrap_or_default();
                let pk = row.get(5).map(Value::to_pretty_string).unwrap_or_default();
                let mut detail = Vec::new();
                if !ty.is_empty() {
                    detail.push(ty);
                }
                if !pk.is_empty() && pk != "0" {
                    detail.push("PK".to_string());
                }
                if notnull == "1" && pk.is_empty() {
                    detail.push("NOT NULL".to_string());
                }
                Some(Node {
                    name,
                    kind: NodeKind::Column,
                    detail: if detail.is_empty() {
                        None
                    } else {
                        Some(detail.join(" "))
                    },
                    has_children: false,
                })
            })
            .collect())
    }

    /// Column metadata for the grid, derived from `PRAGMA table_info`.
    async fn table_columns_meta(&mut self, table: &str) -> DbResult<Vec<Column>> {
        let rows = run_query(
            &self.conn,
            &format!("PRAGMA table_info({})", quote_ident(table)),
            1000,
        )
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let name = row.get(1).map(Value::to_pretty_string)?;
                let ty = row.get(2).map(Value::to_pretty_string).unwrap_or_default();
                Some(Column {
                    name,
                    data_type: if ty.is_empty() { "TEXT".into() } else { ty },
                })
            })
            .collect())
    }

    async fn fetch_primary_keys(&mut self, table: &str) -> DbResult<Vec<String>> {
        let rows = run_query(
            &self.conn,
            &format!("PRAGMA table_info({})", quote_ident(table)),
            1000,
        )
        .await?;
        let mut keyed: Vec<(i64, String)> = rows
            .into_iter()
            .filter_map(|row| {
                let name = row.get(1).map(Value::to_pretty_string)?;
                let pk = row.get(5).map(Value::to_pretty_string).unwrap_or_default();
                let n: i64 = pk.parse().unwrap_or(0);
                (n > 0).then_some((n, name))
            })
            .collect();
        keyed.sort_by_key(|(n, _)| *n);
        Ok(keyed.into_iter().map(|(_, name)| name).collect())
    }

    async fn fetch_foreign_keys(&mut self, table: &str) -> DbResult<Vec<ForeignKeyRef>> {
        // PRAGMA foreign_key_list columns: id, seq, table, from, to, ...
        let rows = run_query(
            &self.conn,
            &format!("PRAGMA foreign_key_list({})", quote_ident(table)),
            100,
        )
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let column = row.get(3).map(Value::to_pretty_string)?;
                Some(ForeignKeyRef {
                    column,
                    ref_schema: String::new(),
                    ref_table: row.get(2).map(Value::to_pretty_string).unwrap_or_default(),
                    ref_column: row.get(4).map(Value::to_pretty_string).unwrap_or_default(),
                })
            })
            .collect())
    }
}

/// Single-quoted string literal for PRAGMA arguments (SQLite uses '' to
/// escape a single quote).
fn sql_str(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}
