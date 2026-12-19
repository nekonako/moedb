use super::{error::DbResult, node::Node, value::QueryResult};
use async_trait::async_trait;

#[async_trait]
pub trait Browser: Send {
    async fn children(&mut self, path: &[String]) -> DbResult<Vec<Node>>;

    async fn preview(
        &mut self,
        path: &[String],
        limit: usize,
        offset: usize,
    ) -> DbResult<QueryResult>;
}
