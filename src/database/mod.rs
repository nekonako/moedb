pub mod adapters;
pub mod browser;
pub mod connection;
pub mod error;
pub mod executor;
pub mod export;
pub mod language;
pub mod node;
pub mod result_view;
pub mod sql_safety;
pub mod sqlgen;
pub mod value;

pub use browser::{PreviewOptions, SortDir};
pub use connection::{Connection, DbCapabilities};
pub use error::{DbError, DbResult};
pub use language::QueryLanguage;
pub use node::{Node, NodeKind};
pub use result_view::ResultView;
pub use value::{ForeignKeyRef, QueryResult, Value};

use crate::config::DatabaseConfig;
use futures::future::BoxFuture;

pub fn connect(cfg: &DatabaseConfig) -> BoxFuture<'_, DbResult<Box<dyn Connection>>> {
    match cfg {
        DatabaseConfig::Postgres(params) => {
            let params = params.clone();
            Box::pin(async move { adapters::postgres::connect(&params).await })
        }
        DatabaseConfig::Redis(params) => {
            let params = params.clone();
            Box::pin(async move { adapters::redis::RedisConnection::connect(&params).await })
        }
        DatabaseConfig::Mongo(params) => {
            let params = params.clone();
            Box::pin(async move { adapters::mongo::MongoConnection::connect(&params).await })
        }
        DatabaseConfig::Mysql(params) => {
            let params = params.clone();
            Box::pin(async move { adapters::mysql::MySqlConnection::connect(&params).await })
        }
        DatabaseConfig::Sqlite(params) => {
            let params = params.clone();
            Box::pin(async move { adapters::sqlite::SqliteConnection::connect(&params).await })
        }
    }
}
