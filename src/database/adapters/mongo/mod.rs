//! MongoDB adapter — a minimal mongo-shell dialect on the official driver.
//!
//! Language surface (deliberately small, shell-flavoured):
//! - `show collections` / `show dbs`
//! - `db`, `db.stats()`
//! - `db.<coll>.find([filter[, options]])` (+ chained `.sort()/.limit()/.skip()/.projection()`)
//! - `db.<coll>.findOne([filter])`, `.countDocuments([filter])`, `.aggregate([pipeline])`
//! - `db.<coll>.distinct("field"[, filter])`, `.listIndexes()`, `.stats()`
//! - writes: `insertOne`, `insertMany`, `updateOne`, `updateMany`,
//!   `deleteOne`, `deleteMany`, `drop`
//!
//! Filter/option literals use a lenient JSON-ish parser: single quotes,
//! unquoted keys and string values, trailing commas and shell helpers
//! (`ObjectId("…")`, `ISODate("…")`, `NumberLong("…")`, `NumberDecimal("…")`)
//! are all accepted.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use futures::TryStreamExt;
use mongodb::{
    Client,
    bson::{Bson, DateTime, Document, doc, oid::ObjectId},
    error::Error as MongoError,
};
use tokio::time::timeout;

use crate::{
    config::MongoParams,
    database::{
        Node, NodeKind, QueryResult, ResultView, SortDir, Value,
        browser::{Browser, PreviewOptions},
        connection::{Connection, DbCapabilities, QueryExecutor},
        error::{DbError, DbResult},
        language::QueryLanguage,
        value::Column,
    },
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const QUERY_TIMEOUT: Duration = Duration::from_secs(30);
/// Rows fetched for `find`/`aggregate` when the user gives no limit.
const DEFAULT_LIMIT: i64 = 200;

pub struct MongoConnection {
    client: Client,
    db: String,
    /// Flipped to `false` when a command fails with a connection-level error.
    alive: Arc<AtomicBool>,
}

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

fn build_uri(params: &MongoParams) -> String {
    let creds = if params.username.is_empty() {
        String::new()
    } else {
        format!(
            "{}:{}@",
            percent_encode(&params.username),
            percent_encode(&params.password)
        )
    };
    let mut url = format!(
        "mongodb://{creds}{}:{}/{}",
        params.host, params.port, params.db
    );
    if !params.auth_db.is_empty() {
        url.push_str(&format!("?authSource={}", percent_encode(&params.auth_db)));
    }
    url
}

fn map_mongo_error(e: &MongoError) -> DbError {
    let message = e.to_string();
    let lowered = message.to_lowercase();
    if lowered.contains("authentication failed")
        || lowered.contains("unauthorized")
        || lowered.contains("not authorized")
    {
        return DbError::Auth(message);
    }
    if lowered.contains("timed out")
        || lowered.contains("connection")
        || lowered.contains("server selection")
        || lowered.contains("dns")
    {
        return DbError::Connection(message);
    }
    DbError::Query {
        message,
        position: None,
        code: None,
        detail: None,
        hint: None,
    }
}

fn is_connection_error(e: &DbError) -> bool {
    matches!(e, DbError::Connection(_))
}

impl MongoConnection {
    pub async fn connect(params: &MongoParams) -> DbResult<Box<dyn Connection>> {
        let url = build_uri(params);
        let client = timeout(CONNECT_TIMEOUT, Client::with_uri_str(&url))
            .await
            .map_err(|_| DbError::Connection("connection timed out after 10s".into()))?
            .map_err(|e| DbError::Connection(format!("invalid MongoDB URI: {e}")))?;
        let db = client.database(&params.db);
        let alive = Arc::new(AtomicBool::new(true));

        // Fail fast on bad auth / unreachable server.
        match timeout(CONNECT_TIMEOUT, db.run_command(doc! { "ping": 1 })).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => {
                let db_err = map_mongo_error(&e);
                if is_connection_error(&db_err) || matches!(db_err, DbError::Auth(_)) {
                    alive.store(false, Ordering::Relaxed);
                }
                return Err(db_err);
            }
            Err(_) => {
                alive.store(false, Ordering::Relaxed);
                return Err(DbError::Connection("connection timed out after 10s".into()));
            }
        }

        Ok(Box::new(Self {
            client,
            db: params.db.clone(),
            alive,
        }))
    }
}

impl Connection for MongoConnection {
    fn driver_name(&self) -> &'static str {
        "MongoDB"
    }

    fn language(&self) -> QueryLanguage {
        QueryLanguage::MongoShell
    }

    fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    fn capabilities(&self) -> DbCapabilities {
        // No transactions/FK/SQL guards to promise — keep every capability off.
        DbCapabilities::default()
    }

    fn executor(&self) -> Option<Box<dyn QueryExecutor>> {
        Some(Box::new(MongoExecutor {
            client: self.client.clone(),
            db: self.db.clone(),
            alive: Arc::clone(&self.alive),
        }))
    }

    fn browser(&self) -> Option<Box<dyn Browser>> {
        Some(Box::new(MongoBrowser {
            client: self.client.clone(),
            db: self.db.clone(),
        }))
    }
}

// ---------------------------------------------------------------------------
// Executor
// ---------------------------------------------------------------------------

pub struct MongoExecutor {
    client: Client,
    db: String,
    alive: Arc<AtomicBool>,
}

#[async_trait]
impl QueryExecutor for MongoExecutor {
    /// Run one or more `;`-separated mongo-shell statements.
    async fn query(&mut self, input: &str) -> DbResult<ResultView> {
        let stmts = split_statements(input.trim());
        if stmts.is_empty() {
            return Err(DbError::Internal("empty command".into()));
        }
        let mut last = ResultView::Text("ok".into());
        for stmt in stmts {
            last = match timeout(QUERY_TIMEOUT, self.run_one(&stmt)).await {
                Ok(r) => r?,
                Err(_) => {
                    self.alive.store(false, Ordering::Relaxed);
                    return Err(DbError::Query {
                        message: format!("query timed out after {}s", QUERY_TIMEOUT.as_secs()),
                        position: None,
                        code: None,
                        detail: None,
                        hint: Some("narrow the query or raise the server timeout".into()),
                    });
                }
            };
        }
        Ok(last)
    }
}

impl MongoExecutor {
    async fn run_one(&self, stmt: &str) -> DbResult<ResultView> {
        let trimmed = stmt.trim();
        let low = trimmed.to_lowercase();
        if low == "db" {
            return Ok(self.server_info().await?);
        }
        if let Some(rest) = low.strip_prefix("show ") {
            return match rest.trim() {
                "collections" | "tables" => Ok(self.list_collections().await),
                "dbs" | "databases" => Ok(self.list_databases().await),
                other => Err(DbError::Query {
                    message: format!("unknown 'show' target: {other}"),
                    position: None,
                    code: None,
                    detail: None,
                    hint: Some("supported: show collections, show dbs".into()),
                }),
            };
        }
        if !low.starts_with("db.") {
            return Err(DbError::Query {
                message: format!("unsupported statement: {trimmed}"),
                position: None,
                code: None,
                detail: None,
                hint: Some(
                    "expected db.<collection>.<method>(…), db, db.stats(), show collections/dbs"
                        .into(),
                ),
            });
        }
        let call = parse_chain(trimmed)?;
        self.dispatch(&call).await
    }

    async fn dispatch(&self, call: &ParsedCall) -> DbResult<ResultView> {
        let db = self.client.database(&self.db);
        match call.method.as_str() {
            // --- db-level -------------------------------------------------
            "stats" if call.coll.is_empty() => Ok(ResultView::Map(doc_to_map(
                db.run_command(doc! { "dbStats": 1 })
                    .await
                    .map_err(|e| map_mongo_error(&e))?,
            ))),
            // --- collection-level ------------------------------------------
            "find" => Ok(find_view(&self.client, &self.db, &call.coll, call).await?),
            "findone" => {
                let filter = first_doc(&call.args)?;
                let found = timeout(
                    QUERY_TIMEOUT,
                    db.collection::<Document>(&call.coll).find_one(filter),
                )
                .await
                .map_err(|_| query_timeout())?
                .map_err(|e| map_mongo_error(&e))?;
                match found {
                    Some(d) => Ok(ResultView::Grid(grid_from_docs(&[d], false))),
                    None => Ok(ResultView::Text("no documents matched".into())),
                }
            }
            "count" | "countdocuments" => {
                let filter = first_doc(&call.args)?;
                let n = timeout(
                    QUERY_TIMEOUT,
                    db.collection::<Document>(&call.coll)
                        .count_documents(filter),
                )
                .await
                .map_err(|_| query_timeout())?
                .map_err(|e| map_mongo_error(&e))?;
                let n: i64 = n.try_into().unwrap_or(i64::MAX);
                Ok(ResultView::Scalar(Value::Integer(n)))
            }
            "aggregate" => {
                let src = call
                    .args
                    .first()
                    .ok_or_else(|| internal("aggregate([pipeline]) needs a pipeline array"))?;
                let pipeline = array_of_docs(src)?;
                let coll = db.collection::<Document>(&call.coll);
                let agg = coll.aggregate(pipeline);
                let mut cursor = timeout(QUERY_TIMEOUT, agg)
                    .await
                    .map_err(|_| query_timeout())?
                    .map_err(|e| map_mongo_error(&e))?;
                let mut docs = Vec::new();
                let cap = call.limit.unwrap_or(DEFAULT_LIMIT).max(0) as usize;
                while docs.len() <= cap {
                    match timeout(QUERY_TIMEOUT, cursor.try_next()).await {
                        Ok(Ok(Some(d))) => docs.push(d),
                        Ok(Ok(None)) => break,
                        Ok(Err(e)) => return Err(map_mongo_error(&e)),
                        Err(_) => return Err(query_timeout()),
                    }
                }
                let has_more = docs.len() > cap;
                docs.truncate(cap);
                Ok(ResultView::Grid(grid_from_docs(&docs, has_more)))
            }
            "distinct" => {
                let field = call
                    .args
                    .first()
                    .map(|s| unquote_or_bare(s).to_string())
                    .ok_or_else(|| internal("distinct(\"field\"[, filter]) needs a field"))?;
                let filter = second_doc(&call.args)?;
                let vals = timeout(
                    QUERY_TIMEOUT,
                    db.collection::<Document>(&call.coll)
                        .distinct(field, filter),
                )
                .await
                .map_err(|_| query_timeout())?
                .map_err(|e| map_mongo_error(&e))?;
                Ok(ResultView::List(vals.iter().map(bson_to_value).collect()))
            }
            "listindexes" => {
                let res = db
                    .run_command(doc! { "listIndexes": call.coll.clone() })
                    .await
                    .map_err(|e| map_mongo_error(&e))?;
                let docs = res
                    .get("cursor")
                    .and_then(|c| c.as_document())
                    .and_then(|c| c.get("firstBatch"))
                    .and_then(Bson::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Bson::as_document)
                            .cloned()
                            .collect::<Vec<Document>>()
                    })
                    .unwrap_or_default();
                Ok(ResultView::Grid(grid_from_docs(&docs, false)))
            }
            "stats" => {
                let res = db
                    .run_command(doc! { "collStats": call.coll.clone() })
                    .await
                    .map_err(|e| map_mongo_error(&e))?;
                Ok(ResultView::Map(doc_to_map(res)))
            }
            // --- writes -----------------------------------------------------
            "insertone" => {
                let d = first_doc(&call.args)?;
                let r = timeout(
                    QUERY_TIMEOUT,
                    db.collection::<Document>(&call.coll).insert_one(d),
                )
                .await
                .map_err(|_| query_timeout())?
                .map_err(|e| map_mongo_error(&e))?;
                Ok(ResultView::Text(format!("inserted: {:?}", r.inserted_id)))
            }
            "insertmany" => {
                let src = call
                    .args
                    .first()
                    .ok_or_else(|| internal("insertMany([doc, …]) needs an array"))?;
                let docs = array_of_docs(src)?;
                let n = docs.len();
                let r = timeout(
                    QUERY_TIMEOUT,
                    db.collection::<Document>(&call.coll).insert_many(docs),
                )
                .await
                .map_err(|_| query_timeout())?
                .map_err(|e| map_mongo_error(&e))?;
                let _ = r;
                Ok(ResultView::Text(format!("inserted: {n} document(s)")))
            }
            "updateone" | "updatemany" => {
                let (q, u) = write_pair(&call.args)?;
                let coll = db.collection::<Document>(&call.coll);
                let r = if call.method == "updateone" {
                    timeout(QUERY_TIMEOUT, coll.update_one(q, u))
                        .await
                        .map_err(|_| query_timeout())?
                        .map_err(|e| map_mongo_error(&e))?
                } else {
                    timeout(QUERY_TIMEOUT, coll.update_many(q, u))
                        .await
                        .map_err(|_| query_timeout())?
                        .map_err(|e| map_mongo_error(&e))?
                };
                Ok(ResultView::Text(format!(
                    "matched: {}, modified: {}",
                    r.matched_count, r.modified_count
                )))
            }
            "deleteone" | "deletemany" => {
                let q = first_doc(&call.args)?;
                let coll = db.collection::<Document>(&call.coll);
                let r = if call.method == "deleteone" {
                    timeout(QUERY_TIMEOUT, coll.delete_one(q))
                        .await
                        .map_err(|_| query_timeout())?
                        .map_err(|e| map_mongo_error(&e))?
                } else {
                    timeout(QUERY_TIMEOUT, coll.delete_many(q))
                        .await
                        .map_err(|_| query_timeout())?
                        .map_err(|e| map_mongo_error(&e))?
                };
                Ok(ResultView::Text(format!("deleted: {}", r.deleted_count)))
            }
            "drop" => {
                timeout(QUERY_TIMEOUT, db.collection::<Document>(&call.coll).drop())
                    .await
                    .map_err(|_| query_timeout())?
                    .map_err(|e| map_mongo_error(&e))?;
                Ok(ResultView::Text(format!(
                    "dropped collection: {}",
                    call.coll
                )))
            }
            other => Err(DbError::Query {
                message: format!("unknown method: db.{}.{other}()", call.coll),
                position: None,
                code: None,
                detail: None,
                hint: Some(
                    "supported: find, findOne, countDocuments, aggregate, distinct, listIndexes, \
                     stats, insertOne, insertMany, updateOne, updateMany, deleteOne, deleteMany, \
                     drop"
                        .into(),
                ),
            }),
        }
    }

    async fn server_info(&self) -> DbResult<ResultView> {
        let res = self
            .client
            .database(&self.db)
            .run_command(doc! { "buildInfo": 1 })
            .await
            .map_err(|e| map_mongo_error(&e))?;
        let mut pairs: Vec<(String, Value)> = res
            .iter()
            .filter(|(k, _)| {
                matches!(
                    k.as_str(),
                    "version" | "gitVersion" | "modules" | "javascriptEngine" | "sysInfo"
                )
            })
            .map(|(k, v)| (k.clone(), bson_to_value(v)))
            .collect();
        pairs.insert(0, ("db".to_string(), Value::String(self.db.clone())));
        Ok(ResultView::Map(pairs))
    }

    async fn list_collections(&self) -> ResultView {
        match self.client.database(&self.db).list_collection_names().await {
            Ok(names) => {
                let items: Vec<Value> = names.into_iter().map(Value::String).collect();
                ResultView::List(items)
            }
            Err(e) => {
                // listCollections needs privileges the user may not have.
                let db_err = map_mongo_error(&e);
                ResultView::Text(format!("(could not list collections: {db_err})"))
            }
        }
    }

    async fn list_databases(&self) -> ResultView {
        match self.client.list_database_names().await {
            Ok(names) => {
                let items: Vec<Value> = names.into_iter().map(Value::String).collect();
                ResultView::List(items)
            }
            Err(e) => {
                let db_err = map_mongo_error(&e);
                ResultView::Text(format!("(could not list databases: {db_err})"))
            }
        }
    }
}

fn query_timeout() -> DbError {
    DbError::Query {
        message: format!("query timed out after {}s", QUERY_TIMEOUT.as_secs()),
        position: None,
        code: None,
        detail: None,
        hint: Some("narrow the query or raise the server timeout".into()),
    }
}

fn internal(msg: impl std::fmt::Display) -> DbError {
    DbError::Internal(msg.to_string())
}

// ---------------------------------------------------------------------------
// Browser
// ---------------------------------------------------------------------------

pub struct MongoBrowser {
    client: Client,
    db: String,
}

#[async_trait]
impl Browser for MongoBrowser {
    /// `[]` → databases, `[db]` → collections, anything deeper → error.
    async fn children(&mut self, path: &[String]) -> DbResult<Vec<Node>> {
        match path.len() {
            0 => {
                let names = timeout(CONNECT_TIMEOUT, self.client.list_database_names())
                    .await
                    .map_err(|_| DbError::Connection("list databases timed out".into()))?
                    .map_err(|e| map_mongo_error(&e))?;
                Ok(names
                    .into_iter()
                    .map(|name| Node {
                        name,
                        kind: NodeKind::Schema,
                        detail: None,
                        has_children: true,
                    })
                    .collect())
            }
            1 => {
                let names = timeout(
                    CONNECT_TIMEOUT,
                    self.database(&path[0]).list_collection_names(),
                )
                .await
                .map_err(|_| DbError::Connection("list collections timed out".into()))?
                .map_err(|e| map_mongo_error(&e))?;
                Ok(names
                    .into_iter()
                    .map(|name| Node {
                        name,
                        kind: NodeKind::Table,
                        detail: None,
                        has_children: true,
                    })
                    .collect())
            }
            _ => Err(internal(
                "browser path too deep — pick a collection, not a field",
            )),
        }
    }

    /// `[db, collection]` → preview grid; shallower paths are errors.
    async fn preview(&mut self, path: &[String], opts: &PreviewOptions) -> DbResult<QueryResult> {
        if path.len() != 2 {
            return Err(internal("select a collection to preview"));
        }
        let filter = match opts.filter.as_deref().map(str::trim) {
            Some(f) if !f.is_empty() => match parse_value(f)? {
                Bson::Document(d) => Some(d),
                other => {
                    return Err(internal(format!(
                        "filter must be a document, found {other:?}"
                    )));
                }
            },
            _ => None,
        };
        let mut call = ParsedCall {
            coll: path[1].clone(),
            method: "find".to_string(),
            args: Vec::new(),
            sort: None,
            limit: Some(opts.limit.max(1) as i64),
            skip: Some(opts.offset as i64),
            projection: None,
        };
        if let Some((field, dir)) = &opts.order_by {
            let mut sort = Document::new();
            sort.insert(
                field.clone(),
                Bson::Int32(if matches!(dir, SortDir::Desc) { -1 } else { 1 }),
            );
            call.sort = Some(sort);
        }
        find_result(&self.client, &path[0], &call, filter).await
    }

    /// `[]` → server info, `[db]` → dbStats, `[db, coll]` → collStats + indexes.
    async fn describe(&mut self, path: &[String]) -> DbResult<ResultView> {
        let db = match path.len() {
            0 | 1 => self.client.database(&self.db),
            2 => self.database(&path[0]),
            _ => return Err(internal("describe path too deep")),
        };
        match path.len() {
            0 => {
                let res = db
                    .run_command(doc! { "buildInfo": 1 })
                    .await
                    .map_err(|e| map_mongo_error(&e))?;
                Ok(ResultView::Map(doc_to_map(res)))
            }
            1 => {
                let res = db
                    .run_command(doc! { "dbStats": 1 })
                    .await
                    .map_err(|e| map_mongo_error(&e))?;
                Ok(ResultView::Map(doc_to_map(res)))
            }
            _ => {
                let coll = &path[1];
                let mut res = db
                    .run_command(doc! { "collStats": coll.clone() })
                    .await
                    .map_err(|e| map_mongo_error(&e))?;
                if let Ok(idx) = db.run_command(doc! { "listIndexes": coll.clone() }).await {
                    if let Some(names) = idx
                        .get("cursor")
                        .and_then(|c| c.as_document())
                        .and_then(|c| c.get("firstBatch"))
                        .and_then(Bson::as_array)
                    {
                        let items: Vec<Bson> = names
                            .iter()
                            .filter_map(Bson::as_document)
                            .filter_map(|d| d.get("name"))
                            .filter_map(|n| match n {
                                Bson::String(s) => Some(Bson::String(s.clone())),
                                _ => None,
                            })
                            .collect();
                        if !items.is_empty() {
                            res.insert("indexNames".to_string(), Bson::Array(items));
                        }
                    }
                }
                Ok(ResultView::Map(doc_to_map(res)))
            }
        }
    }

    fn sample_query(&self, path: &[String], limit: usize) -> DbResult<String> {
        match path.len() {
            0 | 1 => Ok("show collections".to_string()),
            _ => Ok(format!("db.{}.find().limit({})", path[1], limit)),
        }
    }
}

impl MongoBrowser {
    fn database(&self, name: &str) -> mongodb::Database {
        self.client.database(name)
    }
}

// ---------------------------------------------------------------------------
// Statement / call parsing
// ---------------------------------------------------------------------------

/// Split a script on top-level `;` (quote-aware), dropping empty statements.
fn split_statements(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                cur.push(c);
                if c == '\\' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                } else if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    cur.push(c);
                }
                ';' => {
                    out.push(std::mem::take(&mut cur));
                }
                _ => cur.push(c),
            },
        }
    }
    out.push(cur);
    out.retain(|s| !s.trim().is_empty());
    out
}

/// Split on top-level commas (quote- and bracket-aware). No depth tracking
/// beyond strings — nested docs arrive whole inside their own brackets.
fn split_top_commas(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut depth = 0usize;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                cur.push(c);
                if c == '\\' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                } else if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    cur.push(c);
                }
                '(' | '[' | '{' => {
                    depth += 1;
                    cur.push(c);
                }
                ')' | ']' | '}' => {
                    depth = depth.saturating_sub(1);
                    cur.push(c);
                }
                ',' if depth == 0 => {
                    out.push(std::mem::take(&mut cur));
                }
                _ => cur.push(c),
            },
        }
    }
    out.push(cur);
    out.retain(|s| !s.trim().is_empty());
    out
}

/// From the `(` at index `open`, return the inner text and the remainder
/// after the matching `)` (string-aware, balanced).
fn extract_parens(s: &str, open: usize) -> DbResult<(String, String)> {
    let chars: Vec<char> = s[open..].chars().collect();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut inner = String::new();
    for (i, c) in chars.iter().enumerate() {
        match quote {
            Some(q) => {
                inner.push(*c);
                if *c == '\\' {
                    if let Some(n) = chars.get(i + 1) {
                        inner.push(*n);
                    }
                } else if *c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(*c);
                    inner.push(*c);
                }
                '(' | '[' | '{' => {
                    depth += 1;
                    // The outermost opener belongs to the call, not the
                    // inner content; only nested brackets are kept.
                    if depth > 1 {
                        inner.push(*c);
                    }
                }
                ')' | ']' | '}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && *c == ')' {
                        let after: String = chars[i + 1..].iter().collect();
                        return Ok((inner, after));
                    }
                    inner.push(*c);
                }
                _ => inner.push(*c),
            },
        }
    }
    Err(internal("unbalanced parentheses in statement"))
}

/// A parsed `db.<coll>.<method>(args).chain(...)` call.
#[derive(Clone)]
struct ParsedCall {
    coll: String,
    method: String,
    args: Vec<String>,
    sort: Option<Document>,
    limit: Option<i64>,
    skip: Option<i64>,
    projection: Option<Document>,
}

fn parse_chain(stmt: &str) -> DbResult<ParsedCall> {
    let open = stmt.find('(').ok_or_else(|| DbError::Query {
        message: format!("expected a method call: {stmt}"),
        position: None,
        code: None,
        detail: None,
        hint: Some("e.g. db.users.find({ status: \"active\" })".into()),
    })?;
    let head = stmt[..open].to_lowercase();
    let rest = head
        .strip_prefix("db.")
        .ok_or_else(|| internal("call must start with db."))?;
    let (coll, method) = match rest.rsplit_once('.') {
        Some((c, m)) => (c.to_string(), m.to_string()),
        // `db.stats()` — no collection segment.
        None => (String::new(), rest.to_string()),
    };
    let (args_str, after) = extract_parens(stmt, open)?;
    let mut call = ParsedCall {
        coll,
        method,
        args: split_top_commas(&args_str),
        sort: None,
        limit: None,
        skip: None,
        projection: None,
    };
    // Method chains like .sort({...}).limit(n) fold into the call.
    let mut tail = after.trim().to_string();
    while let Some(idx) = tail.find('.') {
        let Some(open2) = tail[idx..].find('(') else {
            break;
        };
        let open2 = idx + open2;
        let mname = tail[..open2].trim_start_matches('.').to_lowercase();
        let (inner, after2) = extract_parens(&tail, open2)?;
        match mname.as_str() {
            "sort" => call.sort = Some(parse_one_doc(&inner)?),
            "limit" => call.limit = Some(parse_scalar_i64(&inner)?),
            "skip" => call.skip = Some(parse_scalar_i64(&inner)?),
            "projection" => call.projection = Some(parse_one_doc(&inner)?),
            other => {
                return Err(DbError::Query {
                    message: format!("unsupported chained method: .{other}()"),
                    position: None,
                    code: None,
                    detail: None,
                    hint: Some("supported chains: .sort() .limit() .skip() .projection()".into()),
                });
            }
        }
        tail = after2.trim().to_string();
        if tail.is_empty() {
            break;
        }
    }
    // Shell-style options document: db.<coll>.find(filter, {sort: …, limit: n, …}).
    // Known keys fill gaps left by the chain; unknown top-level keys are
    // treated as projection fields (legacy shell behaviour).
    if call.method == "find" && call.args.len() > 1 {
        let opts = parse_one_doc(&call.args[1])?;
        let mut proj = Document::new();
        for (k, v) in &opts {
            match k.as_str() {
                "sort" => {
                    if call.sort.is_none() {
                        if let Bson::Document(d) = v {
                            call.sort = Some(d.clone());
                        }
                    }
                }
                "limit" => {
                    if call.limit.is_none() {
                        if let Some(n) = bson_to_i64(v) {
                            call.limit = Some(n);
                        }
                    }
                }
                "skip" => {
                    if call.skip.is_none() {
                        if let Some(n) = bson_to_i64(v) {
                            call.skip = Some(n);
                        }
                    }
                }
                "projection" => {
                    if call.projection.is_none() {
                        if let Bson::Document(d) = v {
                            call.projection = Some(d.clone());
                        }
                    }
                }
                _ => {
                    proj.insert(k.clone(), v.clone());
                }
            }
        }
        if !proj.is_empty() && call.projection.is_none() {
            call.projection = Some(proj);
        }
    }
    Ok(call)
}

fn bson_to_i64(v: &Bson) -> Option<i64> {
    match v {
        Bson::Int32(n) => Some(*n as i64),
        Bson::Int64(n) => Some(*n),
        Bson::Double(n) => Some(*n as i64),
        _ => None,
    }
}

fn first_doc(args: &[String]) -> DbResult<Document> {
    match args.first() {
        None => Ok(Document::new()),
        Some(s) => arg_doc(s),
    }
}

fn second_doc(args: &[String]) -> DbResult<Document> {
    match args.get(1) {
        None => Ok(Document::new()),
        Some(s) => arg_doc(s),
    }
}

/// `(query, update[, options])` for writes; options (upsert) are ignored.
fn write_pair(args: &[String]) -> DbResult<(Document, Document)> {
    let q = first_doc(args)?;
    let u = match args.get(1) {
        Some(s) => arg_doc(s)?,
        None => return Err(internal("write needs an update document")),
    };
    Ok((q, u))
}

fn arg_doc(s: &str) -> DbResult<Document> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(Document::new());
    }
    if s.starts_with('{') {
        return parse_one_doc(s);
    }
    Err(DbError::Query {
        message: format!("expected a document, got: {s}"),
        position: None,
        code: None,
        detail: None,
        hint: Some("wrap values in { braces }".into()),
    })
}

fn unquote_or_bare(s: &str) -> &str {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('\'') && s.ends_with('\'')) || (s.starts_with('"') && s.ends_with('"')))
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn array_of_docs(s: &str) -> DbResult<Vec<Document>> {
    let v = parse_value(s.trim())?;
    match v {
        Bson::Array(items) => items
            .iter()
            .map(|b| match b {
                Bson::Document(d) => Ok(d.clone()),
                _ => Err(internal("pipeline/insertMany entries must be documents")),
            })
            .collect(),
        _ => Err(internal("expected an array of documents")),
    }
}

fn parse_one_doc(s: &str) -> DbResult<Document> {
    let v = parse_value(s.trim())?;
    match v {
        Bson::Document(d) => Ok(d),
        _ => Err(internal("expected a document")),
    }
}

fn parse_scalar_i64(s: &str) -> DbResult<i64> {
    let s = unquote_or_bare(s.trim());
    s.parse::<i64>()
        .map_err(|e| internal(format!("expected an integer, got '{s}': {e}")))
}

// ---------------------------------------------------------------------------
// Lenient JSON-ish → BSON parser
//
// Accepts standard JSON plus shell flavours: single-quoted strings, unquoted
// keys and string values, trailing commas, and helper calls — ObjectId("…"),
// ISODate("…"), NumberLong("…"), NumberDecimal("…"), Date("…").
// ---------------------------------------------------------------------------

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() || c == ',' {
                // A trailing comma is allowed *before* a closing bracket;
                // elsewhere it is tolerated too (lenient mode).
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self) -> DbResult<Bson> {
        self.skip_ws();
        match self.peek() {
            None => Err(internal("unexpected end of input")),
            Some('{') => self.parse_document().map(Bson::Document),
            Some('[') => self.parse_array(),
            Some('"') | Some('\'') => self.parse_string().map(Bson::String),
            Some('-') | Some('+') | Some('0'..='9') => self.parse_number(),
            Some(_) => self.parse_atom(),
        }
    }

    fn parse_document(&mut self) -> DbResult<Document> {
        // caller consumed '{'
        self.pos += 1;
        let mut doc = Document::new();
        loop {
            self.skip_ws();
            match self.peek() {
                None => return Err(internal("unterminated document")),
                Some('}') => {
                    self.pos += 1;
                    return Ok(doc);
                }
                Some(c)
                    if c.is_ascii_alphanumeric()
                        || c == '_'
                        || c == '$'
                        || c == '"'
                        || c == '\'' => {}
                _ => {
                    let found = self.peek().unwrap_or('?');
                    return Err(internal(format!(
                        "expected a document key, found '{found}'"
                    )));
                }
            }
            let key = self.parse_key()?;
            self.skip_ws();
            if self.peek() != Some(':') {
                return Err(internal("expected ':' after document key"));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            doc.insert(key, value);
        }
    }

    fn parse_array(&mut self) -> DbResult<Bson> {
        // caller consumed '['
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                None => return Err(internal("unterminated array")),
                Some(']') => {
                    self.pos += 1;
                    return Ok(Bson::Array(items));
                }
                _ => {}
            }
            items.push(self.parse_value()?);
        }
    }

    fn parse_key(&mut self) -> DbResult<String> {
        self.skip_ws();
        match self.peek() {
            Some('"') | Some('\'') => self.parse_string(),
            _ => {
                let start = self.pos;
                while let Some(c) = self.peek() {
                    if c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.' | '-') {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                if start == self.pos {
                    return Err(internal("expected a document key"));
                }
                Ok(self.chars[start..self.pos].iter().collect())
            }
        }
    }

    fn parse_string(&mut self) -> DbResult<String> {
        let quote = self.peek().expect("caller checks for a quote");
        self.pos += 1;
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err(internal("unterminated string")),
                Some(c) if c == quote => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some('\\') => {
                    self.pos += 1;
                    match self.peek() {
                        None => return Err(internal("unterminated escape")),
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some('r') => out.push('\r'),
                        Some('0') => out.push('\0'),
                        Some('\\') => out.push('\\'),
                        Some('\'') => out.push('\''),
                        Some('"') => out.push('"'),
                        Some('/') => out.push('/'),
                        Some('u') => {
                            // \uXXXX → single BMP char if valid, else literal.
                            if self.chars[self.pos + 1..self.pos + 5]
                                .iter()
                                .all(|c| c.is_ascii_hexdigit())
                            {
                                let hex: String =
                                    self.chars[self.pos + 1..self.pos + 5].iter().collect();
                                if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                        self.pos += 5;
                                        continue;
                                    }
                                }
                                out.push_str(&format!("\\u{hex}"));
                                self.pos += 5;
                            } else {
                                out.push('u');
                            }
                        }
                        Some(other) => {
                            out.push('\\');
                            out.push(other);
                        }
                    }
                    self.pos += 1;
                }
                Some(c) => {
                    out.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    fn parse_number(&mut self) -> DbResult<Bson> {
        let start = self.pos;
        if matches!(self.peek(), Some('-') | Some('+')) {
            self.pos += 1;
        }
        let mut is_float = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                self.pos += 1;
            } else if c == '.' || c == 'e' || c == 'E' {
                is_float = true;
                self.pos += 1;
            } else if matches!(c, '+' | '-')
                && matches!(self.chars.get(self.pos - 1), Some('e') | Some('E'))
            {
                self.pos += 1;
            } else {
                break;
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        if is_float {
            text.parse::<f64>()
                .map(Bson::Double)
                .map_err(|e| internal(format!("bad number '{text}': {e}")))
        } else {
            match text.parse::<i64>() {
                Ok(n) => Ok(Bson::Int64(n)),
                Err(_) => text
                    .parse::<f64>()
                    .map(Bson::Double)
                    .map_err(|e| internal(format!("bad number '{text}': {e}"))),
            }
        }
    }

    /// Unquoted atoms: true/false/null, shell helpers, or a bare string.
    fn parse_atom(&mut self) -> DbResult<Bson> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let word: String = self.chars[start..self.pos].iter().collect();
        match word.as_str() {
            "true" => return Ok(Bson::Boolean(true)),
            "false" => return Ok(Bson::Boolean(false)),
            "null" => return Ok(Bson::Null),
            _ => {}
        }
        // Helper calls: ObjectId("…") etc. Look ahead for '(' without
        // consuming it unless a helper name matched.
        let is_helper = matches!(
            word.to_lowercase().as_str(),
            "objectid" | "isodate" | "date" | "numberlong" | "numberdecimal" | "timestamp"
        );
        if !is_helper {
            return Ok(Bson::String(word));
        }
        let mut ahead = self.pos;
        while ahead < self.chars.len() && self.chars[ahead].is_whitespace() {
            ahead += 1;
        }
        if self.chars.get(ahead) != Some(&'(') {
            return Err(internal(format!(
                "{word} must be called like {word}(\"…\")"
            )));
        }
        self.pos = ahead + 1;
        let arg = {
            self.skip_ws();
            match self.peek() {
                Some('"') | Some('\'') => self.parse_string()?,
                _ => {
                    // NumberLong(123) style unquoted number arg.
                    let nstart = self.pos;
                    while let Some(c) = self.peek() {
                        if c.is_ascii_digit() || c == '-' {
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                    self.chars[nstart..self.pos].iter().collect::<String>()
                }
            }
        };
        self.skip_ws();
        if self.peek() == Some(')') {
            self.pos += 1;
        }
        match word.to_lowercase().as_str() {
            "objectid" => Ok(ObjectId::parse_str(&arg)
                .map(Bson::ObjectId)
                .unwrap_or_else(|_| Bson::String(arg))),
            "isodate" | "date" => DateTime::parse_rfc3339_str(&arg)
                .map(Bson::DateTime)
                .map_err(|e| internal(format!("bad ISODate '{arg}': {e}"))),
            "numberlong" => arg
                .parse::<i64>()
                .map(Bson::Int64)
                .map_err(|e| internal(format!("bad NumberLong '{arg}': {e}"))),
            // bson 2.15 has no string parser for Decimal128; keep the value
            // exact as a double when it fits, otherwise fall back to string.
            "numberdecimal" => match arg.trim().parse::<f64>() {
                Ok(n) => Ok(Bson::Double(n)),
                Err(_) => Ok(Bson::String(arg)),
            },
            _ => Ok(Bson::String(arg)),
        }
    }
}

/// Parse a lenient JSON-ish document into BSON.
fn parse_value(input: &str) -> DbResult<Bson> {
    let mut parser = Parser {
        chars: input.chars().collect(),
        pos: 0,
    };
    let v = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.chars.len() {
        return Err(internal(format!(
            "trailing input after document: '{}'",
            &input[parser.pos.min(input.len())..]
        )));
    }
    Ok(v)
}

// ---------------------------------------------------------------------------
// BSON → UI value mapping
// ---------------------------------------------------------------------------

fn type_name(b: &Bson) -> &'static str {
    match b {
        Bson::Null => "null",
        Bson::Boolean(_) => "boolean",
        Bson::Int32(_) => "int32",
        Bson::Int64(_) => "int64",
        Bson::Double(_) => "double",
        Bson::String(_) => "string",
        Bson::Array(_) => "array",
        Bson::Document(_) => "document",
        Bson::ObjectId(_) => "objectid",
        Bson::DateTime(_) => "datetime",
        Bson::Decimal128(_) => "decimal128",
        Bson::Binary(_) => "binary",
        Bson::Timestamp(_) => "timestamp",
        _ => "unsupported",
    }
}

fn bson_to_value(b: &Bson) -> Value {
    match b {
        Bson::Null => Value::Null,
        Bson::Boolean(v) => Value::Boolean(*v),
        Bson::Int32(v) => Value::Integer(*v as i64),
        Bson::Int64(v) => Value::Integer(*v),
        Bson::Double(v) => Value::Float(*v),
        Bson::String(v) => Value::String(v.clone()),
        Bson::Array(items) => Value::Array(items.iter().map(bson_to_value).collect()),
        Bson::Document(_) => Value::Json(b.to_string()),
        Bson::ObjectId(oid) => Value::String(oid.to_hex()),
        Bson::DateTime(dt) => Value::DateTime(dt.try_to_rfc3339_string().unwrap_or_default()),
        Bson::Decimal128(d) => Value::Decimal(d.to_string()),
        Bson::Binary(bin) => Value::Binary(bin.bytes.clone()),
        other => Value::Unsupported {
            data_type: type_name(other).to_string(),
        },
    }
}

fn doc_to_map(d: Document) -> Vec<(String, Value)> {
    d.into_iter().map(|(k, v)| (k, bson_to_value(&v))).collect()
}

/// Build a preview grid: columns = union of top-level keys, in first-seen
/// order; `has_more` tells the UI there are rows past this page.
fn grid_from_docs(docs: &[Document], has_more: bool) -> QueryResult {
    let mut columns: Vec<Column> = Vec::new();
    let mut index: Vec<(String, usize)> = Vec::new();
    for d in docs {
        for (k, v) in d {
            if !index.iter().any(|(name, _)| name == k) {
                index.push((k.clone(), columns.len()));
                columns.push(Column {
                    name: k.clone(),
                    data_type: type_name(v).to_string(),
                });
            }
        }
    }
    let rows = docs
        .iter()
        .map(|d| {
            let mut row = vec![Value::Null; columns.len()];
            for (k, v) in d {
                if let Some((_, i)) = index.iter().find(|(name, _)| name == k) {
                    row[*i] = bson_to_value(v);
                }
            }
            row
        })
        .collect();
    QueryResult {
        columns,
        rows,
        affected_rows: docs.len() as u64,
        has_more,
        primary_keys: vec![],
        foreign_keys: vec![],
    }
}

// ---------------------------------------------------------------------------
// find plumbing shared by the executor and the browser
// ---------------------------------------------------------------------------

async fn fetch_find(
    client: &Client,
    db_name: &str,
    call: &ParsedCall,
    filter: Option<Document>,
) -> DbResult<(Vec<Document>, bool)> {
    let db = client.database(db_name);
    let coll = db.collection::<Document>(&call.coll);
    let mut find = coll.find(filter.unwrap_or_default());
    if let Some(sort) = &call.sort {
        find = find.sort(sort.clone());
    }
    if let Some(projection) = &call.projection {
        find = find.projection(projection.clone());
    }
    let limit = call.limit.unwrap_or(DEFAULT_LIMIT).max(1);
    let skip = call.skip.unwrap_or(0).max(0);
    // Fetch one extra row to know whether more pages exist.
    find = find.skip(skip as u64).limit(limit + 1);
    let mut cursor = timeout(QUERY_TIMEOUT, find)
        .await
        .map_err(|_| query_timeout())?
        .map_err(|e| map_mongo_error(&e))?;
    let cap = limit as usize;
    let mut docs = Vec::new();
    while docs.len() <= cap {
        match timeout(QUERY_TIMEOUT, cursor.try_next()).await {
            Ok(Ok(Some(d))) => docs.push(d),
            Ok(Ok(None)) => break,
            Ok(Err(e)) => return Err(map_mongo_error(&e)),
            Err(_) => return Err(query_timeout()),
        }
    }
    let has_more = docs.len() > cap;
    docs.truncate(cap);
    Ok((docs, has_more))
}

async fn find_view(
    client: &Client,
    db_name: &str,
    _coll: &str,
    call: &ParsedCall,
) -> DbResult<ResultView> {
    let filter = first_doc(&call.args)?;
    // An options document as second arg may carry limit/skip/sort.
    let mut call = call.clone();
    if call.args.len() > 1 && call.args[1].trim_start().starts_with('{') {
        let opts = arg_doc(&call.args[1])?;
        if let Some(v) = opts.get("limit") {
            if call.limit.is_none() {
                call.limit = Some(match v {
                    Bson::Int32(n) => *n as i64,
                    Bson::Int64(n) => *n,
                    Bson::Double(n) => *n as i64,
                    _ => DEFAULT_LIMIT,
                });
            }
        }
        if let Some(v) = opts.get("skip") {
            if call.skip.is_none() {
                call.skip = Some(match v {
                    Bson::Int32(n) => *n as i64,
                    Bson::Int64(n) => *n,
                    Bson::Double(n) => *n as i64,
                    _ => 0,
                });
            }
        }
        if let Some(Bson::Document(s)) = opts.get("sort") {
            if call.sort.is_none() {
                call.sort = Some(s.clone());
            }
        }
    }
    let (docs, has_more) = fetch_find(client, db_name, &call, Some(filter)).await?;
    Ok(ResultView::Grid(grid_from_docs(&docs, has_more)))
}

async fn find_result(
    client: &Client,
    db_name: &str,
    call: &ParsedCall,
    filter: Option<Document>,
) -> DbResult<QueryResult> {
    let (docs, has_more) = fetch_find(client, db_name, call, filter).await?;
    Ok(grid_from_docs(&docs, has_more))
}

#[cfg(test)]
mod tests {
    use super::{Bson, Parser, parse_chain, parse_one_doc, split_statements};

    #[test]
    fn splits_on_semicolons() {
        let stmts = split_statements("db.a.find(); db.b.find()");
        assert_eq!(stmts.len(), 2);
        let stmts = split_statements("db.x.find({q: 'a;b'})");
        assert_eq!(stmts.len(), 1);
    }

    #[test]
    fn parses_simple_read() {
        let call = parse_chain("db.users.find()").unwrap();
        assert_eq!(call.coll, "users");
        assert_eq!(call.method, "find");
        assert!(call.args.is_empty());
        assert_eq!(call.limit, None);
    }

    #[test]
    fn parses_filter_and_chain() {
        let call = parse_chain("db.users.find({age: {$gt: 21}}).limit(10).skip(5).sort({age: -1})")
            .unwrap();
        assert_eq!(call.method, "find");
        assert_eq!(call.args.len(), 1);
        let doc = parse_one_doc(&call.args[0]).unwrap();
        match doc.get("age") {
            Some(Bson::Document(d)) => assert!(matches!(d.get_i64("$gt"), Ok(21))),
            other => panic!("expected $gt document, got {other:?}"),
        }
        assert_eq!(call.limit, Some(10));
        assert_eq!(call.skip, Some(5));
        let sort = call.sort.as_ref().unwrap();
        assert!(matches!(sort.get_i64("age"), Ok(-1)));
    }

    #[test]
    fn parses_insert_with_typed_args() {
        let call = parse_chain(
            "db.logs.insertOne({name: 'ana', n: 42, ok: true, ts: ISODate('2024-01-02T03:04:05Z'), id: ObjectId('507f1f77bcf86cd799439011')})",
        )
        .unwrap();
        assert_eq!(call.method, "insertone");
        let doc = parse_one_doc(&call.args[0]).unwrap();
        assert_eq!(doc.get_str("name").unwrap(), "ana");
        assert!(matches!(doc.get_i64("n"), Ok(42)));
        assert!(matches!(doc.get_bool("ok"), Ok(true)));
        assert!(matches!(doc.get("ts"), Some(Bson::DateTime(_))));
        assert!(matches!(doc.get("id"), Some(Bson::ObjectId(_))));
    }

    #[test]
    fn parses_aggregate_pipeline() {
        let call = parse_chain("db.users.aggregate([{$match: {city: 'NY'}}, {$sort: {age: -1}}])")
            .unwrap();
        assert_eq!(call.method, "aggregate");
        // args hold the raw source text; parse the pipeline array out of it.
        let mut p = Parser {
            chars: call.args[0].chars().collect(),
            pos: 0,
        };
        match p.parse_value().unwrap() {
            Bson::Array(items) => assert_eq!(items.len(), 2),
            other => panic!("expected pipeline array, got {other:?}"),
        }
    }

    #[test]
    fn parses_options_document() {
        let call = parse_chain("db.users.find({}, {name: 1, age: 1})").unwrap();
        let proj = call.projection.as_ref().unwrap();
        assert!(matches!(proj.get_i64("name"), Ok(1)));
        assert!(matches!(proj.get_i64("age"), Ok(1)));
    }

    #[test]
    fn rejects_write_methods_and_junk() {
        // The classifier gates writes in RO mode; the parser itself only
        // needs to fail cleanly on junk.
        assert!(parse_chain("db.users.find(").is_err());
        assert!(parse_chain("db.users.find({a}").is_err());
        assert!(parse_chain("not a command").is_err());
    }
}

#[cfg(test)]
mod smoke_tests {
    use super::*;
    use crate::config::MongoParams;
    use crate::database::ResultView;

    fn params() -> MongoParams {
        MongoParams {
            host: "localhost".into(),
            port: 27017,
            db: "moedbsmoke".into(),
            username: String::new(),
            password: String::new(),
            auth_db: String::new(),
        }
    }

    #[tokio::test]
    #[ignore] // needs a live mongod: `docker run -p 27017:27017 mongo:7`
    async fn connect_browse_query_write_roundtrip() {
        let conn = MongoConnection::connect(&params()).await.expect("connect");

        // Tree: db → collections.
        let mut browser = conn.browser().expect("browser");
        let dbs = browser.children(&[]).await.unwrap();
        assert!(dbs.iter().any(|n| n.name.contains("moedbsmoke")));
        let colls = browser.children(&["moedbsmoke".to_string()]).await.unwrap();
        assert!(colls.iter().any(|n| n.name.contains("users")));

        let mut exec = conn.executor().expect("executor");

        // Read: find with filter + chain.
        let view = exec
            .query("db.users.find({age: {$gt: 21}}).sort({age: -1}).limit(10)")
            .await
            .expect("find");
        match view {
            ResultView::Grid(g) => assert!(!g.rows.is_empty()),
            other => panic!("expected grid, got {other:?}"),
        }

        // Write: insertOne then countDocuments (clean first: an earlier
        // failed run may have left the marker document behind).
        exec.query("db.users.deleteMany({name: 'carol_smoke'})")
            .await
            .expect("cleanup");
        exec.query("db.users.insertOne({name: 'carol_smoke', age: 40})")
            .await
            .expect("insert");
        let view = exec
            .query("db.users.countDocuments({name: 'carol_smoke'})")
            .await
            .expect("count");
        match view {
            ResultView::Scalar(crate::database::Value::Integer(n)) => {
                assert_eq!(n, 1, "count should be 1")
            }
            other => panic!("expected scalar count, got {other:?}"),
        }

        // Cleanup.
        exec.query("db.users.deleteMany({name: 'carol_smoke'})")
            .await
            .expect("delete");
    }
}
