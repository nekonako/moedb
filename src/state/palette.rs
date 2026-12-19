use crate::state::Focus;

#[derive(Debug, Clone)]
pub enum PaletteTarget {
    OpenTable {
        connection_name: String,
        path: Vec<String>,
        title: String,
    },
    SwitchTab {
        index: usize,
    },
    Connect {
        index: usize,
    },
    OpenSavedQuery {
        name: String,
        sql: String,
    },
    OpenHistoryQuery {
        sql: String,
    },
    NewQueryTab,
    SaveCurrentQuery,
    DescribeTable,
    ExplainAnalyze,
    ExportResult,
    ToggleSidebar,
    ToggleZoom,
    ToggleTransaction,
    ToggleFreezeCol,
    FocusPanel(Focus),
    OpenConnectionsScreen,
    DisconnectCurrent,
    ShowHelp,
    Quit,
}

#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub category: &'static str,
    pub label: String,
    pub detail: String,
    pub target: PaletteTarget,
}

#[derive(Debug, Clone)]
pub struct PaletteState {
    pub query: String,
    pub items: Vec<PaletteItem>,
    pub selected: usize,
}

impl PaletteState {
    pub fn new(items: Vec<PaletteItem>) -> Self {
        Self {
            query: String::new(),
            items,
            selected: 0,
        }
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        let needle = self.query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return (0..self.items.len()).collect();
        }
        let terms: Vec<&str> = needle.split_whitespace().collect();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                let hay = format!("{} {} {}", item.category, item.label, item.detail)
                    .to_ascii_lowercase();
                terms.iter().all(|t| hay.contains(t))
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn move_selection(&mut self, delta: isize) {
        let len = self.filtered_indices().len();
        if len == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as isize + delta).clamp(0, len as isize - 1) as usize;
    }

    pub fn clamp_selection(&mut self) {
        let len = self.filtered_indices().len();
        if len == 0 {
            self.selected = 0;
        } else if self.selected >= len {
            self.selected = len - 1;
        }
    }

    pub fn selected_item(&self) -> Option<&PaletteItem> {
        let idx = *self.filtered_indices().get(self.selected)?;
        self.items.get(idx)
    }
}
