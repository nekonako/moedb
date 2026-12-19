use super::postgres_metadata::PostgresMetadata;

use crate::config::Database;
use crate::database::adapters::postgres_metadata::PostgresRelationKind;
use crate::database::adapters::postgres_projection::build_select_query;
use crate::database::adapters::postgres_value::decode_value;
use crate::database::sql::{DatabaseResult, QueryResult, SqlExecutor};
use crate::database::value::Column;
use crate::database::{Capabilities, Connection, Connector, TableRef};
use crate::database::{MetadataProvider, TableReader};

use postgres::{Client, NoTls};

pub struct PostgresConnector {
    config: Database,
}

impl PostgresConnector {
    pub fn new(config: Database) -> Self {
        Self { config }
    }

    pub fn connect_postgres(&self) -> Result<PostgresConnection, postgres::Error> {
        let client = Client::connect(
            &format!(
                "host={} port={} dbname={} user={} password={}",
                self.config.host,
                self.config.port,
                self.config.db_name,
                self.config.username,
                self.config.password,
            ),
            NoTls,
        )?;

        Ok(PostgresConnection {
            client,
            capabilities: Capabilities {
                sql: true,
                transactions: true,
                schemas: true,
                tables: true,
                views: true,
                indexes: true,
            },
        })
    }
}

pub struct PostgresConnection {
    client: Client,
    capabilities: Capabilities,
}

impl PostgresConnection {
    pub fn metadata(&mut self) -> PostgresMetadata<'_> {
        PostgresMetadata::new(&mut self.client)
    }

    /// Fetch one page of table data.
    ///
    /// Fetches one additional row to detect the next page.
    pub fn query_table(
        &mut self,
        table: &TableRef,
        limit: usize,
        offset: usize,
    ) -> Result<QueryResult, Box<dyn std::error::Error>> {
        let columns = self.metadata().list_columns(&table.schema, &table.name)?;

        let sql = build_select_query(table, &columns, limit.max(1).saturating_add(1), offset);

        Ok(SqlExecutor::query(self, &sql)?)
    }
}

impl MetadataProvider for PostgresConnection {
    fn list_schemas(&mut self) -> Result<Vec<crate::database::Schema>, Box<dyn std::error::Error>> {
        Ok(self
            .metadata()
            .list_schemas()?
            .into_iter()
            .map(|schema| crate::database::Schema { name: schema.name })
            .collect())
    }

    fn list_relations(
        &mut self,
        schema: &str,
    ) -> Result<Vec<crate::database::Relation>, Box<dyn std::error::Error>> {
        Ok(self
            .metadata()
            .list_relations(schema)?
            .into_iter()
            .map(|relation| crate::database::Relation {
                schema: relation.schema,
                name: relation.name,
                kind: match relation.kind {
                    PostgresRelationKind::Table => crate::database::RelationKind::Table,
                    PostgresRelationKind::View => crate::database::RelationKind::View,
                    PostgresRelationKind::MaterializedView => {
                        crate::database::RelationKind::MaterializedView
                    }
                    PostgresRelationKind::PartitionedTable => {
                        crate::database::RelationKind::PartitionedTable
                    }
                    PostgresRelationKind::ForeignTable => {
                        crate::database::RelationKind::ForeignTable
                    }
                },
            })
            .collect())
    }

    fn list_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<crate::database::metadata::Column>, Box<dyn std::error::Error>> {
        Ok(self.metadata().list_columns(schema, relation)?)
    }
}

impl Connection for PostgresConnection {
    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn sql_executor(&mut self) -> Option<&mut dyn SqlExecutor> {
        Some(self)
    }

    fn metadata_provider(&mut self) -> Option<&mut dyn MetadataProvider> {
        Some(self)
    }

    fn table_reader(&mut self) -> Option<&mut dyn TableReader> {
        Some(self)
    }
}

impl Connector for PostgresConnector {
    fn connect(&self) -> Result<Box<dyn Connection>, Box<dyn std::error::Error>> {
        Ok(Box::new(self.connect_postgres()?))
    }
}

impl SqlExecutor for PostgresConnection {
    fn query(&mut self, sql: &str) -> DatabaseResult<QueryResult> {
        let statement = self.client.prepare(sql)?;

        let columns = statement.columns();

        // Command without result set: INSERT, UPDATE, DELETE, DDL, etc.
        if columns.is_empty() {
            let affected_rows = self.client.execute(&statement, &[])?;

            return Ok(QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                affected_rows,
            });
        }

        // Statement returning rows: SELECT, RETURNING, etc.
        let result_columns = columns
            .iter()
            .map(|column| Column {
                name: column.name().to_string(),
                data_type: Some(column.type_().name().to_string()),
                nullable: None,
            })
            .collect();

        let rows = self.client.query(&statement, &[])?;

        let mut result_rows = Vec::with_capacity(rows.len());

        for row in &rows {
            let mut values = Vec::with_capacity(row.len());

            for index in 0..row.len() {
                values.push(decode_value(row, index)?);
            }

            result_rows.push(values);
        }

        Ok(QueryResult {
            columns: result_columns,
            affected_rows: rows.len() as u64,
            rows: result_rows,
        })
    }

    fn execute(&mut self, sql: &str) -> DatabaseResult<u64> {
        Ok(self.client.execute(sql, &[])?)
    }
}

impl TableReader for PostgresConnection {
    fn read_table(
        &mut self,
        table: &TableRef,
        limit: usize,
        offset: usize,
    ) -> Result<QueryResult, Box<dyn std::error::Error>> {
        self.query_table(table, limit, offset)
    }
}
