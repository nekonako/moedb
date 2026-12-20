use super::{
    browser::PreviewOptions, error::DbResult, language::QueryLanguage, node::Node,
    result_view::ResultView, value::QueryResult,
};
use async_trait::async_trait;
use futures::future::BoxFuture;
use std::sync::Arc;

pub trait QueryCanceller: Send + Sync {
    fn cancel(&self) -> BoxFuture<'static, DbResult<()>>;
}

/// Per-connection feature flags. The Elm loop and UI gate SQL-specific
/// workflows through these instead of assuming PostgreSQL semantics, so
/// non-SQL drivers (Redis, MongoDB, ...) can plug in without if/else spaghetti.
/// Default is all-false: drivers opt in explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DbCapabilities {
    /// Supports transactions (writes are auto-wrapped in BEGIN…COMMIT).
    pub transactions: bool,
    /// EXPLAIN ANALYZE (F7).
    pub explain_analyze: bool,
    /// Inline grid cell/row editing backed by primary keys.
    pub inline_row_editing: bool,
    /// Multi-statement scripts / run-all.
    pub multi_statement: bool,
    /// Foreign-key navigation.
    pub foreign_keys: bool,
    /// Destructive-SQL classification + confirm dialog.
    pub sql_guards: bool,
    /// F6 / Ctrl+X query cancellation (requires a live query canceller).
    pub cancel: bool,
    /// Server-side read-only enforcement exists (e.g. PostgreSQL's
    /// `default_transaction_read_only`). When false, RO mode relies on the
    /// app-side guard only — the UI shows a soft badge.
    pub server_read_only: bool,
    /// The connected instance is a replica/standby: the server rejects writes.
    pub replica: bool,
    /// SQL dialect used to generate inline-edit/insert SQL. `None` for
    /// non-SQL drivers (Redis, MongoDB) — inline editing requires `Some`.
    pub sql_dialect: Option<super::sqlgen::SqlDialect>,
}

impl DbCapabilities {
    /// Feature set of the PostgreSQL adapter.
    pub const POSTGRES: DbCapabilities = DbCapabilities {
        transactions: true,
        explain_analyze: true,
        inline_row_editing: true,
        multi_statement: true,
        foreign_keys: true,
        sql_guards: true,
        cancel: true,
        server_read_only: true,
        replica: false,
        sql_dialect: Some(super::sqlgen::SqlDialect::Postgres),
    };
}

pub trait Connection: Send + Sync {
    #[allow(dead_code)]
    fn driver_name(&self) -> &'static str;

    fn language(&self) -> QueryLanguage {
        QueryLanguage::Sql
    }

    fn capabilities(&self) -> DbCapabilities {
        DbCapabilities::default()
    }

    fn is_alive(&self) -> bool {
        true
    }

    fn query_canceller(&self) -> Option<Arc<dyn QueryCanceller>> {
        None
    }

    fn executor(&self) -> Option<Box<dyn QueryExecutor>> {
        None
    }

    fn browser(&self) -> Option<Box<dyn Browser>> {
        None
    }
}

#[async_trait]
pub trait QueryExecutor: Send {
    async fn query(&mut self, input: &str) -> DbResult<ResultView>;
}

#[async_trait]
pub trait Browser: Send {
    async fn children(&mut self, path: &[String]) -> DbResult<Vec<Node>>;

    async fn preview(&mut self, path: &[String], opts: &PreviewOptions) -> DbResult<QueryResult>;

    async fn describe(&mut self, path: &[String]) -> DbResult<ResultView>;

    fn sample_query(&self, path: &[String], limit: usize) -> DbResult<String>;
}
