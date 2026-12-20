use std::collections::HashMap;

use crate::database::export::row_to_json;
use crate::database::{ForeignKeyRef, PreviewOptions, ResultView, SortDir, Value};

pub struct DataViewerState {
    pub view: Option<ResultView>,
    pub loading: bool,
    pub error: Option<String>,

    pub offset: usize,
    pub limit: usize,
    pub has_more: bool,
    pub selected_row: usize,
    pub selected_col: usize,
    pub doc_scroll: u16,

    // Column layout customization
    pub col_width_overrides: HashMap<String, u16>,
    pub freeze_first_col: bool,

    // Table preview query controls
    pub filter: Option<String>,
    pub sort: Option<(String, SortDir)>,

    // In-memory search filter over loaded result rows
    pub searching: bool,
    pub search: String,

    pub request_id: u64,
}

impl Default for DataViewerState {
    fn default() -> Self {
        Self {
            view: None,
            loading: false,
            error: None,
            offset: 0,
            limit: 50,
            has_more: false,
            selected_row: 0,
            selected_col: 0,
            doc_scroll: 0,
            col_width_overrides: HashMap::new(),
            freeze_first_col: false,
            filter: None,
            sort: None,
            searching: false,
            search: String::new(),
            request_id: 0,
        }
    }
}

impl DataViewerState {
    pub fn begin(&mut self) -> u64 {
        self.request_id = self.request_id.wrapping_add(1);
        self.loading = true;
        self.error = None;
        self.request_id
    }

    pub fn set_view(&mut self, view: ResultView, has_more: bool) {
        self.view = Some(view);
        self.has_more = has_more;
        self.loading = false;
        self.error = None;
        self.selected_row = 0;
        self.selected_col = 0;
        self.doc_scroll = 0;
    }

    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
        self.loading = false;
    }

    pub fn preview_options(&self) -> PreviewOptions {
        PreviewOptions {
            limit: self.limit,
            offset: self.offset,
            filter: self.filter.clone(),
            order_by: self.sort.clone(),
        }
    }

    /// Indices of rows matching the current in-memory search string.
    pub fn visible_row_indices(&self) -> Vec<usize> {
        let needle = self.search.trim().to_ascii_lowercase();
        match &self.view {
            Some(ResultView::Grid(g)) => {
                if needle.is_empty() {
                    (0..g.rows.len()).collect()
                } else {
                    g.rows
                        .iter()
                        .enumerate()
                        .filter(|(_, row)| {
                            row.iter()
                                .any(|v| v.to_string().to_ascii_lowercase().contains(&needle))
                        })
                        .map(|(i, _)| i)
                        .collect()
                }
            }
            Some(ResultView::List(l)) => (0..l.len()).collect(),
            Some(ResultView::Map(m)) => (0..m.len()).collect(),
            _ => vec![],
        }
    }

    pub fn row_count(&self) -> usize {
        self.visible_row_indices().len()
    }

    pub fn col_count(&self) -> usize {
        match &self.view {
            Some(ResultView::Grid(g)) => g.columns.len(),
            _ => 0,
        }
    }

    pub fn actual_selected_row(&self) -> Option<usize> {
        self.visible_row_indices().get(self.selected_row).copied()
    }

    pub fn move_row(&mut self, delta: isize) {
        if matches!(
            self.view,
            Some(ResultView::Document(_) | ResultView::Text(_))
        ) {
            self.scroll_doc(delta);
            return;
        }
        let count = self.row_count();
        if count == 0 {
            return;
        }
        self.selected_row =
            (self.selected_row as isize + delta).clamp(0, count as isize - 1) as usize;
    }

    pub fn move_col(&mut self, delta: isize) {
        let count = self.col_count();
        if count == 0 {
            return;
        }
        self.selected_col =
            (self.selected_col as isize + delta).clamp(0, count as isize - 1) as usize;
    }

    pub fn jump_top(&mut self) {
        self.selected_row = 0;
        self.doc_scroll = 0;
    }

    pub fn jump_bottom(&mut self) {
        if matches!(
            self.view,
            Some(ResultView::Document(_) | ResultView::Text(_))
        ) {
            if let Some(ResultView::Document(s) | ResultView::Text(s)) = &self.view {
                self.doc_scroll = s.lines().count().saturating_sub(1) as u16;
            }
            return;
        }
        let count = self.row_count();
        if count > 0 {
            self.selected_row = count - 1;
        }
    }

    pub fn jump_first_col(&mut self) {
        self.selected_col = 0;
    }

    pub fn jump_last_col(&mut self) {
        let count = self.col_count();
        if count > 0 {
            self.selected_col = count - 1;
        }
    }

    pub fn scroll_doc(&mut self, delta: isize) {
        if delta < 0 {
            self.doc_scroll = self.doc_scroll.saturating_sub((-delta) as u16);
        } else {
            let max = match &self.view {
                Some(ResultView::Document(s) | ResultView::Text(s)) => {
                    s.lines().count().saturating_sub(1) as u16
                }
                _ => 0,
            };
            self.doc_scroll = self.doc_scroll.saturating_add(delta as u16).min(max);
        }
    }

    pub fn next_page(&mut self) -> bool {
        if self.has_more {
            self.offset = self.offset.saturating_add(self.limit);
            true
        } else {
            false
        }
    }

    pub fn prev_page(&mut self) -> bool {
        if self.offset >= self.limit {
            self.offset -= self.limit;
            true
        } else if self.offset > 0 {
            self.offset = 0;
            true
        } else {
            false
        }
    }

    pub fn cycle_sort_on_selected(&mut self) -> bool {
        let Some(ResultView::Grid(g)) = &self.view else {
            return false;
        };
        let Some(col) = g.columns.get(self.selected_col) else {
            return false;
        };
        let col_name = col.name.clone();
        let current_dir = self
            .sort
            .as_ref()
            .and_then(|(c, d)| if c == &col_name { Some(*d) } else { None });
        self.sort = SortDir::cycle(current_dir).map(|d| (col_name, d));
        self.offset = 0;
        true
    }

    pub fn selected_cell_value(&self) -> Option<&Value> {
        let row_idx = self.actual_selected_row()?;
        let Some(ResultView::Grid(g)) = &self.view else {
            return None;
        };
        g.rows.get(row_idx)?.get(self.selected_col)
    }

    pub fn selected_cell_meta(&self) -> Option<(&str, &str)> {
        let Some(ResultView::Grid(g)) = &self.view else {
            return None;
        };
        let col = g.columns.get(self.selected_col)?;
        Some((col.name.as_str(), col.data_type.as_str()))
    }

    pub fn selected_row_json(&self) -> Option<String> {
        let row_idx = self.actual_selected_row()?;
        let Some(ResultView::Grid(g)) = &self.view else {
            return None;
        };
        row_to_json(g, row_idx)
    }

    pub fn clamp_selection(&mut self) {
        let count = self.row_count();
        if count == 0 {
            self.selected_row = 0;
        } else if self.selected_row >= count {
            self.selected_row = count - 1;
        }
    }

    pub fn resize_selected_col(&mut self, delta: i16, default_width: u16) {
        let Some((col_name, _)) = self.selected_cell_meta() else {
            return;
        };
        let name = col_name.to_string();
        let current = self
            .col_width_overrides
            .get(&name)
            .copied()
            .unwrap_or(default_width);
        let next = (current as i16 + delta).clamp(4, 80) as u16;
        self.col_width_overrides.insert(name, next);
    }

    pub fn reset_selected_col_width(&mut self) {
        let Some((col_name, _)) = self.selected_cell_meta() else {
            return;
        };
        let name = col_name.to_string();
        self.col_width_overrides.remove(&name);
    }

    pub fn toggle_freeze_first_col(&mut self) {
        self.freeze_first_col = !self.freeze_first_col;
    }

    pub fn selected_fk(&self) -> Option<(&ForeignKeyRef, &Value)> {
        let row_idx = self.actual_selected_row()?;
        let Some(ResultView::Grid(g)) = &self.view else {
            return None;
        };
        let col = g.columns.get(self.selected_col)?;
        let fk = g.foreign_keys.iter().find(|fk| fk.column == col.name)?;
        let val = g.rows.get(row_idx)?.get(self.selected_col)?;
        Some((fk, val))
    }

    pub fn fk_for_column(&self, col_name: &str) -> Option<&ForeignKeyRef> {
        let Some(ResultView::Grid(g)) = &self.view else {
            return None;
        };
        g.foreign_keys.iter().find(|fk| fk.column == col_name)
    }

    /// Primary-key column names + raw values of the selected row, ready to
    /// be turned into a dialect-appropriate WHERE clause by the caller
    /// (`SqlDialect::value_literal`). `None` when the table has no PK.
    pub fn pk_conditions_for_selected_row(&self) -> Option<Vec<(String, Value)>> {
        let row_idx = self.actual_selected_row()?;
        let Some(ResultView::Grid(g)) = &self.view else {
            return None;
        };
        if g.primary_keys.is_empty() {
            return None;
        }
        let row = g.rows.get(row_idx)?;
        let mut conds = Vec::with_capacity(g.primary_keys.len());
        for pk_name in &g.primary_keys {
            let col_idx = g.columns.iter().position(|c| &c.name == pk_name)?;
            let val = row.get(col_idx)?.clone();
            conds.push((pk_name.clone(), val));
        }
        Some(conds)
    }
}
