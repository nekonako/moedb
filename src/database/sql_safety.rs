use super::adapters::postgres::sql_split::split_statements;

/// Inspect SQL text and return a human-readable warning label if any statement
/// is potentially destructive and deserves user confirmation before execution.
pub fn classify_destructive(sql: &str) -> Option<&'static str> {
    for stmt in split_statements(sql) {
        let tokens = tokenize_upper_outside_quotes(stmt.text);
        let Some(first) = tokens.first().map(String::as_str) else {
            continue;
        };

        match first {
            "DROP" => return Some("DROP statement will permanently remove objects"),
            "TRUNCATE" => return Some("TRUNCATE will delete all rows in the table"),
            "DELETE" => {
                if !tokens.iter().any(|t| t == "WHERE") {
                    return Some("DELETE without WHERE will remove every row");
                }
            }
            "UPDATE" => {
                if !tokens.iter().any(|t| t == "WHERE") {
                    return Some("UPDATE without WHERE will modify every row");
                }
            }
            "ALTER" => {
                if tokens.iter().any(|t| t == "DROP") {
                    return Some("ALTER ... DROP will remove a column or constraint");
                }
            }
            _ => {}
        }
    }
    None
}

/// Extract uppercased SQL keywords/identifiers outside quotes and comments.
fn tokenize_upper_outside_quotes(sql: &str) -> Vec<String> {
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut out = Vec::new();

    while i < len {
        let b = bytes[i];
        if b == b'-' && i + 1 < len && bytes[i + 1] == b'-' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
        } else if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        } else if b == b'\'' {
            i += 1;
            while i < len {
                if bytes[i] == b'\'' {
                    if i + 1 < len && bytes[i + 1] == b'\'' {
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if b == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'"' {
                    if i + 1 < len && bytes[i + 1] == b'"' {
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(sql[start..i].to_ascii_uppercase());
        } else {
            i += 1;
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::classify_destructive;

    #[test]
    fn flags_destructive_queries_and_allows_scoped_ones() {
        assert!(classify_destructive("DELETE FROM users;").is_some());
        assert!(classify_destructive("DELETE FROM users WHERE id = 1;").is_none());
        assert!(classify_destructive("UPDATE users SET a = 1;").is_some());
        assert!(classify_destructive("UPDATE users SET a = 1 WHERE id = 1;").is_none());
        assert!(classify_destructive("DROP TABLE users;").is_some());
        assert!(classify_destructive("TRUNCATE users;").is_some());
        assert!(classify_destructive("ALTER TABLE users DROP COLUMN bio;").is_some());
        assert!(classify_destructive("SELECT * FROM users WHERE note = 'DROP TABLE x';").is_none());
    }

    #[test]
    fn does_not_get_fooled_by_where_inside_string_literal() {
        assert!(classify_destructive("DELETE FROM logs WHERE true;").is_none());
        assert!(classify_destructive("UPDATE logs SET msg = 'WHERE id=1';").is_some());
    }
}
