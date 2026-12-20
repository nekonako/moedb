use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub connections: Vec<ConnectionConfig>,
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
#[serde(tag = "driver", rename_all = "kebab-case")]
pub enum DatabaseConfig {
    Postgres(PgParams),
    Redis(RedisParams),
}

impl DatabaseConfig {
    pub fn driver_name(&self) -> &'static str {
        match self {
            Self::Postgres(_) => "PostgreSQL",
            Self::Redis(_) => "Redis",
        }
    }

    pub fn driver_key(&self) -> &'static str {
        match self {
            Self::Postgres(_) => "postgres",
            Self::Redis(_) => "redis",
        }
    }

    pub fn endpoint(&self) -> String {
        match self {
            Self::Postgres(p) => format!("{}:{}/{}", p.host, p.port, p.db_name),
            Self::Redis(p) => format!("{}:{}/{}", p.host, p.port, p.db),
        }
    }
}

/// Parse a PostgreSQL URI (`postgres://` or `postgresql://`) into `PgParams`.
/// Supports percent-encoded user/password/db, optional port (default 5432),
/// IPv6 bracketed hosts, and accepts (but ignores) legacy `?sslmode=...`.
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
    if let Ok(p) = std::env::var("DBX_CONFIG") {
        return PathBuf::from(p);
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("dbx")
        .join("config.toml")
}

pub fn load(path: &Path) -> Result<Config> {
    if !path.exists() {
        return Ok(Config::default());
    }
    let content = fs::read_to_string(path)
        .with_context(|| format!("Failed to read config: {}", path.display()))?;
    toml::from_str(&content).with_context(|| format!("Failed to parse config: {}", path.display()))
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
}
