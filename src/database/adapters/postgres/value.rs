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

    macro_rules! get_array {
        ($t:ty, $map:expr) => {{
            match row.try_get::<_, Option<Vec<Option<$t>>>>(col_i) {
                Ok(Some(values)) => Ok(Value::Array(
                    values
                        .into_iter()
                        .map(|opt| opt.map($map).unwrap_or(Value::Null))
                        .collect(),
                )),
                Ok(None) => Ok(Value::Null),
                Err(error) => Err(DbError::Internal(format!(
                    "decode {} row {} col {}: {}",
                    ty, row_i, col_i, error
                ))),
            }
        }};
    }

    match ty {
        // Scalars
        Type::BOOL => get!(bool, Value::Boolean),
        Type::CHAR => get!(i8, |v: i8| Value::String((v as u8 as char).to_string())),
        Type::INT2 => get!(i16, |v: i16| Value::Integer(v as i64)),
        Type::INT4 => get!(i32, |v: i32| Value::Integer(v as i64)),
        Type::INT8 => get!(i64, Value::Integer),
        Type::OID => get!(u32, |v: u32| Value::Integer(v as i64)),
        Type::FLOAT4 => get!(f32, |v: f32| Value::Float(v as f64)),
        Type::FLOAT8 => get!(f64, Value::Float),
        Type::NUMERIC => get!(rust_decimal::Decimal, |v: rust_decimal::Decimal| {
            Value::Decimal(v.to_string())
        }),
        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN => {
            get!(String, Value::String)
        }
        Type::JSON | Type::JSONB => {
            get!(serde_json::Value, |v: serde_json::Value| Value::Json(
                v.to_string()
            ))
        }
        Type::BYTEA => get!(Vec<u8>, Value::Binary),
        Type::UUID => get!(uuid::Uuid, |v: uuid::Uuid| Value::String(v.to_string())),
        Type::DATE => get!(chrono::NaiveDate, |v: chrono::NaiveDate| {
            Value::Date(v.to_string())
        }),
        Type::TIME => get!(chrono::NaiveTime, |v: chrono::NaiveTime| {
            Value::Time(v.to_string())
        }),
        Type::TIMESTAMP => get!(chrono::NaiveDateTime, |v: chrono::NaiveDateTime| {
            Value::DateTime(v.format("%Y-%m-%d %H:%M:%S%.f").to_string())
        }),
        Type::TIMESTAMPTZ => get!(
            chrono::DateTime<chrono::Utc>,
            |v: chrono::DateTime<chrono::Utc>| Value::DateTime(v.to_rfc3339())
        ),
        Type::INET => get!(cidr::IpInet, |v: cidr::IpInet| Value::String(v.to_string())),
        Type::CIDR => get!(cidr::IpCidr, |v: cidr::IpCidr| Value::String(v.to_string())),

        // Arrays (including NULL elements)
        Type::BOOL_ARRAY => get_array!(bool, Value::Boolean),
        Type::INT2_ARRAY => get_array!(i16, |v: i16| Value::Integer(v as i64)),
        Type::INT4_ARRAY => get_array!(i32, |v: i32| Value::Integer(v as i64)),
        Type::INT8_ARRAY => get_array!(i64, Value::Integer),
        Type::OID_ARRAY => get_array!(u32, |v: u32| Value::Integer(v as i64)),
        Type::FLOAT4_ARRAY => get_array!(f32, |v: f32| Value::Float(v as f64)),
        Type::FLOAT8_ARRAY => get_array!(f64, Value::Float),
        Type::NUMERIC_ARRAY => get_array!(rust_decimal::Decimal, |v: rust_decimal::Decimal| {
            Value::Decimal(v.to_string())
        }),
        Type::TEXT_ARRAY | Type::VARCHAR_ARRAY | Type::BPCHAR_ARRAY | Type::NAME_ARRAY => {
            get_array!(String, Value::String)
        }
        Type::JSON_ARRAY | Type::JSONB_ARRAY => {
            get_array!(serde_json::Value, |v: serde_json::Value| Value::Json(
                v.to_string()
            ))
        }
        Type::BYTEA_ARRAY => get_array!(Vec<u8>, Value::Binary),
        Type::UUID_ARRAY => get_array!(uuid::Uuid, |v: uuid::Uuid| Value::String(v.to_string())),
        Type::DATE_ARRAY => get_array!(chrono::NaiveDate, |v: chrono::NaiveDate| {
            Value::Date(v.to_string())
        }),
        Type::TIME_ARRAY => get_array!(chrono::NaiveTime, |v: chrono::NaiveTime| {
            Value::Time(v.to_string())
        }),
        Type::TIMESTAMP_ARRAY => get_array!(chrono::NaiveDateTime, |v: chrono::NaiveDateTime| {
            Value::DateTime(v.format("%Y-%m-%d %H:%M:%S%.f").to_string())
        }),
        Type::TIMESTAMPTZ_ARRAY => get_array!(
            chrono::DateTime<chrono::Utc>,
            |v: chrono::DateTime<chrono::Utc>| Value::DateTime(v.to_rfc3339())
        ),
        Type::INET_ARRAY => get_array!(cidr::IpInet, |v: cidr::IpInet| {
            Value::String(v.to_string())
        }),
        Type::CIDR_ARRAY => get_array!(cidr::IpCidr, |v: cidr::IpCidr| {
            Value::String(v.to_string())
        }),

        // Graceful fallback: try decoding as String (covers simple text-wire types),
        // otherwise report Unsupported without crashing the whole query.
        _ => match row.try_get::<_, Option<String>>(col_i) {
            Ok(Some(v)) => Ok(Value::String(v)),
            Ok(None) => Ok(Value::Null),
            Err(_) => Ok(Value::Unsupported {
                data_type: ty.name().to_string(),
            }),
        },
    }
}
