use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub const MAX_PERSISTED_HISTORY: usize = 200;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryFile {
    #[serde(default)]
    pub entries: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedQuery {
    pub name: String,
    pub sql: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedQueriesFile {
    #[serde(default)]
    pub queries: Vec<SavedQuery>,
}

pub fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("MOEDB_DATA_DIR") {
        return PathBuf::from(p);
    }
    dirs::data_local_dir()
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("moedb")
}

pub fn history_path() -> PathBuf {
    data_dir().join("history.toml")
}

pub fn saved_queries_path() -> PathBuf {
    data_dir().join("saved_queries.toml")
}

pub fn load_history(path: &Path) -> Vec<String> {
    if !path.exists() {
        return vec![];
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|s| toml::from_str::<HistoryFile>(&s).ok())
        .map(|h| h.entries)
        .unwrap_or_default()
}

pub fn save_history(entries: &[String], path: &Path) -> Result<()> {
    let trimmed: Vec<String> = if entries.len() > MAX_PERSISTED_HISTORY {
        entries[entries.len() - MAX_PERSISTED_HISTORY..].to_vec()
    } else {
        entries.to_vec()
    };
    write_atomic(path, &HistoryFile { entries: trimmed })
}

pub fn load_saved_queries(path: &Path) -> Vec<SavedQuery> {
    if !path.exists() {
        return vec![];
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|s| toml::from_str::<SavedQueriesFile>(&s).ok())
        .map(|f| f.queries)
        .unwrap_or_default()
}

pub fn save_queries(queries: &[SavedQuery], path: &Path) -> Result<()> {
    write_atomic(
        path,
        &SavedQueriesFile {
            queries: queries.to_vec(),
        },
    )
}

fn write_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create dir {}", parent.display()))?;
    }
    let tmp = path.with_extension("toml.tmp");
    let content = toml::to_string_pretty(value)?;
    fs::write(&tmp, content).with_context(|| format!("failed to write {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("failed to rename {}", path.display()))?;
    Ok(())
}
