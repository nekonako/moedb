use std::fmt;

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

#[derive(Debug, Clone)]
pub struct Column {
    pub name: String,
    pub data_type: Option<String>,
    pub nullable: Option<bool>,
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => write!(f, "NULL"),

            Self::Boolean(value) => write!(f, "{value}"),

            Self::Integer(value) => write!(f, "{value}"),
            Self::Float(value) => write!(f, "{value}"),
            Self::Decimal(value) => write!(f, "{value}"),

            Self::String(value)
            | Self::Json(value)
            | Self::Date(value)
            | Self::Time(value)
            | Self::DateTime(value) => write!(f, "{value}"),

            Self::Binary(value) => {
                write!(f, "<binary {} bytes>", value.len())
            }

            Self::Array(values) => {
                write!(f, "[")?;

                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }

                    write!(f, "{value}")?;
                }

                write!(f, "]")
            }

            Self::Unsupported { data_type } => {
                write!(f, "<unsupported: {data_type}>")
            }
        }
    }
}

impl Value {
    pub fn display_value(&self) -> String {
        self.to_string()
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    pub fn is_unsupported(&self) -> bool {
        matches!(self, Self::Unsupported { .. })
    }
}
