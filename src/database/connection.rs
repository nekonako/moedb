use crate::database::MetadataProvider;

use super::{
    Capabilities,
    sql::SqlExecutor,
    table_reader::TableReader,
};

pub trait Connection {
    fn capabilities(&self) -> &Capabilities;

    fn sql_executor(&mut self) -> Option<&mut dyn SqlExecutor>;

    fn metadata_provider(&mut self) -> Option<&mut dyn MetadataProvider> {
        None
    }

    fn table_reader(&mut self) -> Option<&mut dyn TableReader> {
        None
    }
}
