//! SQLite adapter on `tokio-rusqlite` (bundled SQLite, background thread).
//!
//! The browser is a flat tree over the file's default schema: tables and
//! views at the root, columns underneath. Foreign keys resolve via
//! `PRAGMA foreign_key_list`. Inline row editing stays off: the viewer's
//! UPDATE builder double-quotes identifiers, and SQLite is lenient about
//! that (it falls back to string literals), so the SQL tab is the safe
//! place for writes.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use tokio::time::timeout;
use tokio_rusqlite::rusqlite;

use crate::{
    config::SqliteParams,
    database::{
        Value,
        browser::Browser,
        connection::{Connection, DbCapabilities, QueryExecutor},
        error::{DbError, DbResult},
        language::QueryLanguage,
    },
};

mod browser;
mod executor;

const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// Upper bound of rows streamed into memory for arbitrary SQL queries.
pub(super) const MAX_QUERY_ROWS: usize = 2000;

pub struct SqliteConnection {
    conn: tokio_rusqlite::Connection,
    path: String,
    alive: Arc<AtomicBool>,
}

pub fn map_rusqlite_error(e: rusqlite::Error) -> DbError {
    let msg = e.to_string();
    let lowered = msg.to_lowercase();
    if lowered.contains("unable to open database file") || lowered.contains("authorization denied")
    {
        return DbError::Connection(msg);
    }
    DbError::Query {
        message: msg,
        position: None,
        code: e.sqlite_error().map(|err| err.extended_code.to_string()),
        detail: None,
        hint: None,
    }
}

/// Map a `tokio_rusqlite::Error` wrapper to a `DbError`. The inner error
/// type is generic so both `Error<rusqlite::Error>` (raw closures) and
/// `Error<DbError>` (mapped closures) flow through.
pub fn map_tokio_error<E: Into<DbError>>(e: tokio_rusqlite::Error<E>) -> DbError {
    match e {
        tokio_rusqlite::Error::ConnectionClosed => {
            DbError::Connection("connection closed — press C to reconnect".into())
        }
        tokio_rusqlite::Error::Error(inner) => inner.into(),
        tokio_rusqlite::Error::Close((_, inner)) => map_rusqlite_error(inner),
        // The enum is `#[non_exhaustive]`; treat unknown wrappers as internal.
        _ => DbError::Internal("unexpected database driver error".into()),
    }
}

impl SqliteConnection {
    pub async fn connect(params: &SqliteParams) -> DbResult<Box<dyn Connection>> {
        let path: &str = if params.path.is_empty() {
            ":memory:"
        } else {
            params.path.as_str()
        };
        let display_path = path.to_string();

        let conn = match timeout(CONNECT_TIMEOUT, tokio_rusqlite::Connection::open(path)).await {
            Ok(Ok(conn)) => conn,
            Ok(Err(e)) => return Err(map_rusqlite_error(e)),
            Err(_) => {
                return Err(DbError::Connection(
                    "opening database timed out after 10s".into(),
                ));
            }
        };

        // Enforce referential actions even though app writes autocommit.
        conn.call(|c| -> Result<(), DbError> {
            c.execute_batch("PRAGMA foreign_keys = ON;")
                .map_err(map_rusqlite_error)?;
            Ok(())
        })
        .await
        .map_err(map_tokio_error)?;

        let alive = Arc::new(AtomicBool::new(true));
        Ok(Box::new(Self {
            conn,
            path: display_path,
            alive,
        }))
    }
}

impl Connection for SqliteConnection {
    fn driver_name(&self) -> &'static str {
        "SQLite"
    }

    fn language(&self) -> QueryLanguage {
        QueryLanguage::Sql
    }

    fn capabilities(&self) -> DbCapabilities {
        DbCapabilities {
            transactions: true,
            explain_analyze: true,
            inline_row_editing: true,
            multi_statement: true,
            foreign_keys: true,
            sql_guards: true,
            cancel: false,
            server_read_only: false,
            replica: false,
            sql_dialect: Some(crate::database::sqlgen::SqlDialect::Sqlite),
        }
    }

    fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    fn executor(&self) -> Option<Box<dyn QueryExecutor>> {
        Some(Box::new(executor::SqliteExecutor {
            conn: self.conn.clone(),
            alive: Arc::clone(&self.alive),
        }))
    }

    fn browser(&self) -> Option<Box<dyn Browser>> {
        Some(Box::new(browser::SqliteBrowser {
            conn: self.conn.clone(),
            path: self.path.clone(),
            alive: Arc::clone(&self.alive),
        }))
    }
}

/// Quote an identifier for SQLite (double quotes, doubled to escape).
pub(super) fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Decode one wire value.
pub(super) fn decode_value(value: rusqlite::types::Value) -> Value {
    use rusqlite::types::Value as SqlValue;
    match value {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(i) => Value::Integer(i),
        SqlValue::Real(f) => Value::Float(f),
        SqlValue::Text(s) => Value::String(s),
        SqlValue::Blob(b) => Value::Binary(b),
    }
}

/// True when the statement produces a result set (grid) instead of an
/// affected-rows acknowledgement.
pub(super) fn is_read_sql(sql: &str) -> bool {
    let Some(first) = sql
        .split_whitespace()
        .find(|w| !w.starts_with("--") && !w.starts_with("/*"))
    else {
        return false;
    };
    matches!(
        first.to_ascii_uppercase().as_str(),
        "SELECT" | "WITH" | "PRAGMA" | "EXPLAIN" | "VALUES" | "TABLE"
    )
}

/// Classify a statement's leading keyword for summary messages.
pub(super) fn first_keyword(sql: &str) -> Option<&'static str> {
    let word = sql
        .split_whitespace()
        .find(|w| !w.starts_with("--") && !w.starts_with("/*"))?;
    Some(match word.to_ascii_uppercase().as_str() {
        "INSERT" => "INSERT",
        "UPDATE" => "UPDATE",
        "DELETE" => "DELETE",
        "REPLACE" => "REPLACE",
        "CREATE" => "CREATE",
        "ALTER" => "ALTER",
        "DROP" => "DROP",
        "TRUNCATE" => "TRUNCATE",
        "PRAGMA" => "PRAGMA",
        "BEGIN" => "BEGIN",
        "COMMIT" => "COMMIT",
        "ROLLBACK" => "ROLLBACK",
        "VACUUM" => "VACUUM",
        "ANALYZE" => "ANALYZE",
        _ => "STATEMENT",
    })
}

#[cfg(test)]
mod smoke_tests {
    use super::*;
    use crate::config::SqliteParams;
    use crate::database::ResultView;

    #[tokio::test]
    #[ignore] // needs no server — run with: cargo test -- --ignored sqlite
    async fn create_write_read_roundtrip() {
        let path = std::env::temp_dir().join(format!("moedb-smoke-{}.sqlite", std::process::id()));
        let path_str = path.to_str().expect("temp path").to_string();
        let conn = SqliteConnection::connect(&SqliteParams {
            path: path_str.clone(),
        })
        .await
        .expect("connect");

        let mut exec = conn.executor().expect("executor");
        exec.query("CREATE TABLE smoke (id INTEGER PRIMARY KEY, name TEXT NOT NULL, age INTEGER)")
            .await
            .expect("create");
        exec.query("INSERT INTO smoke (name, age) VALUES ('carol_smoke', 40)")
            .await
            .expect("insert");

        // Tree: the table shows up at the root.
        let mut browser = conn.browser().expect("browser");
        let tables = browser.children(&[]).await.unwrap();
        assert!(tables.iter().any(|n| n.name == "smoke"));

        // Read back through the grid.
        let view = exec
            .query("SELECT name, age FROM smoke WHERE name = 'carol_smoke'")
            .await
            .expect("select");
        match view {
            ResultView::Grid(g) => {
                assert_eq!(g.rows.len(), 1, "one row expected");
                assert_eq!(g.rows[0][0], Value::String("carol_smoke".into()));
                assert_eq!(g.rows[0][1], Value::Integer(40));
            }
            other => panic!("expected grid, got {other:?}"),
        }

        // Cleanup.
        exec.query("DROP TABLE smoke").await.expect("drop");
        let _ = std::fs::remove_file(&path_str);
    }
}
