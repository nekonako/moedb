use std::error::Error;

use super::value::{Column, Value};

pub type DatabaseResult<T> = Result<T, Box<dyn Error>>;

#[derive(Debug, Clone)]
pub struct QueryResult {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Value>>,
    pub affected_rows: u64,
}

pub trait SqlExecutor {
    fn query(&mut self, sql: &str) -> DatabaseResult<QueryResult>;

    fn execute(&mut self, sql: &str) -> DatabaseResult<u64>;
}
