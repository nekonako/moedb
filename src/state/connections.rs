use crate::config::{Config, ConnectionConfig};

pub struct ConnectionsState {
    pub items: Vec<ConnectionConfig>,
    pub selected: usize,
    pub connecting: Option<String>,
}

impl ConnectionsState {
    pub fn new(config: &Config) -> Self {
        Self {
            items: config.connections.clone(),
            selected: 0,
            connecting: None,
        }
    }

    pub fn selected_config(&self) -> Option<&ConnectionConfig> {
        self.items.get(self.selected)
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let len = self.items.len() as isize;
        self.selected = ((self.selected as isize + delta).rem_euclid(len)) as usize;
    }
}
