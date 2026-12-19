mod browser;
mod executor;
mod value;

use std::sync::Arc;
use tokio_postgres::NoTls;

use crate::config::PgParams;
use crate::database::{
    browser::Browser,
    connection::Connection,
    error::{DbError, DbResult},
    executor::SqlExecutor,
};

pub struct PostgresConnection {
    client: Arc<tokio_postgres::Client>,
}

pub async fn connect(cfg: &PgParams) -> DbResult<Box<dyn Connection>> {
    let pg_config = tokio_postgres::Config::new()
        .host(&cfg.host)
        .port(cfg.port)
        .dbname(&cfg.db_name)
        .user(&cfg.username)
        .password(&cfg.password)
        .clone();

    let (client, connection) = pg_config.connect(NoTls).await.map_err(|e| {
        let is_auth = e
            .as_db_error()
            .map(|d| matches!(d.code().code(), "28000" | "28P01"))
            .unwrap_or_else(|| e.to_string().contains("password"));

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

    Ok(Box::new(PostgresConnection {
        client: Arc::new(client),
    }))
}

impl Connection for PostgresConnection {
    fn driver_name(&self) -> &'static str {
        "PostgreSQL"
    }

    fn executor(&self) -> Option<Box<dyn SqlExecutor>> {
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
