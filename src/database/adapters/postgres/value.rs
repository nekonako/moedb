use crate::database::{DbError, DbResult, Value};
use tokio_postgres::{Row, types::Type};

pub fn decode_value(row: &Row, row_i: usize, col_i: usize) -> DbResult<Value> {
    let ty = row.columns()[col_i].type_().clone();

    macro_rules! get {
        ($t:ty, $map:expr) => {{
            match row.try_get::<_, Option<$t>>(col_i) {
                Ok(Some(value)) => Ok($map(value)),
                Ok(None) => Ok(Value::Null),
                Err(error) => Err(DbError::Internal(format!(
                    "decode {} row {} col {}: {}",
                    ty, row_i, col_i, error
                ))),
            }
        }};
    }

    match ty {
        Type::BOOL => get!(bool, |v: bool| Value::Boolean(v)),

        Type::INT2 => get!(i16, |v: i16| Value::Integer(v as i64)),
        Type::INT4 => get!(i32, |v: i32| Value::Integer(v as i64)),
        Type::INT8 => get!(i64, |v: i64| Value::Integer(v)),

        Type::FLOAT4 => get!(f32, |v: f32| Value::Float(v as f64)),
        Type::FLOAT8 => get!(f64, |v: f64| Value::Float(v)),

        Type::NUMERIC => get!(rust_decimal::Decimal, |v: rust_decimal::Decimal| {
            Value::Decimal(v.to_string())
        }),

        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME => {
            get!(String, |v: String| Value::String(v))
        }

        Type::JSON | Type::JSONB => {
            get!(serde_json::Value, |v: serde_json::Value| {
                Value::Json(v.to_string())
            })
        }

        Type::BYTEA => get!(Vec<u8>, |v: Vec<u8>| Value::Binary(v)),

        Type::UUID => get!(uuid::Uuid, |v: uuid::Uuid| { Value::String(v.to_string()) }),

        Type::OID => get!(u32, |v: u32| Value::Integer(v as i64)),

        Type::DATE => get!(chrono::NaiveDate, |v: chrono::NaiveDate| {
            Value::Date(v.to_string())
        }),

        Type::TIME => get!(chrono::NaiveTime, |v: chrono::NaiveTime| {
            Value::DateTime(v.to_string())
        }),

        Type::TIMESTAMP => {
            get!(chrono::NaiveDateTime, |v: chrono::NaiveDateTime| {
                Value::String(v.to_string())
            })
        }

        Type::TIMESTAMPTZ => {
            get!(chrono::DateTime<chrono::Utc>, |v: chrono::DateTime<
                chrono::Utc,
            >| {
                Value::String(v.to_rfc3339())
            })
        }

        Type::INET => get!(cidr::IpInet, |v: cidr::IpInet| {
            Value::String(v.to_string())
        }),

        Type::CIDR => get!(cidr::IpCidr, |v: cidr::IpCidr| {
            Value::String(v.to_string())
        }),

        _ => Ok(Value::Unsupported {
            data_type: ty.name().to_string(),
        }),
    }
}
