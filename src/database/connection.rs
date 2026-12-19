use super::{
    browser::PreviewOptions,
    error::DbResult,
    language::QueryLanguage,
    node::Node,
    result_view::ResultView,
    value::QueryResult,
};
use async_trait::async_trait;
use futures::future::BoxFuture;
use std::sync::Arc;

pub trait QueryCanceller: Send + Sync {
    fn cancel(&self) -> BoxFuture<'static, DbResult<()>>;
}

pub trait Connection: Send + Sync {
    #[allow(dead_code)]
    fn driver_name(&self) -> &'static str;

    fn language(&self) -> QueryLanguage {
        QueryLanguage::Sql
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
