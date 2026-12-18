#[derive(Debug, Clone)]
pub struct Schema {
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Relation {
    pub schema: String,
    pub name: String,
    pub kind: RelationKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationKind {
    Table,
    View,
    MaterializedView,
    PartitionedTable,
    ForeignTable,
}

#[derive(Debug, Clone)]
pub struct Column {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub primary_key: bool,
}

pub trait MetadataProvider {
    fn list_schemas(&mut self) -> Result<Vec<Schema>, Box<dyn std::error::Error>>;

    fn list_relations(&mut self, schema: &str)
    -> Result<Vec<Relation>, Box<dyn std::error::Error>>;

    fn list_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<Column>, Box<dyn std::error::Error>>;
}
