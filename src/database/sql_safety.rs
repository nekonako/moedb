use super::adapters::postgres::sql_split::split_statements;

/// Classify a statement as a write (data/schema/session mutation).
/// Fail-closed: anything not confidently read-only counts as a write.
/// Returns `None` for read-only statements.
///
/// Covers: leading write keywords, `SELECT ... INTO`, CTEs hiding data-modifying
/// statements, `SELECT ... FOR UPDATE/SHARE` (takes row locks), and
/// `EXPLAIN ANALYZE <write>` (which actually executes the inner statement).
pub fn classify_write(sql: &str) -> Option<&'static str> {
    for stmt in split_statements(sql) {
        let mut tokens = tokenize_upper_outside_quotes(stmt.text);
        if tokens.is_empty() {
            continue;
        }

        // EXPLAIN without ANALYZE never executes; with ANALYZE it runs the
        // inner statement, so classify that instead.
        if tokens[0] == "EXPLAIN" {
            let analyzed = tokens.iter().any(|t| t == "ANALYZE");
            tokens.remove(0);
            if !analyzed {
                continue;
            }
        }

        let reason = match tokens[0].as_str() {
            "SELECT" | "VALUES" | "TABLE" | "SHOW" => {
                // Reads — unless they write: SELECT ... INTO [TABLE],
                // or SELECT ... FOR UPDATE/SHARE (takes row locks).
                // Any INTO in a SELECT materializes a table (legacy
                // `SELECT ... INTO new_t` syntax is valid too).
                if tokens.iter().any(|t| t == "INTO") {
                    Some("SELECT INTO creates a table")
                } else if tokens
                    .windows(2)
                    .any(|w| w[0] == "FOR" && matches!(w[1].as_str(), "UPDATE" | "SHARE"))
                {
                    Some("SELECT ... FOR UPDATE/SHARE takes locks")
                } else {
                    None
                }
            }
            "WITH" => {
                // CTE: data-modifying statements can hide inside the WITH body.
                if tokens
                    .iter()
                    .any(|t| matches!(t.as_str(), "INSERT" | "UPDATE" | "DELETE" | "MERGE"))
                {
                    Some("WITH ... contains a data-modifying statement")
                } else {
                    None
                }
            }
            "INSERT" => Some("INSERT writes rows"),
            "UPDATE" => Some("UPDATE writes rows"),
            "DELETE" => Some("DELETE writes rows"),
            "MERGE" => Some("MERGE writes rows"),
            "CREATE" | "DROP" | "ALTER" | "TRUNCATE" => Some("DDL changes the schema"),
            "COPY" => Some("COPY reads/writes bulk data"),
            "GRANT" | "REVOKE" => Some("privilege change"),
            "COMMENT" => Some("COMMENT changes object metadata"),
            "CALL" | "DO" => Some("CALL/DO executes procedural code"),
            "REFRESH" => Some("REFRESH MATERIALIZED VIEW"),
            "VACUUM" | "ANALYZE" | "CLUSTER" | "REINDEX" => Some("maintenance command"),
            "LOCK" => Some("LOCK takes table locks"),
            "PREPARE" | "EXECUTE" | "DEALLOCATE" => Some("prepared-statement control"),
            // Transaction/session control and pure reads stay allowed.
            "BEGIN" | "COMMIT" | "ROLLBACK" | "SAVEPOINT" | "RELEASE" | "ABORT" => None,
            "SET" | "RESET" | "DISCARD" | "LISTEN" | "UNLISTEN" | "NOTIFY" | "PG_SLEEP" => None,
            _ => Some("unrecognized statement — treated as a write (fail-closed)"),
        };
        if reason.is_some() {
            return reason;
        }
    }
    None
}

pub fn redis_command_is_read(input: &str) -> bool {
    let mut tokens = tokenize_upper_outside_quotes(input);
    if tokens.is_empty() {
        return false;
    }
    let cmd = tokens.remove(0);
    const READ_ONLY: &[&str] = &[
        "GET",
        "MGET",
        "STRLEN",
        "EXISTS",
        "TYPE",
        "SCAN",
        "KEYS",
        "DUMP",
        "TTL",
        "PTTL",
        "DBSIZE",
        "RANDOMKEY",
        "MEMORY",
        "TOUCH",
        "OBJECT",
        "HGET",
        "HMGET",
        "HKEYS",
        "HVALS",
        "HLEN",
        "HSCAN",
        "HEXISTS",
        "LLEN",
        "LRANGE",
        "LINDEX",
        "LPOS",
        "SCARD",
        "SMEMBERS",
        "SSCAN",
        "SISMEMBER",
        "SDIFF",
        "SINTER",
        "SUNION",
        "ZCARD",
        "ZCOUNT",
        "ZRANGE",
        "ZREVRANGE",
        "ZRANGEBYSCORE",
        "ZREVRANGEBYSCORE",
        "ZSCORE",
        "ZMSCORE",
        "ZRANK",
        "ZREVRANK",
        "ZSCAN",
        "XLEN",
        "XRANGE",
        "XREVRANGE",
        "XINFO",
        "PING",
        "ECHO",
        "TIME",
        "INFO",
        "CONFIG",
        "CLIENT",
        "COMMAND",
    ];
    READ_ONLY.contains(&cmd.as_str())
}

pub fn classify_destructive(sql: &str) -> Option<&'static str> {
    for stmt in split_statements(sql) {
        let tokens = tokenize_upper_outside_quotes(stmt.text);
        let Some(first) = tokens.first().map(String::as_str) else {
            continue;
        };

        match first {
            "DROP" => return Some("DROP statement will permanently remove objects"),
            "TRUNCATE" => return Some("TRUNCATE will delete all rows in the table"),
            "DELETE" if !tokens.iter().any(|t| t == "WHERE") => {
                return Some("DELETE without WHERE will remove every row");
            }
            "UPDATE" if !tokens.iter().any(|t| t == "WHERE") => {
                return Some("UPDATE without WHERE will modify every row");
            }
            "ALTER" if tokens.iter().any(|t| t == "DROP") => {
                return Some("ALTER ... DROP will remove a column or constraint");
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

/// Read-only classification for the mongo-shell dialect.
///
/// Fail-closed: every statement must parse as a known read (`show …`,
/// `db`, `db.stats()`, `db.<coll>.<read-method>(…)`); anything else —
/// including unknown methods and garbage — counts as a write.
pub fn mongo_command_is_read(input: &str) -> bool {
    const READ_METHODS: &[&str] = &[
        "find",
        "findone",
        "count",
        "countdocuments",
        "aggregate",
        "distinct",
        "listindexes",
        "getplan",
        "explain",
        "stats",
        "estimateddocumentcount",
        "size",
        "validate",
        "collstats",
        "dbstats",
        "currentop",
        "serverstatus",
        "buildinfo",
        "listcollections",
        "hello",
        "ping",
    ];

    // Cursor chains that may follow a read method.
    const CHAIN_METHODS: &[&str] = &["limit", "skip", "sort", "toArray", "pretty"];

    let mut saw_stmt = false;
    for raw in input.split(';') {
        let stmt = raw.trim();
        if stmt.is_empty() {
            continue;
        }
        saw_stmt = true;
        let low = stmt.to_lowercase();
        if low.starts_with("show ") {
            continue;
        }
        if low == "db" || low == "db.stats()" {
            continue;
        }
        let Some(rest) = low.strip_prefix("db.") else {
            return false;
        };
        // `db.<coll>.<method>(…).chain(…)` — mask quoted strings first so a
        // dot inside a filter (find({"a.b": 1})) doesn't fake a new segment,
        // then every segment after the collection must be a known read or a
        // cursor-chain method.
        let masked = mask_quoted(rest);
        let mut segs = masked.split('.');
        let _coll = segs.next();
        let mut saw_method = false;
        for seg in segs {
            let name = seg.split('(').next().unwrap_or("");
            if !READ_METHODS.contains(&name) && !CHAIN_METHODS.contains(&name) {
                return false;
            }
            saw_method = true;
        }
        if !saw_method {
            return false;
        }
    }
    saw_stmt
}

/// Replace the insides of '…' and "…" with a placeholder so dots and method
/// names inside string literals can't confuse a dot-splitting scanner.
fn mask_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match quote {
            None => {
                if c == '\'' || c == '"' {
                    quote = Some(c);
                    out.push(c);
                } else {
                    out.push(c);
                }
            }
            Some(q) => {
                if c == q {
                    quote = None;
                    out.push(c);
                } else {
                    out.push('x');
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod mongo_tests {
    use super::mongo_command_is_read;

    #[test]
    fn reads_are_allowed() {
        for ok in [
            "show collections",
            "show dbs",
            "db",
            "db.stats()",
            "db.users.find()",
            "db.users.find({age: {$gt: 21}}).limit(10)",
            "db.users.findOne({name: 'ana'})",
            "db.users.countDocuments({})",
            "db.users.aggregate([{$match: {}}])",
            "db.users.distinct('city')",
            "db.users.listIndexes()",
            "db.stats(); show collections",
        ] {
            assert!(mongo_command_is_read(ok), "should be read: {ok}");
        }
    }

    #[test]
    fn writes_and_junk_are_blocked() {
        for bad in [
            "db.users.insertOne({a: 1})",
            "db.users.updateMany({}, {$set: {a: 1}})",
            "db.users.deleteMany({})",
            "db.users.drop()",
            "garbage",
            "use otherdb",
            "",
            ";  ;  ",
        ] {
            assert!(!mongo_command_is_read(bad), "should be blocked: {bad}");
        }
    }
}
