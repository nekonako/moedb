use crate::database::{DbError, DbResult, Value};
use tokio_postgres::{
    Row,
    types::{FromSql, Type},
};

/// Pass-through decoder for types that `postgres-types` has no Rust mapping
/// for (`money`, `interval`, ...). The extended query protocol returns all
/// result columns in binary format, so we receive the raw bytes and decode
/// them by hand.
struct RawBytes<'a>(&'a [u8]);

impl<'a> FromSql<'a> for RawBytes<'a> {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
        Ok(RawBytes(raw))
    }

    fn accepts(_: &Type) -> bool {
        true
    }
}

/// `money` binary representation is an `int64` count of the currency's
/// smallest unit (cents). Render it as a plain decimal so the grid can sort
/// and copy it like any other numeric value.
fn money_value(bytes: &[u8]) -> Value {
    let cents = if bytes.len() >= 8 {
        i64::from_be_bytes(bytes[..8].try_into().expect("slice of 8"))
    } else {
        return Value::Unsupported {
            data_type: "money".to_string(),
        };
    };
    let scaled = rust_decimal::Decimal::from(cents) / rust_decimal::Decimal::from(100);
    Value::Decimal(scaled.to_string())
}

/// `interval` binary representation is `int64 time` (microseconds),
/// `int32 day`, `int32 month` (PostgreSQL >= 9.x wire layout).
fn interval_value(bytes: &[u8]) -> Value {
    if bytes.len() < 16 {
        return Value::Unsupported {
            data_type: "interval".to_string(),
        };
    }
    let time_us = i64::from_be_bytes(bytes[..8].try_into().expect("slice of 8"));
    let days = i32::from_be_bytes(bytes[8..12].try_into().expect("slice of 4"));
    let months = i32::from_be_bytes(bytes[12..16].try_into().expect("slice of 4"));
    Value::String(format_interval(time_us, days, months))
}

/// Format an interval the way PostgreSQL does, e.g. `1 year 2 mons 3 days
/// 04:05:06`. Truncating division keeps the sign consistent across all
/// components of negative intervals.
pub fn format_interval(time_us: i64, days: i32, months: i32) -> String {
    let mut parts: Vec<String> = Vec::new();

    let years = months / 12;
    let rem_months = months % 12;
    if years != 0 {
        parts.push(format!(
            "{years} {}{}",
            "year",
            if years.abs() == 1 { "" } else { "s" }
        ));
    }
    if rem_months != 0 {
        parts.push(format!(
            "{rem_months} {}{}",
            "mon",
            if rem_months.abs() == 1 { "" } else { "s" }
        ));
    }
    if days != 0 {
        parts.push(format!(
            "{days} {}{}",
            "day",
            if days.abs() == 1 { "" } else { "s" }
        ));
    }

    let abs_us = time_us.unsigned_abs();
    let has_time = time_us != 0;
    // Zero intervals render as `00:00:00`, and the time part is omitted when
    // it is exactly zero but other (day/month) components are present.
    if has_time || parts.is_empty() {
        let hours = abs_us / 3_600_000_000;
        let minutes = (abs_us / 60_000_000) % 60;
        let seconds = (abs_us / 1_000_000) % 60;
        let micros = abs_us % 1_000_000;
        let mut clock = format!(
            "{}{:02}:{:02}:{:02}",
            if time_us < 0 { "-" } else { "" },
            hours,
            minutes,
            seconds
        );
        if micros != 0 {
            clock = format!("{clock}.{:06}", micros)
                .trim_end_matches('0')
                .to_string();
        }
        parts.push(clock);
    }

    parts.join(" ")
}

/// Decode the binary array wire format produced for `money[]` / `interval[]`
/// (and any other array type) into a `Value::Array`.
fn raw_array_value(bytes: &[u8], type_name: &str, elem: fn(&[u8]) -> Value) -> Value {
    // Header: i32 ndim, i32 hasnull, i32 elem_oid, then ndim * (i32 size, i32 lower).
    if bytes.len() < 20 {
        return Value::Unsupported {
            data_type: type_name.to_string(),
        };
    }
    let ndim = i32::from_be_bytes(bytes[..4].try_into().expect("slice of 4"));
    if ndim != 1 {
        return Value::Unsupported {
            data_type: type_name.to_string(),
        };
    }

    let mut out = Vec::new();
    let mut pos = 20usize;
    while pos + 4 <= bytes.len() {
        let elem_len = i32::from_be_bytes(bytes[pos..pos + 4].try_into().expect("slice of 4"));
        pos += 4;
        if elem_len < 0 {
            out.push(Value::Null);
        } else {
            let end = pos + elem_len as usize;
            if end > bytes.len() {
                break;
            }
            out.push(elem(&bytes[pos..end]));
            pos = end;
        }
    }
    Value::Array(out)
}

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

    macro_rules! get_raw {
        ($map:expr) => {{
            match row.try_get::<_, Option<RawBytes>>(col_i) {
                Ok(Some(RawBytes(bytes))) => Ok($map(bytes)),
                Ok(None) => Ok(Value::Null),
                Err(error) => Err(DbError::Internal(format!(
                    "decode {} row {} col {}: {}",
                    ty, row_i, col_i, error
                ))),
            }
        }};
    }

    macro_rules! get_raw_array {
        ($map:expr, $name:expr) => {{
            match row.try_get::<_, Option<RawBytes>>(col_i) {
                Ok(Some(RawBytes(bytes))) => Ok(raw_array_value(bytes, $name, $map)),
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
        Type::TIMESTAMPTZ => get!(chrono::DateTime<chrono::Utc>, |v: chrono::DateTime<
            chrono::Utc,
        >| Value::DateTime(
            v.to_rfc3339()
        )),
        Type::INET => get!(cidr::IpInet, |v: cidr::IpInet| Value::String(v.to_string())),
        Type::CIDR => get!(cidr::IpCidr, |v: cidr::IpCidr| Value::String(v.to_string())),

        // Types without a `postgres-types` mapping, decoded from raw binary.
        Type::MONEY => get_raw!(money_value),
        Type::MONEY_ARRAY => get_raw_array!(money_value, "money[]"),
        Type::INTERVAL => get_raw!(interval_value),
        Type::INTERVAL_ARRAY => get_raw_array!(interval_value, "interval[]"),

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
        Type::TIMESTAMPTZ_ARRAY => {
            get_array!(chrono::DateTime<chrono::Utc>, |v: chrono::DateTime<
                chrono::Utc,
            >| {
                Value::DateTime(v.to_rfc3339())
            })
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_decodes_cents_to_decimal() {
        // 123456 cents = 1234.56
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&123456i64.to_be_bytes());
        assert_eq!(money_value(&bytes), Value::Decimal("1234.56".to_string()));

        // -500 cents = -5
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(-500i64).to_be_bytes());
        assert_eq!(money_value(&bytes), Value::Decimal("-5".to_string()));
    }

    #[test]
    fn money_truncated_bytes_report_unsupported() {
        assert!(matches!(money_value(&[0u8; 4]), Value::Unsupported { .. }));
    }

    #[test]
    fn interval_zero_renders_clock_only() {
        assert_eq!(format_interval(0, 0, 0), "00:00:00");
    }

    #[test]
    fn interval_formats_clock_components() {
        let us = 4 * 3_600_000_000 + 5 * 60_000_000 + 6 * 1_000_000;
        assert_eq!(format_interval(us, 0, 0), "04:05:06");
    }

    #[test]
    fn interval_formats_years_mons_days_and_omits_zero_clock() {
        assert_eq!(format_interval(0, 1, 13), "1 year 1 mon 1 day");
        assert_eq!(format_interval(0, 3, 0), "3 days");
    }

    #[test]
    fn interval_keeps_sign_and_trims_micros() {
        assert_eq!(format_interval(1_500_000, 0, 0), "00:00:01.5");
        assert_eq!(
            format_interval(-3_600_000_000, -1, -26),
            "-2 years -2 mons -1 day -01:00:00"
        );
    }

    #[test]
    fn raw_array_decodes_money_elements_with_nulls() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1i32.to_be_bytes()); // ndim
        bytes.extend_from_slice(&1i32.to_be_bytes()); // hasnull
        bytes.extend_from_slice(&790i32.to_be_bytes()); // elem oid (money)
        bytes.extend_from_slice(&3i32.to_be_bytes()); // dim size
        bytes.extend_from_slice(&1i32.to_be_bytes()); // lower bound
        // element 1: 1234.56
        bytes.extend_from_slice(&8i32.to_be_bytes());
        bytes.extend_from_slice(&123456i64.to_be_bytes());
        // element 2: NULL
        bytes.extend_from_slice(&(-1i32).to_be_bytes());
        // element 3: 0.01
        bytes.extend_from_slice(&8i32.to_be_bytes());
        bytes.extend_from_slice(&1i64.to_be_bytes());

        assert_eq!(
            raw_array_value(&bytes, "money[]", money_value),
            Value::Array(vec![
                Value::Decimal("1234.56".to_string()),
                Value::Null,
                Value::Decimal("0.01".to_string()),
            ])
        );
    }

    #[test]
    fn raw_array_multidim_reports_unsupported() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&2i32.to_be_bytes()); // ndim = 2
        bytes.extend_from_slice(&0i32.to_be_bytes());
        bytes.extend_from_slice(&0i32.to_be_bytes());
        bytes.extend_from_slice(&0i32.to_be_bytes());
        assert!(matches!(
            raw_array_value(&bytes, "money[]", money_value),
            Value::Unsupported { .. }
        ));
    }
}
