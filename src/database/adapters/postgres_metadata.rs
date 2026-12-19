use crate::database::metadata::{Column, MetadataProvider, Relation, RelationKind, Schema};
use postgres::{Client, Error};

#[derive(Debug, Clone)]
pub struct PostgresSchema {
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct PostgresRelation {
    pub schema: String,
    pub name: String,
    pub kind: PostgresRelationKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostgresRelationKind {
    Table,
    View,
    MaterializedView,
    PartitionedTable,
    ForeignTable,
}

pub struct PostgresMetadata<'a> {
    client: &'a mut Client,
}

impl<'a> PostgresMetadata<'a> {
    pub fn new(client: &'a mut Client) -> Self {
        Self { client }
    }

    pub fn list_schemas(&mut self) -> Result<Vec<PostgresSchema>, Error> {
        let rows = self.client.query(
            "
            SELECT schema_name
            FROM information_schema.schemata
            WHERE schema_name NOT IN (
                'information_schema',
                'pg_catalog',
                'pg_toast'
            )
            AND schema_name NOT LIKE 'pg_temp_%'
            AND schema_name NOT LIKE 'pg_toast_temp_%'
            ORDER BY schema_name
            ",
            &[],
        )?;

        Ok(rows
            .into_iter()
            .map(|row| PostgresSchema {
                name: row.get("schema_name"),
            })
            .collect())
    }

    pub fn list_relations(&mut self, schema: &str) -> Result<Vec<PostgresRelation>, Error> {
        let rows = self.client.query(
            "
            SELECT
                n.nspname AS schema_name,
                c.relname AS relation_name,
                c.relkind AS relation_kind
            FROM pg_class c
            JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE n.nspname = $1
              AND c.relkind IN ('r', 'p', 'v', 'm', 'f')
            ORDER BY c.relname
            ",
            &[&schema],
        )?;

        Ok(rows
            .into_iter()
            .map(|row| {
                let kind = match row.get::<_, i8>("relation_kind") as u8 {
                    b'r' => PostgresRelationKind::Table,
                    b'p' => PostgresRelationKind::PartitionedTable,
                    b'v' => PostgresRelationKind::View,
                    b'm' => PostgresRelationKind::MaterializedView,
                    b'f' => PostgresRelationKind::ForeignTable,
                    _ => unreachable!(),
                };

                PostgresRelation {
                    schema: row.get("schema_name"),
                    name: row.get("relation_name"),
                    kind,
                }
            })
            .collect())
    }
}

impl MetadataProvider for PostgresMetadata<'_> {
    fn list_schemas(&mut self) -> Result<Vec<Schema>, Box<dyn std::error::Error>> {
        let schemas = PostgresMetadata::list_schemas(self)?;

        Ok(schemas
            .into_iter()
            .map(|schema| Schema { name: schema.name })
            .collect())
    }

    fn list_relations(
        &mut self,
        schema: &str,
    ) -> Result<Vec<Relation>, Box<dyn std::error::Error>> {
        let relations = PostgresMetadata::list_relations(self, schema)?;

        Ok(relations
            .into_iter()
            .map(|relation| Relation {
                schema: relation.schema,
                name: relation.name,
                kind: match relation.kind {
                    PostgresRelationKind::Table => RelationKind::Table,
                    PostgresRelationKind::View => RelationKind::View,
                    PostgresRelationKind::MaterializedView => RelationKind::MaterializedView,
                    PostgresRelationKind::PartitionedTable => RelationKind::PartitionedTable,
                    PostgresRelationKind::ForeignTable => RelationKind::ForeignTable,
                },
            })
            .collect())
    }

    fn list_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<Column>, Box<dyn std::error::Error>> {
        let rows = self.client.query(
            r#"
        SELECT
            c.column_name,
            c.data_type,
            c.is_nullable = 'YES' AS nullable,
            EXISTS (
                SELECT 1
                FROM information_schema.key_column_usage kcu
                JOIN information_schema.table_constraints tc
                    ON tc.constraint_name = kcu.constraint_name
                    AND tc.constraint_schema = kcu.constraint_schema
                    AND tc.table_name = kcu.table_name
                WHERE tc.constraint_type = 'PRIMARY KEY'
                    AND kcu.table_schema = c.table_schema
                    AND kcu.table_name = c.table_name
                    AND kcu.column_name = c.column_name
            ) AS primary_key
        FROM information_schema.columns c
        WHERE c.table_schema = $1
            AND c.table_name = $2
        ORDER BY c.ordinal_position
        "#,
            &[&schema, &relation],
        )?;

        Ok(rows
            .into_iter()
            .map(|row| Column {
                name: row.get("column_name"),
                data_type: row.get("data_type"),
                nullable: row.get("nullable"),
                primary_key: row.get("primary_key"),
            })
            .collect())
    }
}


