//! Redis adapter.
//!
//! Proves the agnostic design: no SQL parser, no SQL safety guard, no
//! transaction model — just a RESP command console. The browser is a
//! `SCAN`-based key tree (capped at [`MAX_BROWSER_KEYS`]) with per-type
//! value previews (`string`/`list`/`set`/`zset`/`hash`/`stream`), per-key
//! describe (type/TTL/encoding/length) and cached sample queries.
//! Capabilities report `cancel: false` / `explain_analyze: false` so the
//! UI never promises F6/F7 for Redis.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use std::collections::HashMap;

use async_trait::async_trait;
use redis::aio::MultiplexedConnection;
use tokio::sync::Mutex;
use tokio::time::timeout;

use crate::{
    config::RedisParams,
    database::{
        Node, NodeKind, QueryResult, ResultView, Value,
        browser::{Browser, PreviewOptions},
        connection::{Connection, QueryExecutor},
        error::{DbError, DbResult},
        language::QueryLanguage,
        value::Column,
    },
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const QUERY_TIMEOUT: Duration = Duration::from_secs(30);

/// Percent-encode a password for safe embedding in a `redis://` URL
/// (unreserved characters per RFC 3986 stay as-is).
fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Shell-like tokenizer for single-line commands: `"..."` and `'...'` groups,
/// backslash escapes, whitespace splits.
fn tokenize(input: &str) -> DbResult<Vec<String>> {
    let chars: Vec<char> = input.chars().collect();
    let mut args: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut had = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        if c.is_whitespace() {
            if had {
                args.push(std::mem::take(&mut cur));
                had = false;
            }
        } else if c == '"' {
            had = true;
            while i < chars.len() {
                let c2 = chars[i];
                i += 1;
                if c2 == '"' {
                    break;
                } else if c2 == '\\' && i < chars.len() {
                    cur.push(chars[i]);
                    i += 1;
                } else {
                    cur.push(c2);
                }
            }
        } else if c == '\'' {
            had = true;
            while i < chars.len() {
                let c2 = chars[i];
                i += 1;
                if c2 == '\'' {
                    break;
                }
                cur.push(c2);
            }
        } else if c == '\\' {
            had = true;
            if i < chars.len() {
                cur.push(chars[i]);
                i += 1;
            } else {
                cur.push('\\');
            }
        } else {
            cur.push(c);
            had = true;
        }
    }
    if had {
        args.push(cur);
    }
    if args.is_empty() {
        return Err(DbError::Internal("empty command".into()));
    }
    Ok(args)
}

fn is_connection_error(e: &redis::RedisError) -> bool {
    e.is_io_error()
}

fn map_redis_error(e: redis::RedisError) -> DbError {
    let message = e.to_string();
    let lowered = message.to_lowercase();
    if lowered.contains("noauth")
        || lowered.contains("wrongpass")
        || lowered.contains("incorrect password")
        || lowered.contains("unauthenticated")
    {
        return DbError::Auth(message);
    }
    DbError::Query {
        message,
        position: None,
        code: None,
        detail: None,
        hint: None,
    }
}

fn bulk_to_value(bytes: Vec<u8>) -> Value {
    match String::from_utf8(bytes) {
        Ok(s) => Value::String(s),
        Err(e) => Value::Binary(e.into_bytes()),
    }
}

/// Convert one `redis::Value` into our display `Value` (nested contexts).
fn scalar_value(value: redis::Value) -> Value {
    match value {
        redis::Value::Nil => Value::Null,
        redis::Value::Okay => Value::String("OK".into()),
        redis::Value::SimpleString(s) => Value::String(s),
        redis::Value::BulkString(b) => bulk_to_value(b),
        redis::Value::Int(i) => Value::Integer(i),
        redis::Value::Double(f) => Value::Float(f),
        redis::Value::Array(items) => Value::Array(items.into_iter().map(scalar_value).collect()),
        redis::Value::Set(items) => Value::Array(items.into_iter().map(scalar_value).collect()),
        redis::Value::Map(pairs) => Value::Array(
            pairs
                .into_iter()
                .map(|(k, v)| Value::Array(vec![Value::String(key_to_string(k)), scalar_value(v)]))
                .collect(),
        ),
        redis::Value::Attribute { data, .. } => scalar_value(*data),
        other => Value::String(format!("{other:?}")),
    }
}

fn key_to_string(key: redis::Value) -> String {
    match key {
        redis::Value::BulkString(b) => String::from_utf8_lossy(&b).into_owned(),
        redis::Value::SimpleString(s) => s,
        redis::Value::Int(i) => i.to_string(),
        redis::Value::Double(f) => f.to_string(),
        other => format!("{other:?}"),
    }
}

/// Convert a command reply into a view the UI can render.
fn render_value(value: redis::Value) -> ResultView {
    match value {
        redis::Value::Map(pairs) => ResultView::Map(
            pairs
                .into_iter()
                .map(|(k, v)| (key_to_string(k), scalar_value(v)))
                .collect(),
        ),
        redis::Value::Array(items) => {
            ResultView::List(items.into_iter().map(scalar_value).collect())
        }
        redis::Value::Set(items) => ResultView::List(items.into_iter().map(scalar_value).collect()),
        other => ResultView::Scalar(scalar_value(other)),
    }
}

pub struct RedisConnection {
    #[allow(dead_code)]
    client: redis::Client,
    conn: Arc<Mutex<MultiplexedConnection>>,
    /// Flipped to `false` when a command fails with a socket-level error.
    alive: Arc<AtomicBool>,
    db: u16,
}

impl RedisConnection {
    pub async fn connect(params: &RedisParams) -> DbResult<Box<dyn Connection>> {
        let auth = if params.password.is_empty() {
            String::new()
        } else {
            format!(":{}@", percent_encode(&params.password))
        };
        let url = format!(
            "redis://{auth}{}:{}/{}",
            params.host, params.port, params.db
        );
        let client = redis::Client::open(url)
            .map_err(|e| DbError::Connection(format!("invalid Redis URL: {e}")))?;
        let conn = timeout(CONNECT_TIMEOUT, client.get_multiplexed_async_connection())
            .await
            .map_err(|_| DbError::Connection("connection timed out after 10s".into()))?
            .map_err(|e| DbError::Connection(e.to_string()))?;

        let conn = Arc::new(Mutex::new(conn));
        let alive = Arc::new(AtomicBool::new(true));

        // Fail fast on bad auth / unreachable server.
        {
            let mut guard = conn.lock().await;
            let ping = timeout(
                CONNECT_TIMEOUT,
                redis::cmd("PING").query_async::<String>(&mut *guard),
            )
            .await
            .map_err(|_| DbError::Connection("connection timed out after 10s".into()))?
            .map_err(|e| {
                let db_err = map_redis_error(e);
                alive.store(false, Ordering::Relaxed);
                db_err
            })?;
            let _ = ping;
        }

        Ok(Box::new(Self {
            client,
            conn,
            alive,
            db: params.db,
        }))
    }
}

impl Connection for RedisConnection {
    fn driver_name(&self) -> &'static str {
        "Redis"
    }

    fn language(&self) -> QueryLanguage {
        QueryLanguage::RedisCli
    }

    fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    fn executor(&self) -> Option<Box<dyn QueryExecutor>> {
        Some(Box::new(RedisExecutor {
            conn: Arc::clone(&self.conn),
            alive: Arc::clone(&self.alive),
        }))
    }

    fn browser(&self) -> Option<Box<dyn Browser>> {
        Some(Box::new(RedisBrowser {
            conn: Arc::clone(&self.conn),
            db: self.db,
            types: HashMap::new(),
        }))
    }
}

pub struct RedisExecutor {
    conn: Arc<Mutex<MultiplexedConnection>>,
    alive: Arc<AtomicBool>,
}

#[async_trait]
impl QueryExecutor for RedisExecutor {
    /// Run one RESP command typed in the editor (single command per run).
    async fn query(&mut self, input: &str) -> DbResult<ResultView> {
        let args = tokenize(input.trim())?;
        let (name, rest) = args.split_first().expect("tokenize never returns empty");
        let mut cmd = redis::cmd(name);
        for arg in rest {
            cmd.arg(arg);
        }

        let mut guard = self.conn.lock().await;
        match timeout(QUERY_TIMEOUT, cmd.query_async(&mut *guard)).await {
            Err(_) => Err(DbError::Query {
                message: format!("command timed out after {}s", QUERY_TIMEOUT.as_secs()),
                position: None,
                code: None,
                detail: None,
                hint: None,
            }),
            Ok(Err(e)) => {
                if is_connection_error(&e) {
                    self.alive.store(false, Ordering::Relaxed);
                }
                Err(map_redis_error(e))
            }
            Ok(Ok(value)) => Ok(render_value(value)),
        }
    }
}

/// Stub browser: the SCAN-based key tree and per-type value viewer are a
/// later milestone. `describe` reports live server stats as a sanity check.
/// Upper bound on keys loaded into the explorer in one pass.
const MAX_BROWSER_KEYS: usize = 500;

fn timeout_error() -> DbError {
    DbError::Query {
        message: format!("command timed out after {}s", QUERY_TIMEOUT.as_secs()),
        position: None,
        code: None,
        detail: None,
        hint: None,
    }
}

async fn query_cmd(
    conn: &mut MultiplexedConnection,
    cmd: &mut redis::Cmd,
) -> DbResult<redis::Value> {
    timeout(QUERY_TIMEOUT, cmd.query_async(conn))
        .await
        .map_err(|_| timeout_error())?
        .map_err(map_redis_error)
}

/// `TYPE` replies with a simple string (per the Redis protocol spec) while
/// SCAN payloads and most value replies use bulk strings; accept both.
fn value_to_text(value: &redis::Value) -> Option<String> {
    match value {
        redis::Value::BulkString(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        redis::Value::SimpleString(s) => Some(s.clone()),
        redis::Value::Int(i) => Some(i.to_string()),
        _ => None,
    }
}

async fn key_type(guard: &mut MultiplexedConnection, key: &str) -> DbResult<String> {
    let value = query_cmd(guard, redis::cmd("TYPE").arg(key)).await?;
    Ok(value_to_text(&value).unwrap_or_else(|| "unknown".to_string()))
}

/// SCAN-family replies are `[cursor, [item, ...]]`.
fn parse_scan_reply(reply: &redis::Value) -> DbResult<(String, Vec<String>)> {
    fn invalid() -> DbError {
        DbError::Query {
            message: "unexpected SCAN reply from Redis".to_string(),
            position: None,
            code: None,
            detail: None,
            hint: None,
        }
    }
    let items = match reply {
        redis::Value::Array(items) if items.len() == 2 => items,
        _ => return Err(invalid()),
    };
    let cursor = value_to_text(&items[0]).ok_or_else(invalid)?;
    let keys = match &items[1] {
        redis::Value::Array(list) => list
            .iter()
            .map(|item| value_to_text(item).unwrap_or_default())
            .collect(),
        _ => return Err(invalid()),
    };
    Ok((cursor, keys))
}

fn preview_columns(pairs: &[(&str, &str)]) -> Vec<Column> {
    pairs
        .iter()
        .map(|(name, data_type)| Column {
            name: (*name).to_string(),
            data_type: (*data_type).to_string(),
        })
        .collect()
}

fn preview_grid(rows: Vec<Vec<Value>>, columns: Vec<Column>, has_more: bool) -> QueryResult {
    QueryResult {
        columns,
        rows,
        affected_rows: 0,
        has_more,
        primary_keys: Vec::new(),
        foreign_keys: Vec::new(),
    }
}

pub struct RedisBrowser {
    conn: Arc<Mutex<MultiplexedConnection>>,
    db: u16,
    /// Last known type per key (badges + type-aware sample queries).
    types: HashMap<String, String>,
}

impl RedisBrowser {
    async fn preview_string(
        guard: &mut MultiplexedConnection,
        key: &str,
        _limit: usize,
    ) -> DbResult<QueryResult> {
        let value = query_cmd(guard, redis::cmd("GET").arg(key)).await?;
        let rows = match value {
            redis::Value::BulkString(bytes) => vec![vec![bulk_to_value(bytes)]],
            _ => vec![vec![Value::Null]],
        };
        Ok(preview_grid(
            rows,
            preview_columns(&[("value", "string")]),
            false,
        ))
    }

    async fn preview_list(
        guard: &mut MultiplexedConnection,
        key: &str,
        limit: usize,
    ) -> DbResult<QueryResult> {
        // LRANGE stop is inclusive: fetch limit + 1 items to detect overflow.
        let reply = query_cmd(
            guard,
            redis::cmd("LRANGE").arg(key).arg(0).arg(limit as i64),
        )
        .await?;
        let items = match reply {
            redis::Value::Array(list) => list,
            _ => Vec::new(),
        };
        let has_more = items.len() > limit;
        let rows = items
            .into_iter()
            .take(limit)
            .enumerate()
            .map(|(i, item)| vec![Value::Integer(i as i64), scalar_value(item)])
            .collect();
        Ok(preview_grid(
            rows,
            preview_columns(&[("index", "integer"), ("value", "string")]),
            has_more,
        ))
    }

    async fn preview_set(
        guard: &mut MultiplexedConnection,
        key: &str,
        limit: usize,
    ) -> DbResult<QueryResult> {
        let mut members: Vec<String> = Vec::new();
        let mut cursor = "0".to_string();
        loop {
            let reply = query_cmd(
                guard,
                redis::cmd("SSCAN")
                    .arg(key)
                    .arg(cursor.as_str())
                    .arg("COUNT")
                    .arg((limit + 1) as i64),
            )
            .await?;
            let (next, batch) = parse_scan_reply(&reply)?;
            cursor = next;
            members.extend(batch);
            if cursor == "0" || members.len() > limit {
                break;
            }
        }
        let has_more = members.len() > limit || cursor != "0";
        let rows = members
            .into_iter()
            .take(limit)
            .map(|member| vec![Value::String(member)])
            .collect();
        Ok(preview_grid(
            rows,
            preview_columns(&[("member", "string")]),
            has_more,
        ))
    }

    async fn preview_zset(
        guard: &mut MultiplexedConnection,
        key: &str,
        limit: usize,
    ) -> DbResult<QueryResult> {
        // WITHSCORES returns a flat [member, score, member, score, ...] array.
        let reply = query_cmd(
            guard,
            redis::cmd("ZRANGE")
                .arg(key)
                .arg(0)
                .arg(limit as i64)
                .arg("WITHSCORES"),
        )
        .await?;
        let flat = match reply {
            redis::Value::Array(list) => list,
            _ => Vec::new(),
        };
        let has_more = flat.len() > limit * 2;
        let mut members = flat.into_iter();
        let mut rows = Vec::new();
        while let Some(member) = members.next() {
            if rows.len() >= limit {
                break;
            }
            let score = members.next().map(scalar_value).unwrap_or(Value::Null);
            rows.push(vec![scalar_value(member), score]);
        }
        Ok(preview_grid(
            rows,
            preview_columns(&[("member", "string"), ("score", "string")]),
            has_more,
        ))
    }

    async fn preview_hash(
        guard: &mut MultiplexedConnection,
        key: &str,
        limit: usize,
    ) -> DbResult<QueryResult> {
        let mut fields: Vec<String> = Vec::new();
        let mut cursor = "0".to_string();
        loop {
            let reply = query_cmd(
                guard,
                redis::cmd("HSCAN")
                    .arg(key)
                    .arg(cursor.as_str())
                    .arg("COUNT")
                    .arg((limit + 1) as i64),
            )
            .await?;
            let (next, batch) = parse_scan_reply(&reply)?;
            cursor = next;
            fields.extend(batch);
            if cursor == "0" || fields.len() > 2 * limit {
                break;
            }
        }
        let has_more = fields.len() > 2 * limit || cursor != "0";
        let mut it = fields.into_iter();
        let mut rows = Vec::new();
        while let Some(field) = it.next() {
            if rows.len() >= limit {
                break;
            }
            let value = it.next().unwrap_or_default();
            rows.push(vec![Value::String(field), Value::String(value)]);
        }
        Ok(preview_grid(
            rows,
            preview_columns(&[("field", "string"), ("value", "string")]),
            has_more,
        ))
    }

    async fn preview_stream(
        guard: &mut MultiplexedConnection,
        key: &str,
        limit: usize,
    ) -> DbResult<QueryResult> {
        // XRANGE entries are [id, [field, value, field, value, ...]].
        let reply = query_cmd(
            guard,
            redis::cmd("XRANGE")
                .arg(key)
                .arg("-")
                .arg("+")
                .arg("COUNT")
                .arg((limit + 1) as i64),
        )
        .await?;
        let entries = match reply {
            redis::Value::Array(list) => list,
            _ => Vec::new(),
        };
        let has_more = entries.len() > limit;
        let mut rows = Vec::new();
        for entry in entries.into_iter().take(limit) {
            let pair = match entry {
                redis::Value::Array(pair) if pair.len() == 2 => pair,
                _ => continue,
            };
            let mut parts = pair.into_iter();
            let id = match parts.next() {
                Some(value) => scalar_value(value),
                None => continue,
            };
            let fields = match parts.next() {
                Some(redis::Value::Array(list)) => list,
                _ => continue,
            };
            let mut fields = fields.into_iter();
            while let (Some(field), Some(value)) = (fields.next(), fields.next()) {
                rows.push(vec![id.clone(), scalar_value(field), scalar_value(value)]);
            }
        }
        Ok(preview_grid(
            rows,
            preview_columns(&[("id", "string"), ("field", "string"), ("value", "string")]),
            has_more,
        ))
    }
}

#[async_trait]
impl Browser for RedisBrowser {
    async fn children(&mut self, path: &[String]) -> DbResult<Vec<Node>> {
        if !path.is_empty() {
            return Ok(Vec::new());
        }
        let mut guard = self.conn.lock().await;
        let mut keys: Vec<String> = Vec::new();
        let mut cursor = "0".to_string();
        loop {
            let reply = query_cmd(
                &mut guard,
                redis::cmd("SCAN")
                    .arg(cursor.as_str())
                    .arg("MATCH")
                    .arg("*")
                    .arg("COUNT")
                    .arg(100_i64),
            )
            .await?;
            let (next, batch) = parse_scan_reply(&reply)?;
            cursor = next;
            keys.extend(batch);
            if cursor == "0" || keys.len() >= MAX_BROWSER_KEYS {
                break;
            }
        }
        keys.truncate(MAX_BROWSER_KEYS);

        // One pipelined round-trip fetches every type: explorer badge + sample cache.
        let mut pipe = redis::pipe();
        for key in &keys {
            pipe.cmd("TYPE").arg(key.as_str());
        }
        let types: Vec<redis::Value> = if keys.is_empty() {
            Vec::new()
        } else {
            timeout(QUERY_TIMEOUT, pipe.query_async(&mut *guard))
                .await
                .map_err(|_| timeout_error())?
                .map_err(map_redis_error)?
        };

        let mut nodes = Vec::new();
        for (key, kind) in keys.into_iter().zip(types) {
            let kind = value_to_text(&kind).unwrap_or_else(|| "unknown".to_string());
            self.types.insert(key.clone(), kind.clone());
            nodes.push(Node {
                name: key,
                kind: NodeKind::Key,
                detail: Some(kind),
                has_children: false,
            });
        }
        Ok(nodes)
    }

    async fn preview(&mut self, path: &[String], opts: &PreviewOptions) -> DbResult<QueryResult> {
        if path.len() != 1 {
            return Err(DbError::Unsupported(
                "Redis preview expects a single key".into(),
            ));
        }
        let key = path[0].as_str();
        let limit = opts.limit.max(1);
        let mut guard = self.conn.lock().await;
        let kind = key_type(&mut guard, key).await?;
        self.types.insert(key.to_string(), kind.clone());
        match kind.as_str() {
            "none" => Err(DbError::Query {
                message: format!("key '{key}' not found (expired or deleted)"),
                position: None,
                code: None,
                detail: None,
                hint: None,
            }),
            "string" => Self::preview_string(&mut guard, key, limit).await,
            "list" => Self::preview_list(&mut guard, key, limit).await,
            "set" => Self::preview_set(&mut guard, key, limit).await,
            "zset" => Self::preview_zset(&mut guard, key, limit).await,
            "hash" => Self::preview_hash(&mut guard, key, limit).await,
            "stream" => Self::preview_stream(&mut guard, key, limit).await,
            other => Err(DbError::Unsupported(format!(
                "cannot preview Redis type '{other}'"
            ))),
        }
    }

    async fn describe(&mut self, path: &[String]) -> DbResult<ResultView> {
        let mut guard = self.conn.lock().await;
        let mut props: Vec<(String, Value)> = Vec::new();
        if path.is_empty() {
            let count = query_cmd(&mut guard, &mut redis::cmd("DBSIZE")).await?;
            let count = match count {
                redis::Value::Int(n) => n,
                _ => 0,
            };
            // CLIENT INFO reports the db this connection actually sits on,
            // which may differ from the configured one after a console SELECT.
            let info = query_cmd(&mut guard, redis::cmd("CLIENT").arg("INFO")).await?;
            let db = value_to_text(&info)
                .map(|text| {
                    text.split_whitespace()
                        .find_map(|tok| tok.strip_prefix("db="))
                        .and_then(|v| v.parse::<u16>().ok())
                        .unwrap_or(self.db)
                })
                .unwrap_or(self.db);
            props.push(("db".to_string(), Value::Integer(db as i64)));
            props.push(("keys".to_string(), Value::Integer(count)));
            props.push(("status".to_string(), Value::String("connected".into())));
            return Ok(ResultView::Map(props));
        }
        if path.len() != 1 {
            return Err(DbError::Unsupported(
                "Redis describe expects a single key".into(),
            ));
        }
        let key = path[0].as_str();
        let kind = key_type(&mut guard, key).await?;
        self.types.insert(key.to_string(), kind.clone());
        props.push(("type".to_string(), Value::String(kind.clone())));
        if kind == "none" {
            props.push(("exists".to_string(), Value::Integer(0)));
            return Ok(ResultView::Map(props));
        }
        let ttl = query_cmd(&mut guard, redis::cmd("TTL").arg(key)).await?;
        if let redis::Value::Int(secs) = ttl {
            props.push(("ttl_seconds".to_string(), Value::Integer(secs)));
        }
        let encoding = query_cmd(&mut guard, redis::cmd("OBJECT").arg("ENCODING").arg(key))
            .await
            .unwrap_or(redis::Value::Nil);
        let encoding = match encoding {
            redis::Value::BulkString(bytes) => String::from_utf8_lossy(&bytes).to_string(),
            redis::Value::SimpleString(s) => s,
            _ => "unknown".to_string(),
        };
        props.push(("encoding".to_string(), Value::String(encoding)));
        let len_cmd = match kind.as_str() {
            "string" => Some("STRLEN"),
            "list" => Some("LLEN"),
            "set" => Some("SCARD"),
            "zset" => Some("ZCARD"),
            "hash" => Some("HLEN"),
            "stream" => Some("XLEN"),
            _ => None,
        };
        if let Some(cmd) = len_cmd {
            let len = query_cmd(&mut guard, redis::cmd(cmd).arg(key)).await?;
            if let redis::Value::Int(n) = len {
                props.push(("length".to_string(), Value::Integer(n)));
            }
        }
        Ok(ResultView::Map(props))
    }

    fn sample_query(&self, path: &[String], _limit: usize) -> DbResult<String> {
        match path {
            [] => Ok("SCAN 0 MATCH * COUNT 100".to_string()),
            [key] => {
                // Quoted so keys with spaces survive the console tokenizer.
                let cmd = match self.types.get(key).map(String::as_str) {
                    Some("string") => format!("GET \"{key}\""),
                    Some("list") => format!("LRANGE \"{key}\" 0 25"),
                    Some("set") => format!("SMEMBERS \"{key}\""),
                    Some("zset") => format!("ZRANGE \"{key}\" 0 25 WITHSCORES"),
                    Some("hash") => format!("HGETALL \"{key}\""),
                    Some("stream") => format!("XRANGE \"{key}\" - +"),
                    _ => format!("TYPE \"{key}\""),
                };
                Ok(cmd)
            }
            _ => Err(DbError::Unsupported(
                "Redis sample expects a single key".into(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_simple() {
        let args = tokenize("SET key value").unwrap();
        assert_eq!(args, vec!["SET", "key", "value"]);
    }

    #[test]
    fn tokenize_quoted() {
        let args = tokenize(r#"GET "my key" 'single quoted'"#).unwrap();
        assert_eq!(args, vec!["GET", "my key", "single quoted"]);
    }

    #[test]
    fn tokenize_escapes() {
        let args = tokenize(r#"SET k he\"llo"#).unwrap();
        assert_eq!(args, vec!["SET", "k", "he\"llo"]);
    }

    #[test]
    fn tokenize_multiple_spaces() {
        let args = tokenize("  DEL   a  b   ").unwrap();
        assert_eq!(args, vec!["DEL", "a", "b"]);
    }

    #[test]
    fn tokenize_empty_errors() {
        assert!(tokenize("   ").is_err());
    }

    #[test]
    fn render_scalar_and_ok() {
        assert!(matches!(
            render_value(redis::Value::Okay),
            ResultView::Scalar(Value::String(s)) if s == "OK"
        ));
        assert!(matches!(
            render_value(redis::Value::Int(42)),
            ResultView::Scalar(Value::Integer(42))
        ));
        assert!(matches!(
            render_value(redis::Value::Nil),
            ResultView::Scalar(Value::Null)
        ));
    }

    #[test]
    fn render_array_and_map() {
        let list = render_value(redis::Value::Array(vec![
            redis::Value::Int(1),
            redis::Value::BulkString(b"x".to_vec()),
        ]));
        match list {
            ResultView::List(items) => {
                assert_eq!(items.len(), 2);
                assert!(matches!(items[0], Value::Integer(1)));
            }
            other => panic!("expected List, got {other:?}"),
        }

        let map = render_value(redis::Value::Map(vec![(
            redis::Value::BulkString(b"field".to_vec()),
            redis::Value::Int(7),
        )]));
        match map {
            ResultView::Map(pairs) => {
                assert_eq!(pairs.len(), 1);
                assert_eq!(pairs[0].0, "field");
            }
            other => panic!("expected Map, got {other:?}"),
        }
    }

    #[test]
    fn percent_encode_password() {
        assert_eq!(percent_encode("p@ss:w/rd"), "p%40ss%3Aw%2Frd");
        assert_eq!(percent_encode("plain"), "plain");
    }
    #[test]
    fn parse_scan_reply_extracts_cursor_and_keys() {
        let reply = redis::Value::Array(vec![
            redis::Value::BulkString(b"17".to_vec()),
            redis::Value::Array(vec![
                redis::Value::BulkString(b"user:1".to_vec()),
                redis::Value::BulkString(b"session:9".to_vec()),
            ]),
        ]);
        let (cursor, keys) = parse_scan_reply(&reply).unwrap();
        assert_eq!(cursor, "17");
        assert_eq!(keys, vec!["user:1".to_string(), "session:9".to_string()]);
    }

    #[test]
    fn parse_scan_reply_rejects_malformed() {
        let reply = redis::Value::BulkString(b"nope".to_vec());
        assert!(parse_scan_reply(&reply).is_err());
        let wrong_len = redis::Value::Array(vec![redis::Value::BulkString(b"0".to_vec())]);
        assert!(parse_scan_reply(&wrong_len).is_err());
    }

    #[test]
    fn value_to_text_accepts_simple_and_bulk_strings() {
        // TYPE replies as a simple string per the protocol spec.
        assert_eq!(
            value_to_text(&redis::Value::SimpleString("string".into())),
            Some("string".to_string())
        );
        assert_eq!(
            value_to_text(&redis::Value::BulkString(b"hash".to_vec())),
            Some("hash".to_string())
        );
        assert_eq!(
            value_to_text(&redis::Value::Int(17)),
            Some("17".to_string())
        );
        assert_eq!(value_to_text(&redis::Value::Nil), None);
    }

    #[test]
    fn parse_scan_reply_accepts_simple_string_cursor() {
        let reply = redis::Value::Array(vec![
            redis::Value::SimpleString("17".to_string()),
            redis::Value::Array(vec![redis::Value::BulkString(b"user:1".to_vec())]),
        ]);
        let (cursor, keys) = parse_scan_reply(&reply).unwrap();
        assert_eq!(cursor, "17");
        assert_eq!(keys, vec!["user:1".to_string()]);
    }

    /// End-to-end run against a live server. Defaults to redis:7 on
    /// 127.0.0.1:6379; override with `MOEDB_REDIS_HOST`/`MOEDB_REDIS_PORT`/…
    /// (this dev box maps it to 6473): `cargo test e2e -- --ignored`.
    #[tokio::test]
    #[ignore = "requires a live Redis"]
    async fn e2e_browser_typed_keys() {
        let params = RedisParams {
            host: std::env::var("MOEDB_REDIS_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
            port: std::env::var("MOEDB_REDIS_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(6379),
            db: 0,
            password: std::env::var("MOEDB_REDIS_PASSWORD").unwrap_or_default(),
        };
        let conn = RedisConnection::connect(&params).await.expect("live Redis");
        let mut browser = conn.browser().expect("browser");
        let nodes = browser.children(&[]).await.expect("children");
        assert!(!nodes.is_empty(), "expected seeded keys");
        for node in &nodes {
            assert_ne!(
                node.detail.as_deref(),
                Some("unknown"),
                "key '{}' came back untyped",
                node.name
            );
        }
        // Preview at least one key per well-known type.
        for kind in ["string", "hash", "list", "set", "zset", "stream"] {
            let Some(node) = nodes.iter().find(|n| n.detail.as_deref() == Some(kind)) else {
                continue;
            };
            let result = browser
                .preview(
                    std::slice::from_ref(&node.name),
                    &PreviewOptions {
                        limit: 5,
                        offset: 0,
                        filter: None,
                        order_by: None,
                    },
                )
                .await
                .unwrap_or_else(|e| panic!("preview {kind} ({}): {e}", node.name));
            assert!(!result.columns.is_empty(), "{kind} preview had no columns");
        }
    }
}
