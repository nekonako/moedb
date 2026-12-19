use std::fmt;

#[derive(Debug, Clone)]
pub enum DbError {
    Connection(String),
    Auth(String),
    Query {
        message: String,
        position: Option<usize>,
        code: Option<String>,
        detail: Option<String>,
        hint: Option<String>,
    },
    #[allow(dead_code)]
    Unsupported(String),
    Cancelled,
    Internal(String),
}

impl DbError {
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled)
    }

    /// Format a rich multi-line error string suitable for displaying in the results pane.
    pub fn detailed(&self) -> String {
        match self {
            Self::Query {
                message,
                position,
                code,
                detail,
                hint,
            } => {
                let mut parts = Vec::new();
                if let Some(c) = code {
                    parts.push(format!("ERROR [{c}]: {message}"));
                } else {
                    parts.push(format!("ERROR: {message}"));
                }
                if let Some(pos) = position {
                    parts.push(format!("Position: character {pos}"));
                }
                if let Some(d) = detail {
                    parts.push(format!("Detail: {d}"));
                }
                if let Some(h) = hint {
                    parts.push(format!("Hint: {h}"));
                }
                parts.join("\n")
            }
            other => other.to_string(),
        }
    }
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connection(m) => write!(f, "connection error: {m}"),
            Self::Auth(m) => write!(f, "auth error: {m}"),
            Self::Query { message, code, .. } => {
                if let Some(c) = code {
                    write!(f, "query error [{c}]: {message}")
                } else {
                    write!(f, "query error: {message}")
                }
            }
            Self::Unsupported(m) => write!(f, "unsupported: {m}"),
            Self::Cancelled => write!(f, "query cancelled"),
            Self::Internal(m) => write!(f, "internal error: {m}"),
        }
    }
}

impl std::error::Error for DbError {}

pub type DbResult<T> = Result<T, DbError>;
