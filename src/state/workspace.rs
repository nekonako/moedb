use crate::state::tab::{QueryTab, TabKind};

use super::ExplorerState;

pub struct WorkspaceState {
    pub connection_name: String,
    pub explorer: ExplorerState,
    pub tabs: Vec<QueryTab>,
    pub active_tab: usize,
    query_counter: usize,
}

impl WorkspaceState {
    pub fn new(connection_name: impl Into<String>) -> Self {
        let name = connection_name.into();
        Self {
            explorer: ExplorerState::new(name.clone()),
            connection_name: name,
            tabs: vec![],
            active_tab: 0,
            query_counter: 0,
        }
    }

    pub fn active(&self) -> Option<&QueryTab> {
        self.tabs.get(self.active_tab)
    }

    pub fn active_mut(&mut self) -> Option<&mut QueryTab> {
        self.tabs.get_mut(self.active_tab)
    }

    /// Buka tab tabel — dedupe by path (klik tabel yang sama 2x = fokus, bukan duplikat).  
    /// Return true jika tab baru dibuat (perlu LoadPreview).  
    pub fn open_table_tab(&mut self, path: Vec<String>, title: String) -> bool {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| t.preview_path.as_ref() == Some(&path))
        {
            self.active_tab = i;
            return false;
        }
        self.tabs.push(QueryTab::table(title, path));
        self.active_tab = self.tabs.len() - 1;
        true
    }

    pub fn new_query_tab(&mut self) {
        self.query_counter += 1;
        self.tabs.push(QueryTab::query(self.query_counter));
        self.active_tab = self.tabs.len() - 1;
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

    /// Viewer dari tab aktif — helper untuk update.rs  
    pub fn active_is_table(&self) -> bool {
        self.active().map(|t| t.kind) == Some(TabKind::Table)
    }
}
