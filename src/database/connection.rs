use super::{browser::Browser, executor::SqlExecutor};

pub trait Connection: Send + Sync {
    fn driver_name(&self) -> &'static str;

    fn executor(&self) -> Option<Box<dyn SqlExecutor>> {
        None
    }

    fn browser(&self) -> Option<Box<dyn Browser>> {
        None
    }
}
