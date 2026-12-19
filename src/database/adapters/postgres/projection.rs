use crate::database::browser::PreviewOptions;

/// Safely double-quote a PostgreSQL identifier.
pub fn quote_ident(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

/// Returns true if `pg_type` (from `pg_type.typname`) is natively decoded by `value.rs`.
/// Any other type (enums, intervals, geometry, timetz, tsvector, xml, domains, etc.)
/// is cast to `::text` in preview projections so users see readable values instead of
/// `<unsupported: ...>`.
pub fn is_natively_decodable(typname: &str) -> bool {
    matches!(
        typname,
        "bool"
            | "char"
            | "int2"
            | "int4"
            | "int8"
            | "float4"
            | "float8"
            | "numeric"
            | "text"
            | "varchar"
            | "bpchar"
            | "name"
            | "json"
            | "jsonb"
            | "bytea"
            | "uuid"
            | "oid"
            | "date"
            | "time"
            | "timestamp"
            | "timestamptz"
            | "inet"
            | "cidr"
            // array forms
            | "_bool"
            | "_int2"
            | "_int4"
            | "_int8"
            | "_float4"
            | "_float8"
            | "_numeric"
            | "_text"
            | "_varchar"
            | "_bpchar"
            | "_name"
            | "_json"
            | "_jsonb"
            | "_bytea"
            | "_uuid"
            | "_oid"
            | "_date"
            | "_time"
            | "_timestamp"
            | "_timestamptz"
            | "_inet"
            | "_cidr"
    )
}

/// Build a safe SELECT projection list, casting unsupported PostgreSQL types to `::text`.
pub fn build_select_list(columns: &[(String, String)]) -> String {
    if columns.is_empty() {
        return "*".to_string();
    }
    columns
        .iter()
        .map(|(name, typname)| {
            let q = quote_ident(name);
            if is_natively_decodable(typname) {
                q
            } else {
                format!("{q}::text AS {q}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Build a preview SELECT statement fetching `opts.limit + 1` rows so the caller can
/// accurately determine `has_more`.
pub fn build_preview_sql(
    schema: &str,
    table: &str,
    select_list: &str,
    opts: &PreviewOptions,
) -> String {
    let mut sql = format!(
        "SELECT {} FROM {}.{}",
        select_list,
        quote_ident(schema),
        quote_ident(table)
    );

    if let Some(filter) = opts.filter.as_deref().map(str::trim)
        && !filter.is_empty()
    {
        sql.push_str(" WHERE ");
        sql.push_str(filter);
    }

    if let Some((col, dir)) = &opts.order_by {
        sql.push_str(" ORDER BY ");
        sql.push_str(&quote_ident(col));
        sql.push(' ');
        sql.push_str(dir.as_sql());
    }

    let fetch_limit = opts.limit.saturating_add(1);
    sql.push_str(&format!(" LIMIT {fetch_limit} OFFSET {}", opts.offset));
    sql
}

/// Generate a friendly sample query for opening a table in a query tab.
pub fn build_sample_query(schema: &str, table: &str, limit: usize) -> String {
    format!(
        "SELECT *\nFROM {}.{}\nLIMIT {};",
        quote_ident(schema),
        quote_ident(table),
        limit
    )
}

/// Format a user-entered cell value as a SQL expression (supports explicit NULL).
pub fn format_cell_sql(raw: &str, is_null: bool, pg_type: &str) -> String {
    if is_null {
        return "NULL".to_string();
    }
    let trimmed = raw.trim();
    match pg_type {
        "bool" => match trimmed.to_ascii_lowercase().as_str() {
            "true" | "t" | "1" | "yes" => "TRUE".to_string(),
            "false" | "f" | "0" | "no" => "FALSE".to_string(),
            _ => format!("'{}'", raw.replace('\'', "''")),
        },
        "int2" | "int4" | "int8" | "oid" | "float4" | "float8" | "numeric" => {
            if !trimmed.is_empty() && trimmed.parse::<f64>().is_ok() {
                trimmed.to_string()
            } else {
                format!("'{}'", raw.replace('\'', "''"))
            }
        }
        _ => format!("'{}'", raw.replace('\'', "''")),
    }
}

/// Build an `UPDATE` SQL statement scoped to exact primary key column values.
pub fn build_update_sql(
    schema: &str,
    table: &str,
    column: &str,
    value_sql: &str,
    pk_conditions: &[(String, String)],
) -> String {
    let where_clause = pk_conditions
        .iter()
        .map(|(col, lit)| format!("{} = {}", quote_ident(col), lit))
        .collect::<Vec<_>>()
        .join(" AND ");
    format!(
        "UPDATE {}.{} SET {} = {} WHERE {};",
        quote_ident(schema),
        quote_ident(table),
        quote_ident(column),
        value_sql,
        where_clause
    )
}

/// Build a `DELETE` SQL statement scoped to exact primary key column values.
pub fn build_delete_sql(
    schema: &str,
    table: &str,
    pk_conditions: &[(String, String)],
) -> String {
    let where_clause = pk_conditions
        .iter()
        .map(|(col, lit)| format!("{} = {}", quote_ident(col), lit))
        .collect::<Vec<_>>()
        .join(" AND ");
    format!(
        "DELETE FROM {}.{} WHERE {};",
        quote_ident(schema),
        quote_ident(table),
        where_clause
    )
}

/// Build an `EXPLAIN (ANALYZE, BUFFERS)` query for a single SQL statement.
pub fn build_explain_sql(sql: &str) -> String {
    let trimmed = sql.trim().trim_end_matches(';');
    format!("EXPLAIN (ANALYZE, BUFFERS) {trimmed}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::browser::SortDir;

    #[test]
    fn quotes_identifiers_with_embedded_quotes() {
        assert_eq!(quote_ident("users"), "\"users\"");
        assert_eq!(quote_ident("my\"table"), "\"my\"\"table\"");
    }

    #[test]
    fn casts_unsupported_types_to_text() {
        let cols = vec![
            ("id".into(), "int4".into()),
            ("tags".into(), "_text".into()),
            ("dur".into(), "interval".into()),
            ("status".into(), "order_status_enum".into()),
        ];
        assert_eq!(
            build_select_list(&cols),
            "\"id\", \"tags\", \"dur\"::text AS \"dur\", \"status\"::text AS \"status\""
        );
    }

    #[test]
    fn builds_preview_sql_with_single_limit_plus_one() {
        let opts = PreviewOptions {
            limit: 50,
            offset: 100,
            filter: Some("active = true".into()),
            order_by: Some(("created_at".into(), SortDir::Desc)),
        };
        let sql = build_preview_sql("public", "users", "*", &opts);
        assert_eq!(
            sql,
            "SELECT * FROM \"public\".\"users\" WHERE active = true ORDER BY \"created_at\" DESC LIMIT 51 OFFSET 100"
        );
    }
}
