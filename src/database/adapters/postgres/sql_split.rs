/// A single SQL statement extracted from a script along with its byte range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementSpan<'a> {
    pub start: usize,
    pub end: usize,
    pub text: &'a str,
}

/// Split SQL text into non-empty statements on `;`, ignoring semicolons inside
/// single-quoted strings, double-quoted identifiers, `--` line comments,
/// nested `/* ... */` block comments, and `$tag$...$tag$` dollar-quoted blocks.
pub fn split_statements(sql: &str) -> Vec<StatementSpan<'_>> {
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut stmt_start = 0;
    let mut out = Vec::new();

    let mut in_single = false;
    let mut in_double = false;
    let mut in_line_comment = false;
    let mut block_comment_depth: usize = 0;
    let mut dollar_tag: Option<&str> = None;

    while i < len {
        let b = bytes[i];

        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }

        if block_comment_depth > 0 {
            if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                block_comment_depth += 1;
                i += 2;
            } else if b == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                block_comment_depth -= 1;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        if let Some(tag) = dollar_tag {
            if b == b'$' && sql[i..].starts_with(tag) {
                i += tag.len();
                dollar_tag = None;
            } else {
                i += 1;
            }
            continue;
        }

        if in_single {
            if b == b'\'' {
                if i + 1 < len && bytes[i + 1] == b'\'' {
                    i += 2;
                } else {
                    in_single = false;
                    i += 1;
                }
            } else {
                i += 1;
            }
            continue;
        }

        if in_double {
            if b == b'"' {
                if i + 1 < len && bytes[i + 1] == b'"' {
                    i += 2;
                } else {
                    in_double = false;
                    i += 1;
                }
            } else {
                i += 1;
            }
            continue;
        }

        // Outside all literals and comments
        match b {
            b'-' if i + 1 < len && bytes[i + 1] == b'-' => {
                in_line_comment = true;
                i += 2;
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                block_comment_depth = 1;
                i += 2;
            }
            b'\'' => {
                in_single = true;
                i += 1;
            }
            b'"' => {
                in_double = true;
                i += 1;
            }
            b'$' => {
                if let Some(tag) = match_dollar_tag(&sql[i..]) {
                    dollar_tag = Some(tag);
                    i += tag.len();
                } else {
                    i += 1;
                }
            }
            b';' => {
                push_statement(sql, stmt_start, i, &mut out);
                i += 1;
                stmt_start = i;
            }
            _ => {
                i += 1;
            }
        }
    }

    push_statement(sql, stmt_start, len, &mut out);
    out
}

/// Return the statement under the given byte offset (or the last non-empty
/// statement if the cursor sits between statements / at EOF).
#[allow(dead_code)]
pub fn statement_at_offset(sql: &str, offset: usize) -> Option<(usize, usize, &str)> {
    let stmts = split_statements(sql);
    if stmts.is_empty() {
        return None;
    }
    let total = stmts.len();
    for (idx, s) in stmts.iter().enumerate() {
        if offset >= s.start && offset <= s.end {
            return Some((idx + 1, total, s.text));
        }
    }
    // If cursor is on trailing whitespace after a statement, pick the nearest preceding one.
    if let Some((idx, s)) = stmts
        .iter()
        .enumerate()
        .rev()
        .find(|(_, s)| offset >= s.start)
    {
        return Some((idx + 1, total, s.text));
    }
    Some((1, total, stmts[0].text))
}

fn push_statement<'a>(sql: &'a str, start: usize, end: usize, out: &mut Vec<StatementSpan<'a>>) {
    let slice = &sql[start..end];
    let lead_skip = skip_leading_ws_and_comments(slice);
    let trimmed = slice[lead_skip..].trim_end();
    if trimmed.is_empty() {
        return;
    }
    let abs_start = start + lead_skip;
    let abs_end = abs_start + trimmed.len();
    out.push(StatementSpan {
        start: abs_start,
        end: abs_end,
        text: trimmed,
    });
}

fn skip_leading_ws_and_comments(s: &str) -> usize {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        match bytes[i] {
            b if b.is_ascii_whitespace() => i += 1,
            b'-' if i + 1 < len && bytes[i + 1] == b'-' => {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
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
            }
            _ => break,
        }
    }
    i
}

fn match_dollar_tag(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes[0] != b'$' {
        return None;
    }
    if bytes.len() >= 2 && bytes[1] == b'$' {
        return Some(&s[..2]);
    }
    let mut i = 1;
    if i >= bytes.len() || !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
        return None;
    }
    i += 1;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'$' {
        Some(&s[..=i])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_basic_statements_and_ignores_comments() {
        let sql = "-- leading comment\nSELECT 1; /* block; comment */ SELECT 2; -- trailing\n";
        let stmts: Vec<&str> = split_statements(sql).into_iter().map(|s| s.text).collect();
        assert_eq!(stmts, vec!["SELECT 1", "SELECT 2"]);
    }

    #[test]
    fn ignores_semicolons_in_quotes_and_dollar_quotes() {
        let sql = r#"
            INSERT INTO notes VALUES ('a;b''c;d');
            SELECT "col;name" FROM t;
            CREATE FUNCTION f() RETURNS void AS $fn$ BEGIN PERFORM 1; PERFORM 2; END; $fn$ LANGUAGE plpgsql;
        "#;
        let stmts = split_statements(sql);
        assert_eq!(stmts.len(), 3);
        assert!(stmts[0].text.starts_with("INSERT"));
        assert!(stmts[1].text.starts_with("SELECT"));
        assert!(stmts[2].text.contains("PERFORM 2;"));
    }

    #[test]
    fn handles_nested_block_comments() {
        let sql = "/* outer /* inner ; */ still comment ; */ SELECT 42;";
        let stmts: Vec<&str> = split_statements(sql).into_iter().map(|s| s.text).collect();
        assert_eq!(stmts, vec!["SELECT 42"]);
    }

    #[test]
    fn finds_statement_at_cursor_offset() {
        let sql = "SELECT 1;\nSELECT 2;\nSELECT 3;";
        let (_, total, s1) = statement_at_offset(sql, 2).unwrap();
        assert_eq!((total, s1), (3, "SELECT 1"));
        let (idx2, _, s2) = statement_at_offset(sql, 12).unwrap();
        assert_eq!((idx2, s2), (2, "SELECT 2"));
        let (idx3, _, s3) = statement_at_offset(sql, sql.len()).unwrap();
        assert_eq!((idx3, s3), (3, "SELECT 3"));
    }
}
