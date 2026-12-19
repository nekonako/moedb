use crate::database::{QueryResult, TableRef};

#[derive(Debug)]
pub struct DataViewerState {
    pub table: Option<TableRef>,
    pub result: Option<QueryResult>,

    pub loading: bool,
    pub error: Option<String>,

    // Pagination
    pub offset: usize,
    pub limit: usize,
    pub has_more: bool,

    // Selection
    pub selected_row: usize,
    pub horizontal_offset: usize,
}

impl Default for DataViewerState {
    fn default() -> Self {
        Self {
            table: None,
            result: None,
            loading: false,
            error: None,
            offset: 0,
            limit: 100,
            has_more: false,
            selected_row: 0,
            horizontal_offset: 0,
        }
    }
}

impl DataViewerState {
    pub fn select_table(&mut self, table: TableRef) {
        self.table = Some(table);
        self.result = None;

        self.loading = false;
        self.error = None;

        self.offset = 0;
        self.has_more = false;

        self.selected_row = 0;
        self.horizontal_offset = 0;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn begin_loading(&mut self) {
        self.loading = true;
        self.error = None;
    }

    pub fn begin_query(&mut self) {
        self.table = None;
        self.result = None;
        self.offset = 0;
        self.has_more = false;
        self.begin_loading();
    }

    pub fn set_query_result(&mut self, result: QueryResult) {
        self.table = None;
        self.result = Some(result);
        self.loading = false;
        self.error = None;
        self.offset = 0;
        self.has_more = false;
        self.selected_row = 0;
        self.horizontal_offset = 0;
    }

    pub fn set_result(&mut self, mut result: QueryResult) {
        self.has_more = result.rows.len() > self.limit;

        result.rows.truncate(self.limit);

        self.result = Some(result);

        self.loading = false;
        self.error = None;

        self.reset_selection();
    }

    pub fn set_error(&mut self, error: impl ToString) {
        self.loading = false;
        self.error = Some(error.to_string());
        self.result = None;
        self.has_more = false;
    }

    pub fn has_next_page(&self) -> bool {
        self.has_more
    }

    pub fn has_previous_page(&self) -> bool {
        self.offset > 0
    }

    pub fn next_page(&mut self) -> bool {
        if !self.has_next_page() || self.loading {
            return false;
        }

        self.offset = self.offset.saturating_add(self.limit);
        self.reset_selection();

        true
    }

    pub fn previous_page(&mut self) -> bool {
        if !self.has_previous_page() || self.loading {
            return false;
        }

        self.offset = self.offset.saturating_sub(self.limit);
        self.reset_selection();

        true
    }

    pub fn reset_selection(&mut self) {
        self.selected_row = 0;
        self.horizontal_offset = 0;
    }

    pub fn move_up(&mut self) {
        self.selected_row = self.selected_row.saturating_sub(1);
    }

    pub fn move_down(&mut self) {
        let Some(result) = &self.result else {
            return;
        };

        let max = result.rows.len().saturating_sub(1);

        self.selected_row = self.selected_row.saturating_add(1).min(max);
    }

    pub fn move_left(&mut self) {
        self.horizontal_offset = self.horizontal_offset.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        let max = self
            .result
            .as_ref()
            .map_or(0, |result| result.columns.len().saturating_sub(1));

        self.horizontal_offset = self.horizontal_offset.saturating_add(1).min(max);
    }

    pub fn first_row(&mut self) {
        self.selected_row = 0;
    }

    pub fn last_row(&mut self) {
        let len = self.result.as_ref().map_or(0, |result| result.rows.len());

        self.selected_row = len.saturating_sub(1);
    }
}
