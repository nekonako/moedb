use std::error::Error;

use crate::config::Database;

use super::Connector;
use super::adapters::postgres::PostgresConnector;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatabaseDriver {
    PostgreSQL,
}

impl TryFrom<&str> for DatabaseDriver {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "postgres" => Ok(Self::PostgreSQL),
            _ => Err(format!("Unsupported database driver: {value}")),
        }
    }
}

pub fn create_connector(
    database: Database,
) -> Result<Box<dyn Connector>, Box<dyn Error>> {
    let driver = DatabaseDriver::try_from(database.driver.as_str())?;

    match driver {
        DatabaseDriver::PostgreSQL => {
            Ok(Box::new(PostgresConnector::new(database)))
        }
    }
}


