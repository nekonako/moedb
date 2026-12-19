use std::fmt;

#[derive(Debug)]
pub enum DbError {
    Connection(String),
    Auth(String),
    Query {
        message: String,
        position: Option<usize>,
    },
    Unsupported(String),
    Internal(String),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connection(m) => write!(f, "connection error: {m}"),
            Self::Auth(m) => write!(f, "auth error: {m}"),
            Self::Query { message, .. } => write!(f, "query error: {message}"),
            Self::Unsupported(m) => write!(f, "unsupported: {m}"),
            Self::Internal(m) => write!(f, "internal error: {m}"),
        }
    }
}

impl std::error::Error for DbError {}

pub type DbResult<T> = Result<T, DbError>;
