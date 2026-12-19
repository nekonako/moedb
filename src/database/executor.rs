use super::error::DbResult;
use crate::state::ResultView;
use async_trait::async_trait;

/// Eksekusi query/command teks. SQL untuk relational,  
/// command-string untuk Redis/Mongo nanti.  
#[async_trait]
pub trait SqlExecutor: Send {
    async fn query(&mut self, input: &str) -> DbResult<ResultView>;
}
