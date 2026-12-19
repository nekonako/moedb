mod app;
mod config;
mod database;
mod event;
mod ui;
mod query_editor;
mod connections;
mod query_execution;

use crate::app::{App, Result};

fn main() -> Result<()> {
    App::new()?.run()
}
//
//
// use crate::database::ConnectionManager;
// use crate::database::adapters::postgres::PostgresConnector;
//
// fn main() -> Result<()> {
//     let config = config::load("config.toml")?;
//
//     let conn_name = "local";
//     let database = config
//         .databases
//         .get(conn_name)
//         .ok_or_else(|| "Connection 'local' not found")?
//         .clone();
//
//     let connector = PostgresConnector::new(database);
//
//     let mut manager = ConnectionManager::new();
//     manager.connect(conn_name, &connector).unwrap();
//
//     let connection = manager.get_mut("local").ok_or("Connection not found")?;
//
//     let executor = connection
//         .sql_executor()
//         .ok_or("SQL execution is not supported")?;
//
//     let result = executor.query(
//         r#"
//     SELECT
//         123456789.123456789::NUMERIC AS amount,
//         '{"name":"DBX","version":1}'::JSONB AS metadata,
//         '550e8400-e29b-41d4-a716-446655440000'::UUID AS id,
//         CURRENT_DATE AS today,
//         NOW() AS created_at,
//         decode('48656c6c6f', 'hex') AS payload
//     "#,
//     )?;
//
//     println!("{:?}", result.columns);
//
//     for row in result.rows {
//         println!("{:?}", row);
//     }
//
//     Ok(())
// }
