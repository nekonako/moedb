use std::error::Error;

use crate::database::value::Value;
use postgres::{
    Row,
    types::{FromSql, Type},
};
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

        _ => {
            // Unsupported type
            None
        }
    };

    Ok(value.unwrap_or(Value::Null))
}
