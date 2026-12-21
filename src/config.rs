use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    /// Projects group saved connections. This is the canonical layout.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<Project>,
    /// Legacy flat connection list (pre-projects configs). Read for
    /// migration only; never written back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<ConnectionConfig>,
}

/// A named group of database connections (created via the Projects screen).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    #[serde(default)]
    pub connections: Vec<ConnectionConfig>,
}

impl Config {
    /// Move legacy top-level connections into a "Default" project so old
    /// configs keep working after the projects feature landed.
    pub fn migrate_legacy(&mut self) {
        if !self.connections.is_empty() && self.projects.is_empty() {
            self.projects.push(Project {
                name: "Default".to_string(),
                connections: std::mem::take(&mut self.connections),
            });
        }
    }
}

use crate::mode::DbMode;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionConfig {
    pub name: String,
    #[serde(flatten)]
    pub database: DatabaseConfig,
    /// Safety mode applied at connect time. `None` = ReadWrite (pre-modes default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_mode: Option<DbMode>,
    /// When set, the connection is pinned to this mode — the UI refuses any switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_mode: Option<DbMode>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PgParams {
    pub host: String,
    pub port: u16,
    pub db_name: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedisParams {
    pub host: String,
    pub port: u16,
    pub db: u16,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MongoParams {
    pub host: String,
    pub port: u16,
    pub db: String,
    pub username: String,
    pub password: String,
    /// Authentication database; empty = driver default (the connected db).
    pub auth_db: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MySqlParams {
    pub host: String,
    pub port: u16,
    pub db: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SqliteParams {
    /// Filesystem path to the SQLite database file (`:memory:` allowed).
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "driver", rename_all = "kebab-case")]
pub enum DatabaseConfig {
    Postgres(PgParams),
    Redis(RedisParams),
    Mongo(MongoParams),
    Mysql(MySqlParams),
    Sqlite(SqliteParams),
}

impl DatabaseConfig {
    pub fn driver_key(&self) -> &'static str {
        match self {
            Self::Postgres(_) => "postgres",
            Self::Redis(_) => "redis",
            Self::Mongo(_) => "mongodb",
            Self::Mysql(_) => "mysql",
            Self::Sqlite(_) => "sqlite",
        }
    }

    pub fn endpoint(&self) -> String {
        match self {
            Self::Postgres(p) => format!("{}:{}/{}", p.host, p.port, p.db_name),
            Self::Redis(p) => format!("{}:{}/{}", p.host, p.port, p.db),
            Self::Mongo(p) => format!("{}:{}/{}", p.host, p.port, p.db),
            Self::Mysql(p) => format!("{}:{}/{}", p.host, p.port, p.db),
            Self::Sqlite(p) => p.path.clone(),
        }
    }
}

/// Parse a MySQL/MariaDB URL (`mysql://`) into params.
///
/// Accepts `mysql://[user:pass@]host[:port]/db`. Port defaults to 3306 and
/// the database to `mysql` (an instance always has that one).
pub fn parse_mysql_url(raw: &str) -> Result<MySqlParams, String> {
    let rest = raw
        .strip_prefix("mysql://")
        .ok_or_else(|| "expected a mysql:// URL".to_string())?;
    // Drop query/fragment — not part of the connection params.
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);

    // Optional user:pass@ prefix.
    let (auth, hostport_db) = match rest.rsplit_once('@') {
        Some((auth, hp)) => (Some(auth), hp),
        None => (None, rest),
    };
    let (username, password) = match auth {
        Some(a) => match a.split_once(':') {
            Some((u, p)) => (u.to_string(), p.to_string()),
            None => (a.to_string(), String::new()),
        },
        None => (String::new(), String::new()),
    };

    // host[:port]/db
    let (hostport, db) = match hostport_db.split_once('/') {
        Some((h, d)) => (h, d),
        None => (hostport_db, ""),
    };
    if hostport.is_empty() {
        return Err("missing host in mysql:// URL".to_string());
    }
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (
            h.to_string(),
            p.parse::<u16>()
                .map_err(|_| format!("invalid port in mysql:// URL: {p}"))?,
        ),
        None => (hostport.to_string(), 3306),
    };

    Ok(MySqlParams {
        host,
        port,
        db: if db.is_empty() {
            "mysql".to_string()
        } else {
            db.to_string()
        },
        username,
        password,
    })
}

/// Parse a MongoDB URI (`mongodb://` or `mongodb+srv://`) into params.
///
/// Accepts `mongodb://[user:pass@]host[:port]/db[?authSource=<db>]`.
/// Port defaults to 27017, db to `test`, and an omitted/empty `authSource`
/// stays empty so the driver picks its own default.
pub fn parse_mongo_url(raw: &str) -> Result<MongoParams, String> {
    let rest = raw
        .strip_prefix("mongodb://")
        .or_else(|| raw.strip_prefix("mongodb+srv://"))
        .ok_or_else(|| "expected a mongodb:// or mongodb+srv:// URI".to_string())?;
    let (rest, query) = match rest.find('?') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    let (userinfo, hostpart) = match rest.find('@') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => ("", rest),
    };
    let (username, password) = match userinfo.find(':') {
        Some(i) => (
            decode_percent(&userinfo[..i]),
            decode_percent(&userinfo[i + 1..]),
        ),
        None => (decode_percent(userinfo), String::new()),
    };
    let (hostport, db) = match hostpart.find('/') {
        Some(i) => (&hostpart[..i], Some(&hostpart[i + 1..])),
        None => (hostpart, None),
    };
    let (host, port) = match hostport.rfind(':') {
        Some(i) => (
            hostpart[..i].to_string(),
            hostpart[i + 1..]
                .parse::<u16>()
                .map_err(|_| format!("invalid port '{}' in URI", &hostpart[i + 1..]))?,
        ),
        None => (hostport.to_string(), 27017),
    };
    let mut auth_db = String::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k.eq_ignore_ascii_case("authsource")
        {
            auth_db = decode_percent(v);
        }
    }
    let db = db
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .unwrap_or("test")
        .to_string();
    Ok(MongoParams {
        host,
        port,
        db,
        username,
        password,
        auth_db,
    })
}

fn decode_percent(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Extract the `sslmode` query parameter from a database URL. Tolerant on
/// purpose: it only looks at the query string, no full URI validation, so it
/// can be called on half-typed URLs too. Used to warn the user that moedb
/// connects without TLS regardless of the requested mode.
pub fn url_sslmode(raw: &str) -> Option<String> {
    let (_, query) = raw.split_once('?')?;
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            if key.trim().eq_ignore_ascii_case("sslmode") {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

/// Parse a PostgreSQL URI (`postgres://` or `postgresql://`) into `PgParams`.
/// Supports percent-encoded user/password/db, optional port (default 5432),
/// IPv6 bracketed hosts, and accepts (but ignores) legacy `?sslmode=...` —
/// call [`url_sslmode`] to surface the fact that the requested mode is ignored.
pub fn parse_postgres_url(raw: &str) -> Result<PgParams, String> {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("postgres://")
        .or_else(|| trimmed.strip_prefix("postgresql://"))
        .ok_or_else(|| "URL must start with postgres:// or postgresql://".to_string())?;

    let (authority_and_path, query) = match rest.split_once('?') {
        Some((a, q)) => (a, Some(q)),
        None => (rest, None),
    };

    let (authority, path) = match authority_and_path.split_once('/') {
        Some((a, p)) => (a, p),
        None => (authority_and_path, ""),
    };

    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, authority),
    };

    let (username, password) = match userinfo {
        Some(u) => match u.split_once(':') {
            Some((user, pass)) => (percent_decode(user)?, percent_decode(pass)?),
            None => (percent_decode(u)?, String::new()),
        },
        None => ("postgres".to_string(), String::new()),
    };

    if hostport.is_empty() {
        return Err("URL is missing host".into());
    }

    let (host, port) = if let Some(after_bracket) = hostport.strip_prefix('[') {
        let (h, rest_port) = after_bracket
            .split_once(']')
            .ok_or_else(|| "Unclosed IPv6 host bracket".to_string())?;
        let port = if let Some(p) = rest_port.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| "Invalid port in URL".to_string())?
        } else if rest_port.is_empty() {
            5432
        } else {
            return Err("Invalid host/port syntax in URL".into());
        };
        (h.to_string(), port)
    } else if let Some((h, p)) = hostport.rsplit_once(':') {
        let port = p
            .parse::<u16>()
            .map_err(|_| "Invalid port in URL".to_string())?;
        (h.to_string(), port)
    } else {
        (hostport.to_string(), 5432)
    };

    if host.is_empty() {
        return Err("URL is missing host".into());
    }
    if port == 0 {
        return Err("Port must be between 1 and 65535".into());
    }

    let db_name = if path.is_empty() {
        "postgres".to_string()
    } else {
        percent_decode(path)?
    };

    // Query parameters (e.g. legacy `?sslmode=...`) are accepted but ignored.
    let _ = query;

    Ok(PgParams {
        host,
        port,
        db_name,
        username,
        password,
    })
}

fn percent_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Invalid percent-encoding in URL".into());
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                .map_err(|_| "Invalid percent-encoding in URL".to_string())?;
            let val = u8::from_str_radix(hex, 16)
                .map_err(|_| format!("Invalid hex escape '%{hex}' in URL"))?;
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "URL contains invalid UTF-8".into())
}

pub fn default_path() -> PathBuf {
    if let Ok(p) = std::env::var("MOEDB_CONFIG") {
        return PathBuf::from(p);
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("moedb")
        .join("config.toml")
}

pub fn load(path: &Path) -> Result<Config> {
    if !path.exists() {
        return Ok(Config::default());
    }
    let content = fs::read_to_string(path)
        .with_context(|| format!("Failed to read config: {}", path.display()))?;
    let mut config: Config = toml::from_str(&content)
        .with_context(|| format!("Failed to parse config: {}", path.display()))?;
    config.migrate_legacy();
    Ok(config)
}

pub fn save(config: &Config, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, toml::to_string_pretty(config)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_postgres_url_with_encoding_and_ignores_query_params() {
        let p = parse_postgres_url(
            "postgresql://admin:p%40ss%3A1@db.example.com:6543/my_app?sslmode=require",
        )
        .unwrap();
        assert_eq!(p.username, "admin");
        assert_eq!(p.password, "p@ss:1");
        assert_eq!(p.host, "db.example.com");
        assert_eq!(p.port, 6543);
        assert_eq!(p.db_name, "my_app");
    }

    #[test]
    fn parses_minimal_url_with_defaults_and_ipv6() {
        let p = parse_postgres_url("postgres://[::1]/testdb").unwrap();
        assert_eq!(p.host, "::1");
        assert_eq!(p.port, 5432);
        assert_eq!(p.db_name, "testdb");
    }

    #[test]
    fn url_sslmode_extracts_the_query_parameter() {
        assert_eq!(
            url_sslmode("postgresql://h/db?sslmode=require").as_deref(),
            Some("require")
        );
        assert_eq!(
            url_sslmode("postgres://h/db?a=1&SslMode=disable&b=2").as_deref(),
            Some("disable")
        );
        assert_eq!(url_sslmode("postgres://h/db"), None);
        assert_eq!(
            url_sslmode("mysql://h/db?sslmode=require").as_deref(),
            Some("require")
        );
    }
}
