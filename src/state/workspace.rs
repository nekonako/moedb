use std::collections::HashMap;

use crate::completion::{CompletionState, SchemaCache};
use crate::database::{DbCapabilities, QueryLanguage};

use super::ExplorerState;
use super::tab::{QueryTab, TabKind};

/// Allowed range (in percent) for the explorer sidebar width.
pub const EXPLORER_PCT_RANGE: (u8, u8) = (12, 50);
/// Allowed range (in percent) for the editor share of the editor/results split.
pub const EDITOR_PCT_RANGE: (u8, u8) = (15, 85);

pub struct WorkspaceState {
    pub connection_name: String,
    pub language: QueryLanguage,
    pub open_connections: Vec<String>,
    pub explorer: ExplorerState,
    /// Schema cache backing SQL autocomplete (populated from explorer loads).
    pub schema_cache: SchemaCache,
    /// Live SQL-completion popup state.
    pub completion: CompletionState,
    pub tabs: Vec<QueryTab>,
    pub active_tab: usize,
    pub show_explorer: bool,
    pub zoomed: bool,
    /// Explorer sidebar width, as a percent of the workspace body area.
    pub explorer_pct: u8,
    /// Editor height share of the editor/results split, in percent.
    pub editor_pct: u8,
    pub modes: HashMap<String, crate::mode::DbMode>,
    /// Explorer trees of non-active connections, restored instantly on switch.
    pub explorer_cache: HashMap<String, ExplorerState>,
    /// Schema caches (autocomplete backing) of non-active connections.
    pub schema_caches: HashMap<String, SchemaCache>,
    /// Per-connection feature flags, captured at connect time. SQL-specific
    /// workflows (transactions, EXPLAIN, PK editing, ...) gate on these so
    /// non-SQL drivers degrade gracefully instead of breaking.
    pub caps: HashMap<String, DbCapabilities>,
    next_tab_id: u64,
    query_counter: usize,
}

impl WorkspaceState {
    pub fn new(connection_name: impl Into<String>, language: QueryLanguage) -> Self {
        let name = connection_name.into();
        let mut modes = HashMap::new();
        modes.insert(name.clone(), crate::mode::DbMode::ReadWrite);
        Self {
            explorer: ExplorerState::new(name.clone()),
            schema_cache: SchemaCache::default(),
            completion: CompletionState::default(),
            open_connections: vec![name.clone()],
            connection_name: name,
            language,
            tabs: vec![],
            active_tab: 0,
            show_explorer: true,
            zoomed: false,
            explorer_pct: 15,
            editor_pct: 40,
            modes,
            explorer_cache: HashMap::new(),
            schema_caches: HashMap::new(),
            caps: HashMap::new(),
            next_tab_id: 1,
            query_counter: 0,
        }
    }

    pub fn add_or_focus_connection(
        &mut self,
        name: String,
        language: QueryLanguage,
        caps: DbCapabilities,
    ) {
        self.caps.insert(name.clone(), caps);
        self.activate_connection(name, language);
    }

    /// Feature flags of `conn`, degrading to all-false when unknown so UI
    /// hints never promise driver capabilities that don't exist.
    pub fn caps_for(&self, conn: &str) -> DbCapabilities {
        self.caps.get(conn).copied().unwrap_or_default()
    }

    /// Make `name` the active connection without reconnecting. Returns false
    /// when the target is unknown or already active.
    pub fn switch_connection(&mut self, name: &str) -> bool {
        if name == self.connection_name || !self.open_connections.iter().any(|c| c == name) {
            return false;
        }
        self.activate_connection(name.to_string(), self.language);
        true
    }

    /// Activate a connection, preserving each connection's explorer tree and
    /// schema cache so switching back and forth is instant (no refetch).
    fn activate_connection(&mut self, name: String, language: QueryLanguage) {
        if !self.open_connections.contains(&name) {
            self.open_connections.push(name.clone());
        }
        self.modes
            .entry(name.clone())
            .or_insert(crate::mode::DbMode::ReadWrite);
        self.language = language;
        if self.connection_name == name {
            return;
        }
        let old = std::mem::replace(&mut self.connection_name, name.clone());
        self.explorer_cache.insert(
            old.clone(),
            std::mem::replace(&mut self.explorer, ExplorerState::new(name.clone())),
        );
        self.schema_caches
            .insert(old, std::mem::take(&mut self.schema_cache));
        // Restore any cached state of the target connection so switching
        // back and forth is instant (the entry leaves the cache once live).
        if let Some(cached) = self.explorer_cache.remove(&name) {
            self.explorer = cached;
        }
        if let Some(cached) = self.schema_caches.remove(&name) {
            self.schema_cache = cached;
        }
        // A completion popup typed for the previous connection must not linger.
        self.completion = CompletionState::default();
    }

    /// Safety mode for a connection (default: ReadWrite).
    pub fn mode_for(&self, conn: &str) -> crate::mode::DbMode {
        self.modes
            .get(conn)
            .copied()
            .unwrap_or(crate::mode::DbMode::ReadWrite)
    }

    pub fn set_mode(&mut self, conn: &str, mode: crate::mode::DbMode) {
        self.modes.insert(conn.to_string(), mode);
    }

    fn alloc_tab_id(&mut self) -> u64 {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        id
    }

    pub fn active(&self) -> Option<&QueryTab> {
        self.tabs.get(self.active_tab)
    }

    pub fn active_mut(&mut self) -> Option<&mut QueryTab> {
        self.tabs.get_mut(self.active_tab)
    }

    pub fn active_connection(&self) -> &str {
        self.active()
            .map(|t| t.connection_name.as_str())
            .unwrap_or(self.connection_name.as_str())
    }

    pub fn tab_by_id_mut(&mut self, id: u64) -> Option<&mut QueryTab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// Returns `(tab_id, created_new)`.
    pub fn open_table_tab(
        &mut self,
        connection_name: String,
        path: Vec<String>,
        title: String,
    ) -> (u64, bool) {
        if let Some(i) = self.tabs.iter().position(|t| {
            t.kind == TabKind::Table
                && t.connection_name == connection_name
                && t.preview_path.as_ref() == Some(&path)
                && t.viewer.filter.is_none()
        }) {
            self.active_tab = i;
            return (self.tabs[i].id, false);
        }
        let id = self.alloc_tab_id();
        self.tabs
            .push(QueryTab::table(id, connection_name, title, path));
        self.active_tab = self.tabs.len() - 1;
        (id, true)
    }

    /// Open a table preview tab pre-filtered (used by Foreign Key `gd` jump).
    pub fn open_table_tab_with_filter(
        &mut self,
        connection_name: String,
        path: Vec<String>,
        title: String,
        filter: String,
    ) -> u64 {
        let id = self.alloc_tab_id();
        let mut tab = QueryTab::table(id, connection_name, title, path);
        tab.viewer.filter = Some(filter);
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        id
    }

    /// Returns `(tab_id, created_new)`.
    pub fn open_info_tab(
        &mut self,
        connection_name: String,
        path: Vec<String>,
        title: String,
    ) -> (u64, bool) {
        if let Some(i) = self.tabs.iter().position(|t| {
            t.kind == TabKind::Info
                && t.connection_name == connection_name
                && t.preview_path.as_ref() == Some(&path)
        }) {
            self.active_tab = i;
            return (self.tabs[i].id, false);
        }
        let id = self.alloc_tab_id();
        self.tabs
            .push(QueryTab::info(id, connection_name, title, path));
        self.active_tab = self.tabs.len() - 1;
        (id, true)
    }

    pub fn open_plan_tab(&mut self, connection_name: String, title: String) -> u64 {
        let id = self.alloc_tab_id();
        self.tabs.push(QueryTab::plan(id, connection_name, title));
        self.active_tab = self.tabs.len() - 1;
        id
    }

    pub fn new_query_tab(&mut self, history: &[String]) -> u64 {
        self.query_counter += 1;
        let id = self.alloc_tab_id();
        let title = format!("query-{}", self.query_counter);
        let mut tab = QueryTab::query(id, self.connection_name.clone(), title, self.language, None);
        tab.editor.seed_history(history);
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        id
    }

    pub fn new_query_tab_with_sql(
        &mut self,
        connection_name: String,
        title: String,
        sql: &str,
        history: &[String],
    ) -> u64 {
        let id = self.alloc_tab_id();
        let mut tab = QueryTab::query(id, connection_name, title, self.language, Some(sql));
        tab.editor.seed_history(history);
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        id
    }

    pub fn close_tab(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        self.tabs.remove(self.active_tab);
        if self.active_tab >= self.tabs.len() && self.active_tab > 0 {
            self.active_tab -= 1;
        }
    }

    pub fn cycle_tab(&mut self, delta: isize) {
        if self.tabs.is_empty() {
            return;
        }
        let len = self.tabs.len() as isize;
        self.active_tab = ((self.active_tab as isize + delta).rem_euclid(len)) as usize;
    }

    /// Return all currently loaded table/view paths from Explorer for Command Palette.
    pub fn loaded_relations(&self) -> Vec<(Vec<String>, String)> {
        let mut out = Vec::new();
        for schema in &self.explorer.root.children {
            for rel in &schema.children {
                if rel.node.kind.is_previewable() {
                    let path = vec![schema.node.name.clone(), rel.node.name.clone()];
                    let display = format!("{}.{}", schema.node.name, rel.node.name);
                    out.push((path, display));
                }
            }
        }
        out
    }
}
