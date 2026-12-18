use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap};

use crate::app::Result;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub general: General,

    #[serde(default)]
    pub databases: BTreeMap<String, Database>,
}

#[derive(Debug, Deserialize, Serialize, Default, Clone)]
pub struct General {
    #[serde(default)]
    pub default_connection: Option<String>,
}

#[derive(Debug, Deserialize, Default, Serialize, Clone)]
pub struct Database {
    pub driver: String,
    pub db_name: String,
    pub username: String,
    pub password: String,
    pub host: String,
    pub port: u16,
}

pub fn load(path: &str) -> Result<Config> {
    let content = std::fs::read_to_string(path)?;
    Ok(toml::from_str(&content)?)
}

// pub fn expand_path(input: &str) -> PathBuf {
//     let home = || env::var_os("HOME").map(PathBuf::from);
//
//     if input == "~" {
//         return home().unwrap_or_default();
//     }
//
//     if let Some(rest) = input.strip_prefix("~/") {
//         return home().unwrap_or_default().join(rest);
//     }
//
//     if input.starts_with("$HOME/") || input == "$HOME" {
//         return home()
//             .unwrap_or_default()
//             .join(input.strip_prefix("$HOME").unwrap().trim_start_matches('/'));
//     }
//
//     PathBuf::from(input)
// }

pub fn save(path: &str, config: &Config) -> Result<()> {
    let content = toml::to_string_pretty(config)?;

    let temp_path = format!("{path}.tmp");

    std::fs::write(&temp_path, content)?;
    std::fs::rename(&temp_path, path)?;

    Ok(())
}
