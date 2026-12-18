#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Boolean(bool),
    Integer(i64),
    Float(f64),
    Decimal(String),
    String(String),
    Json(String),
    Binary(Vec<u8>),
}

#[derive(Debug, Clone)]
pub struct Column {
    pub name: String,
    pub data_type: Option<String>,
    pub nullable: Option<bool>,
}
