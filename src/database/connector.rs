use crate::database::adapters::postgres::PostgresConnector;

use super::connection::Connection;

pub trait Connector {
    fn connect(&self) -> Result<Box<dyn Connection>, Box<dyn std::error::Error>>;
}

