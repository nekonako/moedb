//! MySQL / MariaDB adapter on `mysql_async` (text protocol, pooled).
//!
//! The browser mirrors the PostgreSQL one but scoped to the connected
//! database: tables/views at the root, columns underneath. Foreign keys
//! resolve via `information_schema`. Inline row editing stays off because the
//! viewer's UPDATE builder double-quotes identifiers (MySQL treats `"…"` as
//! string literals unless ANSI_QUOTES is set); use the SQL tab instead.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use mysql_async::{Opts, OptsBuilder, Pool, Row, Value as MySqlValue, prelude::Queryable};
use tokio::time::timeout;

use crate::{
    config::MySqlParams,
    database::{
        Value,
        browser::Browser,
        connection::{Connection, DbCapabilities, QueryExecutor},
        error::{DbError, DbResult},
        language::QueryLanguage,
        value::Column,
    },
};

mod browser;
mod executor;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Upper bound of rows streamed into memory for arbitrary SQL queries.
const MAX_QUERY_ROWS: usize = 2000;

pub struct MySqlConnection {
    pool: Pool,
    db: String,
    /// "MySQL" or "MariaDB", detected from the server version handshake.
    driver: &'static str,
    alive: Arc<AtomicBool>,
}

pub fn map_mysql_error(e: mysql_async::Error) -> DbError {
    match &e {
        mysql_async::Error::Server(s) => {
            let msg = s.message.clone();
            let lowered = msg.to_lowercase();
            if lowered.contains("access denied")
                || lowered.contains("authentication")
                || (s.code == 1045)
            // ER_ACCESS_DENIED_ERROR
            {
                return DbError::Auth(format!("ERROR {} ({}): {msg}", s.code, s.state));
            }
            DbError::Query {
                message: msg,
                position: None,
                code: Some(s.code.to_string()),
                detail: None,
                hint: None,
            }
        }
        mysql_async::Error::Io(_) | mysql_async::Error::Driver(_) => {
            DbError::Connection(e.to_string())
        }
        other => DbError::Internal(other.to_string()),
    }
}

impl MySqlConnection {
    pub async fn connect(params: &MySqlParams) -> DbResult<Box<dyn Connection>> {
        let builder = OptsBuilder::default()
            .ip_or_hostname(params.host.clone())
            .tcp_port(params.port)
            .user(if params.username.is_empty() {
                None
            } else {
                Some(params.username.clone())
            })
            .pass(if params.password.is_empty() {
                None
            } else {
                Some(params.password.clone())
            })
            .db_name(Some(params.db.clone()));
        let opts: Opts = builder.into();
        let pool = Pool::new(opts);
        let alive = Arc::new(AtomicBool::new(true));

        // Fail fast on unreachable server / bad credentials; also probe the
        // server version so we can label MariaDB connections.
        let driver: &'static str = match timeout(CONNECT_TIMEOUT, pool.get_conn()).await {
            Ok(Ok(mut conn)) => {
                let version: String = conn
                    .query_first("SELECT VERSION()")
                    .await
                    .map_err(map_mysql_error)?
                    .unwrap_or_default();
                if version.to_lowercase().contains("mariadb") {
                    "MariaDB"
                } else {
                    "MySQL"
                }
            }
            Ok(Err(e)) => {
                let db_err = map_mysql_error(e);
                alive.store(false, Ordering::Relaxed);
                return Err(db_err);
            }
            Err(_) => {
                alive.store(false, Ordering::Relaxed);
                return Err(DbError::Connection("connection timed out after 10s".into()));
            }
        };

        Ok(Box::new(Self {
            pool,
            db: params.db.clone(),
            driver,
            alive,
        }))
    }
}

impl Connection for MySqlConnection {
    fn driver_name(&self) -> &'static str {
        self.driver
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
            sql_dialect: Some(crate::database::sqlgen::SqlDialect::Mysql),
        }
    }

    fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    fn executor(&self) -> Option<Box<dyn QueryExecutor>> {
        Some(Box::new(executor::MySqlExecutor {
            pool: self.pool.clone(),
            alive: Arc::clone(&self.alive),
        }))
    }

    fn browser(&self) -> Option<Box<dyn Browser>> {
        Some(Box::new(browser::MySqlBrowser {
            pool: self.pool.clone(),
            db: self.db.clone(),
        }))
    }
}

/// Decode one wire value using the column type name for BLOB heuristics.
///
/// The text protocol delivers *every* cell as raw `Bytes` (see
/// `Value::deserialize_text` in mysql_common — typed conversion is the
/// client's job), so numeric and JSON columns are typed here by inspecting
/// `col_type`, not the `MySqlValue` variant.
///
/// `binary` marks genuine binary columns (see [`is_binary_wire`]); the wire
/// type name alone is not enough — MySQL reports `information_schema` text
/// columns (e.g. `COLUMN_TYPE`) as BLOBs too.
fn decode_mysql_value(value: &MySqlValue, col_type: &str, binary: bool) -> Value {
    match value {
        MySqlValue::NULL => Value::Null,
        MySqlValue::Bytes(bytes) => {
            if binary {
                Value::Binary(bytes.clone())
            } else {
                match std::str::from_utf8(bytes) {
                    Ok(s) => parse_typed_text(s, col_type),
                    Err(_) => Value::Binary(bytes.clone()),
                }
            }
        }
        MySqlValue::Int(i) => Value::Integer(*i),
        MySqlValue::UInt(u) => Value::Integer(i64::try_from(*u).unwrap_or(i64::MAX)),
        MySqlValue::Float(f) => Value::Float(*f as f64),
        MySqlValue::Double(d) => Value::Float(*d),
        MySqlValue::Date(y, mo, d, hh, mm, ss, micro) => {
            let date = format!("{y:04}-{mo:02}-{d:02}");
            if *hh == 0 && *mm == 0 && *ss == 0 && *micro == 0 {
                Value::Date(date)
            } else {
                let mut text = format!("{date} {hh:02}:{mm:02}:{ss:02}");
                if *micro != 0 {
                    text.push_str(&format!(".{micro:06}"));
                }
                Value::DateTime(text)
            }
        }
        MySqlValue::Time(neg, days, hh, mm, ss, micro) => {
            let mut core = format!("{hh:02}:{mm:02}:{ss:02}");
            if *micro != 0 {
                core.push_str(&format!(".{micro:06}"));
            }
            let text = if *days > 0 {
                format!("{days} day{} {core}", if *days == 1 { "" } else { "s" })
            } else {
                core
            };
            Value::Time(if *neg { format!("-{text}") } else { text })
        }
    }
}

/// Type a raw text-protocol string according to the column type name
/// (`type_label` output, already lowercased). Exact matches only, so e.g.
/// `point` (geometry) never gets caught by an integer check.
fn parse_typed_text(s: &str, col_type: &str) -> Value {
    match col_type {
        // Wire names from `type_label` (MySQL sends MYSQL_TYPE_LONG for INT,
        // MYSQL_TYPE_TINY for TINYINT, …) plus the friendly SQL aliases.
        "tiny" | "short" | "int24" | "long" | "longlong" | "year" | "bool" | "boolean"
        | "tinyint" | "smallint" | "mediumint" | "int" | "integer" | "bigint" | "serial" => {
            if let Ok(i) = s.parse::<i64>() {
                return Value::Integer(i);
            }
            // Unsigned columns can exceed i64::MAX; clamp rather than degrade
            // to a string.
            if let Ok(u) = s.parse::<u64>() {
                return Value::Integer(u.min(i64::MAX as u64) as i64);
            }
            Value::String(s.to_string())
        }
        "float" | "double" | "real" => s
            .parse::<f64>()
            .map(Value::Float)
            .unwrap_or_else(|_| Value::String(s.to_string())),
        // `newdecimal` is the wire name for DECIMAL; keep the exact text so
        // no precision is lost (matches how the Mongo adapter renders
        // Decimal128).
        _ if col_type.contains("decimal") || col_type.contains("numeric") => {
            Value::Decimal(s.to_string())
        }
        "json" => Value::Json(s.to_string()),
        _ => Value::String(s.to_string()),
    }
}

/// Escape a string for interpolation into a MySQL single-quoted literal
/// (text protocol, default sql_mode). Covers the standard backslash escapes
/// plus `\x1A` (Ctrl-Z, the EOF marker).
fn escape_mysql_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\0"),
            '\u{1a}' => out.push_str("\\Z"),
            other => out.push(other),
        }
    }
    out
}

/// Single-quoted, escaped SQL string literal.
pub(super) fn sql_str(s: &str) -> String {
    format!("'{}'", escape_mysql_str(s))
}

/// Turn `MYSQL_TYPE_VARCHAR`-style debug names into friendlier SQL type labels.
fn type_label(ty: mysql_common::constants::ColumnType) -> String {
    let raw = format!("{ty:?}");
    let raw = raw.strip_prefix("MYSQL_TYPE_").unwrap_or(&raw);
    raw.to_lowercase()
}

/// Replace `?` placeholders (left to right, outside quoted sections) with
/// escaped literals. `mysql_async`'s text protocol takes plain SQL strings,
/// so this is our mini parameter binder — enough for the fixed queries in
/// the browser.
pub(super) fn bind_params(sql: &str, params: &[&str]) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut chars = sql.char_indices().peekable();
    let mut param = params.iter();
    while let Some((_, c)) = chars.next() {
        match c {
            '?' => match param.next() {
                Some(p) => out.push_str(&sql_str(p)),
                None => out.push('?'),
            },
            '\'' | '"' => {
                out.push(c);
                while let Some((_, q)) = chars.next() {
                    out.push(q);
                    if q == '\\' {
                        if let Some((_, e)) = chars.next() {
                            out.push(e);
                        }
                    } else if q == c {
                        // Doubled quote stays inside; single quote closes it.
                        if let Some(&(_, next)) = chars.peek() {
                            if next == c {
                                out.push(next);
                                chars.next();
                                continue;
                            }
                        }
                        break;
                    }
                }
            }
            '`' => {
                out.push(c);
                while let Some((_, q)) = chars.next() {
                    out.push(q);
                    if q == '`' {
                        if let Some(&(_, next)) = chars.peek() {
                            if next == '`' {
                                out.push(next);
                                chars.next();
                            }
                            continue;
                        }
                        break;
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// Shared helper: run a read query and collect up to `max_rows` rows.
/// Any `?` in `sql` is bound, in order, to the strings in `params`.
async fn run_read_limited(
    conn: &mut mysql_async::Conn,
    sql: &str,
    params: &[&str],
    max_rows: usize,
) -> DbResult<(Vec<Column>, Vec<Vec<Value>>, bool)> {
    let bound = bind_params(sql, params);
    let mut result = conn.query_iter(&bound).await.map_err(map_mysql_error)?;
    let columns: Vec<Column> = result
        .columns_ref()
        .iter()
        .map(|c| Column {
            name: String::from_utf8_lossy(c.name_ref()).to_string(),
            data_type: type_label(c.column_type()),
        })
        .collect();
    let types: Vec<String> = columns.iter().map(|c| c.data_type.clone()).collect();
    let binary_flags: Vec<bool> = result
        .columns_ref()
        .iter()
        .map(|c| is_binary_wire(&type_label(c.column_type()), c.character_set()))
        .collect();

    let mut rows = Vec::new();
    let mut has_more = false;
    loop {
        let row = match result.next().await {
            Ok(Some(row)) => row,
            Ok(None) => break,
            Err(e) => return Err(map_mysql_error(e)),
        };
        if rows.len() >= max_rows {
            has_more = true;
            break;
        }
        rows.push(decode_row(&row, &types, &binary_flags));
    }
    result.drop_result().await.map_err(map_mysql_error)?;
    Ok((columns, rows, has_more))
}

/// `run_read_limited` capped at the global read limit.
async fn run_read(
    conn: &mut mysql_async::Conn,
    sql: &str,
    params: &[&str],
) -> DbResult<(Vec<Column>, Vec<Vec<Value>>, bool)> {
    run_read_limited(conn, sql, params, MAX_QUERY_ROWS).await
}

fn decode_row(row: &Row, types: &[String], binary_flags: &[bool]) -> Vec<Value> {
    (0..row.len())
        .map(|i| {
            let v = row.as_ref(i).cloned().unwrap_or(MySqlValue::NULL);
            let ty = types.get(i).map(String::as_str).unwrap_or("");
            let binary = binary_flags.get(i).copied().unwrap_or(false);
            decode_mysql_value(&v, ty, binary)
        })
        .collect()
}

/// A wire column is genuine binary data only when its type is blob/binary
/// *and* the charset is `binary` (id 63). MySQL reports text columns from
/// `information_schema` (e.g. `COLUMN_TYPE`) as BLOBs but with a utf8
/// charset — those must decode as text, not `<binary N bytes>`.
fn is_binary_wire(col_type: &str, charset: u16) -> bool {
    const BINARY_CHARSET_ID: u16 = 63;
    (col_type.contains("blob") || col_type.contains("binary")) && charset == BINARY_CHARSET_ID
}

/// First significant word of the statement (uppercased), skipping leading
/// whitespace and comments (`--`, `#`, `/* */`).
fn first_word(sql: &str) -> Option<String> {
    let mut rest = sql;
    loop {
        rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix("--").or_else(|| rest.strip_prefix('#')) {
            // Line comment — skip to the end of the line.
            rest = match r.find('\n') {
                Some(i) => &r[i + 1..],
                None => "",
            };
        } else if let Some(r) = rest.strip_prefix("/*") {
            // Block comment — skip to the closing marker.
            rest = match r.find("*/") {
                Some(i) => &r[i + 2..],
                None => "",
            };
        } else {
            return rest.split_whitespace().next().map(str::to_ascii_uppercase);
        }
    }
}

/// Classify a statement's leading keyword for summary messages.
pub(super) fn first_keyword(sql: &str) -> Option<&'static str> {
    Some(match first_word(sql)?.as_str() {
        "INSERT" => "INSERT",
        "UPDATE" => "UPDATE",
        "DELETE" => "DELETE",
        "REPLACE" => "REPLACE",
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
        _ => "OK",
    })
}

/// True when the statement produces a result set (grid) instead of an
/// affected-rows acknowledgement.
fn is_read_sql(sql: &str) -> bool {
    match first_word(sql) {
        Some(first) => matches!(
            first.as_str(),
            "SELECT" | "WITH" | "SHOW" | "DESC" | "DESCRIBE" | "EXPLAIN" | "VALUES" | "TABLE"
        ),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_detection() {
        assert!(is_read_sql("SELECT 1"));
        assert!(is_read_sql("  show tables"));
        assert!(is_read_sql(
            "-- comment\nWITH x AS (SELECT 1) SELECT * FROM x"
        ));
        assert!(!is_read_sql("INSERT INTO t VALUES (1)"));
        assert!(!is_read_sql("UPDATE t SET a = 1"));
        assert!(!is_read_sql("BEGIN"));
    }

    #[test]
    fn decodes_common_wire_values() {
        assert_eq!(
            decode_mysql_value(&MySqlValue::NULL, "", false),
            Value::Null
        );
        assert_eq!(
            decode_mysql_value(&MySqlValue::Int(-5), "", false),
            Value::Integer(-5)
        );
        assert_eq!(
            decode_mysql_value(&MySqlValue::Bytes(b"hi".to_vec()), "varchar", false),
            Value::String("hi".into())
        );
        assert!(matches!(
            decode_mysql_value(&MySqlValue::Bytes(vec![0xFF, 0xFE]), "blob", true),
            Value::Binary(_)
        ));
        // information_schema text columns arrive as wire BLOBs with a utf8
        // charset (binary=false) — they must decode as text.
        assert_eq!(
            decode_mysql_value(&MySqlValue::Bytes(b"int".to_vec()), "blob", false),
            Value::String("int".into())
        );
        // Text-protocol values always arrive as Bytes; typing comes from the
        // column type name.
        assert_eq!(
            decode_mysql_value(&MySqlValue::Bytes(b"40".to_vec()), "int", false),
            Value::Integer(40)
        );
        assert_eq!(
            decode_mysql_value(&MySqlValue::Bytes(b"-7".to_vec()), "tinyint", false),
            Value::Integer(-7)
        );
        // Wire names the server actually sends: INT is MYSQL_TYPE_LONG etc.
        assert_eq!(
            decode_mysql_value(&MySqlValue::Bytes(b"40".to_vec()), "long", false),
            Value::Integer(40)
        );
        assert_eq!(
            // u64::MAX — beyond i64, must clamp instead of failing.
            decode_mysql_value(
                &MySqlValue::Bytes(b"18446744073709551615".to_vec()),
                "longlong",
                false,
            ),
            Value::Integer(i64::MAX)
        );
        assert_eq!(
            decode_mysql_value(&MySqlValue::Bytes(b"1.5".to_vec()), "double", false),
            Value::Float(1.5)
        );
        assert_eq!(
            decode_mysql_value(&MySqlValue::Bytes(b"40.50".to_vec()), "newdecimal", false),
            Value::Decimal("40.50".into())
        );
        assert_eq!(
            decode_mysql_value(&MySqlValue::Bytes(b"{\"a\":1}".to_vec()), "json", false,),
            Value::Json("{\"a\":1}".into())
        );
        // Geometry types must not be mistaken for integers.
        assert_eq!(
            decode_mysql_value(&MySqlValue::Bytes(b"POINT(1 2)".to_vec()), "point", false,),
            Value::String("POINT(1 2)".into())
        );
        // Non-UTF8 bytes stay binary even for int columns (corrupt wire data).
        assert!(matches!(
            decode_mysql_value(&MySqlValue::Bytes(vec![0xFF]), "int", false),
            Value::Binary(_)
        ));
        assert_eq!(
            decode_mysql_value(&MySqlValue::Date(2026, 12, 21, 0, 0, 0, 0), "date", false,),
            Value::Date("2026-12-21".into())
        );
        assert_eq!(
            decode_mysql_value(&MySqlValue::Time(false, 1, 2, 3, 4, 0), "time", false,),
            Value::Time("1 day 02:03:04".into())
        );
        assert_eq!(
            decode_mysql_value(&MySqlValue::Time(true, 0, 12, 30, 0, 0), "time", false,),
            Value::Time("-12:30:00".into())
        );
    }

    #[test]
    fn escapes_and_binds_params() {
        assert_eq!(sql_str("it's"), "'it\\'s'");
        assert_eq!(bind_params("SELECT ? , ?", &["a'b"]), "SELECT 'a\\'b' , ?");
        // `?` inside quoted sections is left alone.
        assert_eq!(
            bind_params("WHERE name = 'a?b' AND id = ?", &["7"]),
            "WHERE name = 'a?b' AND id = '7'"
        );
    }
}

#[cfg(test)]
mod smoke_tests {
    use super::*;
    use crate::config::MySqlParams;
    use crate::database::ResultView;

    fn params() -> MySqlParams {
        MySqlParams {
            host: std::env::var("MOEDB_MYSQL_HOST").unwrap_or_else(|_| "localhost".into()),
            port: std::env::var("MOEDB_MYSQL_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(3306),
            db: "moedbsmoke".into(),
            username: std::env::var("MOEDB_MYSQL_USER").unwrap_or_else(|_| "root".into()),
            password: std::env::var("MOEDB_MYSQL_PASSWORD").unwrap_or_default(),
        }
    }

    #[tokio::test]
    #[ignore]
    // Needs a live MySQL/MariaDB:
    //   docker run -p 3306:3306 -e MYSQL_ROOT_PASSWORD=secret -e MYSQL_DATABASE=moedbsmoke mysql:8
    // then: MOEDB_MYSQL_PASSWORD=secret cargo test -- --ignored mysql
    async fn create_write_read_roundtrip() {
        let conn = MySqlConnection::connect(&params()).await.expect("connect");

        let mut exec = conn.executor().expect("executor");
        exec.query("DROP TABLE IF EXISTS smoke")
            .await
            .expect("cleanup");
        exec.query("CREATE TABLE smoke (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(64) NOT NULL, age INT)")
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
    }

    #[tokio::test]
    #[ignore]
    // Inline-edit flow probe: browser.preview must carry the primary key so
    // `pk_conditions_for_selected_row` can build the WHERE clause.
    // Run like: MOEDB_MYSQL_PASSWORD=secret cargo test -- --ignored preview_reports
    async fn preview_reports_primary_keys() {
        let conn = MySqlConnection::connect(&params()).await.expect("connect");
        let mut exec = conn.executor().expect("executor");
        exec.query("DROP TABLE IF EXISTS smoke_pk")
            .await
            .expect("cleanup");
        exec.query("CREATE TABLE smoke_pk (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(64))")
            .await
            .expect("create");
        exec.query("INSERT INTO smoke_pk (name) VALUES ('alice')")
            .await
            .expect("insert");

        // Sibling table with a DIFFERENT pk name: multi-table databases are
        // exactly where the old table_constraints join leaked other tables'
        // PK columns (all named 'PRIMARY') and broke the inline-edit gate.
        exec.query("DROP TABLE IF EXISTS smoke_pk_other")
            .await
            .expect("cleanup");
        exec.query("CREATE TABLE smoke_pk_other (user_id INT PRIMARY KEY, note VARCHAR(64))")
            .await
            .expect("create");

        let mut browser = conn.browser().expect("browser");
        let opts = crate::database::browser::PreviewOptions {
            limit: 50,
            ..Default::default()
        };
        let res = browser
            .preview(&["smoke_pk".into()], &opts)
            .await
            .expect("preview");
        assert_eq!(res.primary_keys, vec!["id".to_string()]);
        assert_eq!(res.columns.len(), 2);
        assert_eq!(res.rows.len(), 1);
        // The pk column must be findable by name for the WHERE builder.
        assert!(res.columns.iter().any(|c| c.name == "id"));

        exec.query("DROP TABLE smoke_pk_other").await.expect("drop");
        exec.query("DROP TABLE smoke_pk").await.expect("drop");
    }
}
