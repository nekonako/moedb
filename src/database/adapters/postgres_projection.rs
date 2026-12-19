use crate::database::TableRef;
use crate::database::metadata::Column;

/// Build SELECT query for PostgreSQL Data Viewer.
pub fn build_select_query(
    table: &TableRef,
    columns: &[Column],
    limit: usize,
    offset: usize,
) -> String {
    format!(
        "SELECT {} FROM {}.{} LIMIT {} OFFSET {}",
        build_projection(columns),
        quote_identifier(&table.schema),
        quote_identifier(&table.name),
        limit,
        offset,
    )
}

/// Build column projection.
///
/// Unsupported PostgreSQL types are converted to TEXT.
pub fn build_projection(columns: &[Column]) -> String {
    if columns.is_empty() {
        return "*".to_string();
    }

    columns
        .iter()
        .map(|column| {
            let name = quote_identifier(&column.name);

            if is_native_supported(&column.data_type) {
                name
            } else {
                format!("{name}::text AS {name}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn is_native_supported(data_type: &str) -> bool {
    let data_type = data_type.trim().to_ascii_lowercase();

    let data_type = data_type
        .split('(')
        .next()
        .unwrap_or(&data_type)
        .trim();

    matches!(
        data_type,
        "boolean"
            | "smallint"
            | "integer"
            | "bigint"
            | "real"
            | "double precision"
            | "numeric"
            | "decimal"
            | "text"
            | "character varying"
            | "character"
            | "json"
            | "jsonb"
            | "bytea"
            | "uuid"
            | "date"
            | "time without time zone"
            | "time with time zone"
            | "timestamp without time zone"
            | "timestamp with time zone"
            | "inet"
            | "cidr"
    )
}

/// Quote PostgreSQL identifier safely.
pub fn quote_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

/// Build COUNT query.
pub fn build_count_query(table: &TableRef) -> String {
    format!(
        "SELECT COUNT(*) FROM {}.{}",
        quote_identifier(&table.schema),
        quote_identifier(&table.name),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_identifier_escapes_quotes() {
        assert_eq!(
            quote_identifier("user\"data"),
            "\"user\"\"data\""
        );
    }

    #[test]
    fn supported_types() {
        for ty in [
            "integer",
            "uuid",
            "jsonb",
            "timestamp with time zone",
            "character varying",
            "character",
            "time with time zone",
        ] {
            assert!(is_native_supported(ty), "{ty}");
        }
    }

    #[test]
    fn unsupported_types() {
        for ty in [
            "numeric",
            "numeric(10,2)",
            "ARRAY",
            "USER-DEFINED",
            "xml",
        ] {
            assert!(!is_native_supported(ty), "{ty}");
        }
    }

    #[test]
    fn projection_empty_columns() {
        assert_eq!(build_projection(&[]), "*");
    }
}
