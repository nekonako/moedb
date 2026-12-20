use std::fmt;

#[derive(Debug, Clone)]
pub struct Column {
    pub name: String,
    pub data_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignKeyRef {
    pub column: String,
    pub ref_schema: String,
    pub ref_table: String,
    pub ref_column: String,
}

#[derive(Debug, Clone)]
pub struct QueryResult {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Value>>,
    #[allow(dead_code)]
    pub affected_rows: u64,
    pub has_more: bool,
    pub primary_keys: Vec<String>,
    pub foreign_keys: Vec<ForeignKeyRef>,
}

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
    Date(String),
    Time(String),
    DateTime(String),
    Array(Vec<Value>),
    Unsupported { data_type: String },
}

impl Value {
    /// Detailed, human-friendly text representation (pretty-prints JSON when valid).
    pub fn to_pretty_string(&self) -> String {
        match self {
            Self::Json(raw) => serde_json::from_str::<serde_json::Value>(raw)
                .and_then(|v| serde_json::to_string_pretty(&v))
                .unwrap_or_else(|_| raw.clone()),
            Self::Binary(bytes) => {
                let preview_len = bytes.len().min(64);
                let hex = bytes[..preview_len]
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                if bytes.len() > preview_len {
                    format!("<binary {} bytes>\n{hex} …", bytes.len())
                } else {
                    format!("<binary {} bytes>\n{hex}", bytes.len())
                }
            }
            Self::Array(values) => {
                let items: Vec<String> = values.iter().map(Self::to_pretty_string).collect();
                format!("[\n  {}\n]", items.join(",\n  ").replace('\n', "\n  "))
            }
            other => other.to_string(),
        }
    }

    /// Convert to a `serde_json::Value` for JSON export and row inspection.
    pub fn to_json_value(&self) -> serde_json::Value {
        match self {
            Self::Null => serde_json::Value::Null,
            Self::Boolean(b) => serde_json::Value::Bool(*b),
            Self::Integer(n) => serde_json::Value::Number((*n).into()),
            Self::Float(f) => serde_json::Number::from_f64(*f)
                .map(serde_json::Value::Number)
                .unwrap_or_else(|| serde_json::Value::String(f.to_string())),
            Self::Decimal(d) => serde_json::Value::String(d.clone()),
            Self::String(s) | Self::Date(s) | Self::Time(s) | Self::DateTime(s) => {
                serde_json::Value::String(s.clone())
            }
            Self::Json(raw) => {
                serde_json::from_str(raw).unwrap_or_else(|_| serde_json::Value::String(raw.clone()))
            }
            Self::Binary(bytes) => {
                serde_json::Value::String(format!("<binary {} bytes>", bytes.len()))
            }
            Self::Array(items) => {
                serde_json::Value::Array(items.iter().map(Self::to_json_value).collect())
            }
            Self::Unsupported { data_type } => {
                serde_json::Value::String(format!("<unsupported: {data_type}>"))
            }
        }
    }

    /// Raw string representation suitable for CSV export (NULL becomes empty string).
    pub fn to_csv_string(&self) -> String {
        match self {
            Self::Null => String::new(),
            other => other.to_string(),
        }
    }

    /// Format as a safe SQL literal for generated WHERE clauses (FK jump, UPDATE/DELETE).
    pub fn to_sql_literal(&self) -> String {
        match self {
            Self::Null => "NULL".to_string(),
            Self::Boolean(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
            Self::Integer(n) => n.to_string(),
            Self::Float(f) => f.to_string(),
            Self::Decimal(d) => d.clone(),
            other => format!("'{}'", other.to_string().replace('\'', "''")),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => write!(f, "NULL"),
            Self::Boolean(v) => write!(f, "{v}"),
            Self::Integer(v) => write!(f, "{v}"),
            Self::Float(v) => write!(f, "{v}"),
            Self::Decimal(v) => write!(f, "{v}"),
            Self::String(v) | Self::Json(v) | Self::Date(v) | Self::Time(v) | Self::DateTime(v) => {
                write!(f, "{v}")
            }
            Self::Binary(v) => write!(f, "<binary {} bytes>", v.len()),
            Self::Array(values) => {
                write!(f, "[")?;
                for (i, v) in values.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{v}")?;
                }
                write!(f, "]")
            }
            Self::Unsupported { data_type } => write!(f, "<unsupported: {data_type}>"),
        }
    }
}
