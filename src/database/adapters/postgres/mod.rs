mod browser;
mod executor;
pub mod projection;
pub mod sql_split;
mod value;

use futures::future::BoxFuture;
use std::sync::Arc;
use std::time::Duration;
use tokio_postgres::{CancelToken, NoTls};

use crate::config::PgParams;
use crate::database::{
    browser::Browser,
    connection::{Connection, DbCapabilities, QueryCanceller},
    error::{DbError, DbResult},
    executor::QueryExecutor,
    language::QueryLanguage,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

pub struct PostgresConnection {
    client: Arc<tokio_postgres::Client>,
    /// Detected via `pg_is_in_recovery()` at connect time (true = replica/standby).
    replica: bool,
}

struct PostgresCanceller {
    token: CancelToken,
}

impl QueryCanceller for PostgresCanceller {
    fn cancel(&self) -> BoxFuture<'static, DbResult<()>> {
        let token = self.token.clone();
        Box::pin(async move {
            token
                .cancel_query(NoTls)
                .await
                .map_err(|e| DbError::Internal(format!("cancel failed: {e}")))
        })
    }
}

pub async fn connect(cfg: &PgParams) -> DbResult<Box<dyn Connection>> {
    let pg_config = tokio_postgres::Config::new()
        .host(&cfg.host)
        .port(cfg.port)
        .dbname(&cfg.db_name)
        .user(&cfg.username)
        .password(&cfg.password)
        .clone();

    let (client, connection) = tokio::time::timeout(CONNECT_TIMEOUT, pg_config.connect(NoTls))
        .await
        .map_err(|_| {
            DbError::Connection(format!(
                "connection timed out after {}s ({}:{})",
                CONNECT_TIMEOUT.as_secs(),
                cfg.host,
                cfg.port
            ))
        })?
        .map_err(|e| {
            let is_auth = e
                .as_db_error()
                .map(|d| matches!(d.code().code(), "28000" | "28P01"))
                .unwrap_or_else(|| e.to_string().to_ascii_lowercase().contains("password"));

            if is_auth {
                DbError::Auth(e.to_string())
            } else {
                DbError::Connection(e.to_string())
            }
        })?;

    tokio::spawn(async move {
        if let Err(e) = connection.await {
            tracing::error!("postgres connection closed: {e}");
        }
    });

    // Detect replica/standby: the server rejects writes there, so the UI can
    // pin such connections to read-only mode.
    let replica = match client.query_one("SELECT pg_is_in_recovery()", &[]).await {
        Ok(row) => row.try_get::<_, bool>(0).unwrap_or(false),
        Err(err) => {
            tracing::warn!("pg_is_in_recovery() check failed (assuming primary): {err}");
            false
        }
    };

    Ok(Box::new(PostgresConnection {
        client: Arc::new(client),
        replica,
    }))
}

impl Connection for PostgresConnection {
    fn driver_name(&self) -> &'static str {
        "PostgreSQL"
    }

    fn language(&self) -> QueryLanguage {
        QueryLanguage::Sql
    }

    fn capabilities(&self) -> DbCapabilities {
        DbCapabilities {
            replica: self.replica,
            ..DbCapabilities::POSTGRES
        }
    }

    fn is_alive(&self) -> bool {
        !self.client.is_closed()
    }

    fn query_canceller(&self) -> Option<Arc<dyn QueryCanceller>> {
        Some(Arc::new(PostgresCanceller {
            token: self.client.cancel_token(),
        }))
    }

    fn executor(&self) -> Option<Box<dyn QueryExecutor>> {
        Some(Box::new(executor::PostgresExecutor {
            client: Arc::clone(&self.client),
        }))
    }

    fn browser(&self) -> Option<Box<dyn Browser>> {
        Some(Box::new(browser::PostgresBrowser {
            client: Arc::clone(&self.client),
        }))
    }
}

pub(super) fn map_err(e: tokio_postgres::Error) -> DbError {
    if e.is_closed() {
        return DbError::Connection("connection closed — press C to reconnect".into());
    }
    if let Some(db) = e.as_db_error() {
        if db.code().code() == "57014" {
            return DbError::Cancelled;
        }
        let position = match db.position() {
            Some(tokio_postgres::error::ErrorPosition::Original(p)) => Some(*p as usize),
            _ => None,
        };
        return DbError::Query {
            message: db.message().to_string(),
            position,
            code: Some(db.code().code().to_string()),
            detail: db.detail().map(|s| s.to_string()),
            hint: db.hint().map(|s| s.to_string()),
        };
    }
    DbError::Query {
        message: e.to_string(),
        position: None,
        code: None,
        detail: None,
        hint: None,
    }
}
