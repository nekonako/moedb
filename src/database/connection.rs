use crate::database::MetadataProvider;

use super::{Capabilities, sql::SqlExecutor};

pub trait Connection {
    fn capabilities(&self) -> &Capabilities;

    fn sql_executor(&mut self) -> Option<&mut dyn SqlExecutor>;

    fn metadata_provider(&mut self) -> Option<&mut dyn MetadataProvider> {
        None
    }
}
