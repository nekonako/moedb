use std::error::Error;

use super::{QueryResult, TableRef};

pub trait TableReader {
    fn read_table(
        &mut self,
        table: &TableRef,
        limit: usize,
        offset: usize,
    ) -> Result<QueryResult, Box<dyn Error>>;
}
