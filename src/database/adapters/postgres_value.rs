use crate::database::value::Value;
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use cidr::{IpCidr, IpInet};
use postgres::{Row, types::Type};
use uuid::Uuid;

pub fn decode_value(row: &Row, index: usize) -> Result<Value, postgres::Error> {
    let ty = row.columns()[index].type_();

    let value = match *ty {
        Type::INT2 => row
            .try_get::<_, Option<i16>>(index)?
            .map(|v| Value::Integer(v as i64)),

        Type::INT4 => row
            .try_get::<_, Option<i32>>(index)?
            .map(|v| Value::Integer(v as i64)),

        Type::INT8 => row.try_get::<_, Option<i64>>(index)?.map(Value::Integer),

        Type::FLOAT4 => row
            .try_get::<_, Option<f32>>(index)?
            .map(|v| Value::Float(v as f64)),

        Type::FLOAT8 => row.try_get::<_, Option<f64>>(index)?.map(Value::Float),

        Type::BOOL => row.try_get::<_, Option<bool>>(index)?.map(Value::Boolean),

        Type::JSON | Type::JSONB => row
            .try_get::<_, Option<serde_json::Value>>(index)?
            .map(|v| Value::Json(v.to_string())),

        Type::BYTEA => row.try_get::<_, Option<Vec<u8>>>(index)?.map(Value::Binary),

        Type::UUID => row
            .try_get::<_, Option<Uuid>>(index)?
            .map(|v| Value::String(v.to_string())),

        Type::TEXT | Type::VARCHAR | Type::BPCHAR => {
            row.try_get::<_, Option<String>>(index)?.map(Value::String)
        }
        Type::DATE => row
            .try_get::<_, Option<NaiveDate>>(index)?
            .map(|v| Value::String(v.to_string())),

        Type::TIME => row
            .try_get::<_, Option<NaiveTime>>(index)?
            .map(|v| Value::String(v.to_string())),

        Type::TIMESTAMP => row
            .try_get::<_, Option<NaiveDateTime>>(index)?
            .map(|v| Value::String(v.to_string())),

        Type::TIMESTAMPTZ => row
            .try_get::<_, Option<DateTime<Utc>>>(index)?
            .map(|v| Value::String(v.to_rfc3339())),

        Type::INET => row
            .try_get::<_, Option<IpInet>>(index)?
            .map(|v| Value::String(v.to_string())),

        Type::CIDR => row
            .try_get::<_, Option<IpCidr>>(index)?
            .map(|v| Value::String(v.to_string())),

        _ => {
            return Ok(Value::Unsupported {
                data_type: ty.name().to_string(),
            });
        }
    };

    Ok(value.unwrap_or(Value::Null))
}

pub fn is_native_supported(ty: &Type) -> bool {
    matches!(
        *ty,
        Type::BOOL
            | Type::INT2
            | Type::INT4
            | Type::INT8
            | Type::FLOAT4
            | Type::FLOAT8
            | Type::TEXT
            | Type::VARCHAR
            | Type::BPCHAR
            | Type::JSON
            | Type::JSONB
            | Type::BYTEA
            | Type::UUID
            | Type::DATE
            | Type::TIME
            | Type::TIMESTAMP
            | Type::TIMESTAMPTZ
            | Type::INET
            | Type::CIDR
    )
}
