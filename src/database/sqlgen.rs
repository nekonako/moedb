//! Dialect-aware SQL builders for the inline edit/delete/insert workflows.
//!
//! The Elm update loop is sync and has no adapter instance at hand, so the
//! SQL text for row edits is generated here from a [`SqlDialect`] plus plain
//! strings. Keeping it in one place means Postgres, MySQL/MariaDB and SQLite
//! all share the same edit pipeline in `src/update/viewer.rs`.

use super::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SqlDialect {
    #[default]
    Postgres,
    Mysql,
    Sqlite,
}

impl SqlDialect {
    /// Quote an identifier (column, table, schema).
    pub fn quote_ident(&self, name: &str) -> String {
        match self {
            // MySQL: backticks; double the backtick itself.
            Self::Mysql => format!("`{}`", name.replace('`', "``")),
            // Postgres & SQLite: double quotes; double the quote itself.
            Self::Postgres | Self::Sqlite => format!("\"{}\"", name.replace('"', "\"\"")),
        }
    }

    /// Qualify a table name from an explorer path.
    /// Postgres paths are `[schema, table]`; MySQL/SQLite are `[table]`
    /// (the connection is already scoped to one database).
    pub fn qual_table(&self, path: &[String]) -> String {
        let last = path.last().map(String::as_str).unwrap_or("");
        match self {
            Self::Postgres => {
                let schema = path.first().map(String::as_str).unwrap_or("");
                format!("{}.{}", self.quote_ident(schema), self.quote_ident(last))
            }
            Self::Mysql | Self::Sqlite => self.quote_ident(last),
        }
    }

    /// Escape a string as a SQL single-quoted literal.
    /// MySQL (default sql_mode) treats backslash as an escape char inside
    /// string literals, so it gets its own escaping.
    pub fn str_literal(&self, raw: &str) -> String {
        let mut out = String::with_capacity(raw.len() + 2);
        out.push('\'');
        for c in raw.chars() {
            if c == '\'' {
                out.push_str(self.str_escape_char());
            } else {
                if matches!(self, Self::Mysql) && c == '\\' {
                    // MySQL string literals escape backslashes too.
                    out.push('\\');
                }
                out.push(c);
            }
        }
        out.push('\'');
        out
    }

    fn str_escape_char(&self) -> &'static str {
        match self {
            // MySQL: '' is also accepted, keep both paths consistent.
            Self::Mysql | Self::Postgres | Self::Sqlite => "''",
        }
    }

    /// Literal for an existing [`Value`] (used for primary-key WHERE clauses).
    pub fn value_literal(&self, value: &Value) -> String {
        match value {
            Value::Null => "NULL".to_string(),
            Value::Boolean(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
            Value::Integer(n) => n.to_string(),
            Value::Float(f) => f.to_string(),
            Value::Decimal(d) => d.clone(),
            other => self.str_literal(&other.to_string()),
        }
    }

    /// Literal for a user-typed cell value, informed by the column's type
    /// name. Unknown or unparseable values fall back to a quoted string so
    /// the server gives a clear error rather than silently mistyping.
    pub fn cell_literal(&self, raw: &str, is_null: bool, col_type: &str) -> String {
        if is_null {
            return "NULL".to_string();
        }
        let trimmed = raw.trim();
        if is_bool_type(col_type) {
            return match trimmed.to_ascii_lowercase().as_str() {
                "true" | "t" | "1" | "yes" => "TRUE".to_string(),
                "false" | "f" | "0" | "no" => "FALSE".to_string(),
                _ => self.str_literal(raw),
            };
        }
        if is_numeric_type(col_type) && !trimmed.is_empty() && trimmed.parse::<f64>().is_ok() {
            return trimmed.to_string();
        }
        self.str_literal(raw)
    }

    /// `UPDATE <table> SET <col> = <value_sql> WHERE <pk = lit AND ...>;`
    pub fn build_update(
        &self,
        path: &[String],
        column: &str,
        value_sql: &str,
        pk_conditions: &[(String, String)],
    ) -> String {
        let table = self.qual_table(path);
        let set = format!("{} = {}", self.quote_ident(column), value_sql);
        format!(
            "UPDATE {table} SET {set} WHERE {};",
            self.pk_where(pk_conditions)
        )
    }

    /// `DELETE FROM <table> WHERE <pk = lit AND ...>;`
    pub fn build_delete(&self, path: &[String], pk_conditions: &[(String, String)]) -> String {
        let table = self.qual_table(path);
        format!(
            "DELETE FROM {table} WHERE {};",
            self.pk_where(pk_conditions)
        )
    }

    /// `INSERT INTO <table> (<cols>) VALUES (<literals>);`
    /// Only columns present in `sets` are written; the rest fall back to
    /// their server-side DEFAULT.
    pub fn build_insert(&self, path: &[String], sets: &[(String, String)]) -> String {
        let table = self.qual_table(path);
        let cols = sets
            .iter()
            .map(|(c, _)| self.quote_ident(c))
            .collect::<Vec<_>>()
            .join(", ");
        let vals = sets
            .iter()
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        format!("INSERT INTO {table} ({cols}) VALUES ({vals});")
    }

    fn pk_where(&self, pk_conditions: &[(String, String)]) -> String {
        pk_conditions
            .iter()
            .map(|(col, lit)| format!("{} = {}", self.quote_ident(col), lit))
            .collect::<Vec<_>>()
            .join(" AND ")
    }
}

/// Type-name sniffing shared by all three dialects. Callers pass whatever
/// `Column.data_type` reports: Postgres type names, MySQL wire labels
/// (`int24`, `newdecimal`, ...) or SQLite declared types.
fn is_bool_type(col_type: &str) -> bool {
    matches!(col_type.to_ascii_lowercase().as_str(), "bool" | "boolean")
}

fn is_numeric_type(col_type: &str) -> bool {
    matches!(
        col_type.to_ascii_lowercase().as_str(),
        // Postgres
        "int2" | "int4" | "int8" | "oid" | "float4" | "float8" | "numeric"
        // MySQL wire labels
        | "tiny" | "short" | "int24" | "long" | "longlong" | "year"
        | "float" | "double" | "real" | "newdecimal" | "decimal"
        // SQLite declared types ("real"/"numeric"/"decimal"/"float"/
        // "double" above already cover the overlapping spellings)
        | "integer" | "int" | "bigint" | "smallint" | "mediumint" | "tinyint"
        | "double precision"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qual_table_per_dialect() {
        let path = vec!["public".to_string(), "users".to_string()];
        assert_eq!(
            SqlDialect::Postgres.qual_table(&path),
            "\"public\".\"users\""
        );
        let single = vec!["users".to_string()];
        assert_eq!(SqlDialect::Mysql.qual_table(&single), "`users`");
        assert_eq!(SqlDialect::Sqlite.qual_table(&single), "\"users\"");
    }

    #[test]
    fn string_literals_escape() {
        assert_eq!(SqlDialect::Postgres.str_literal("o'clock"), "'o''clock'");
        assert_eq!(SqlDialect::Mysql.str_literal("a\\b"), "'a\\\\b'");
        assert_eq!(SqlDialect::Sqlite.str_literal("a'b"), "'a''b'");
    }

    #[test]
    fn cell_literal_respects_types() {
        assert_eq!(SqlDialect::Postgres.cell_literal("40", false, "int4"), "40");
        assert_eq!(SqlDialect::Mysql.cell_literal("40", false, "long"), "40");
        assert_eq!(SqlDialect::Sqlite.cell_literal("4.5", false, "REAL"), "4.5");
        assert_eq!(
            SqlDialect::Postgres.cell_literal("hello", false, "text"),
            "'hello'"
        );
        assert_eq!(
            SqlDialect::Mysql.cell_literal("true", false, "bool"),
            "TRUE"
        );
        assert_eq!(SqlDialect::Sqlite.cell_literal("x", true, "text"), "NULL");
        // Non-numeric junk on a numeric column stays quoted (server errors loudly).
        assert_eq!(
            SqlDialect::Postgres.cell_literal("abc", false, "int4"),
            "'abc'"
        );
    }

    #[test]
    fn build_update_delete_insert() {
        let path = vec!["public".to_string(), "users".to_string()];
        let pk = vec![("id".to_string(), "7".to_string())];
        assert_eq!(
            SqlDialect::Postgres.build_update(&path, "name", "'bob'", &pk),
            "UPDATE \"public\".\"users\" SET \"name\" = 'bob' WHERE \"id\" = 7;"
        );
        assert_eq!(
            SqlDialect::Mysql.build_delete(&vec!["t".to_string()], &pk),
            "DELETE FROM `t` WHERE `id` = 7;"
        );
        let sets = vec![
            ("name".to_string(), "'bob'".to_string()),
            ("age".to_string(), "30".to_string()),
        ];
        assert_eq!(
            SqlDialect::Sqlite.build_insert(&vec!["t".to_string()], &sets),
            "INSERT INTO \"t\" (\"name\", \"age\") VALUES ('bob', 30);"
        );
    }
}
