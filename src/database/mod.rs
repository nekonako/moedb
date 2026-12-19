pub mod adapters;
pub mod browser;
pub mod connection;
pub mod error;
pub mod executor;
pub mod node;
pub mod value;

pub use connection::Connection;
pub use error::{DbError, DbResult};
pub use node::{Node, NodeKind};
pub use value::{QueryResult, Value};

use crate::config::DatabaseConfig;
use futures::future::BoxFuture;

pub fn connect(cfg: &DatabaseConfig) -> BoxFuture<'_, DbResult<Box<dyn Connection>>> {
    match cfg {
        DatabaseConfig::Postgres(params) => {
            let params = params.clone();
            Box::pin(async move { adapters::postgres::connect(&params).await })
        }
    }
}
