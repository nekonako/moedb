use super::ResultView;

pub struct DataViewerState {
    pub view: Option<ResultView>,
    pub loading: bool,
    pub error: Option<String>,

    pub offset: usize,
    pub limit: usize,
    pub has_more: bool,
    pub selected_row: usize,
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
        }
    }
}

impl DataViewerState {
    pub fn begin(&mut self) {
        self.loading = true;
        self.error = None;
    }

    pub fn set_view(&mut self, view: ResultView, has_more: bool) {
        self.view = Some(view);
        self.has_more = has_more;
        self.loading = false;
        self.selected_row = 0;
    }

    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
        self.loading = false;
    }

    pub fn row_count(&self) -> usize {
        match &self.view {
            Some(ResultView::Grid(g)) => g.rows.len(),
            Some(ResultView::List(l)) => l.len(),
            Some(ResultView::Map(m)) => m.len(),
            _ => 0,
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        let count = self.row_count();
        if count == 0 {
            return;
        }
        self.selected_row =
            (self.selected_row as isize + delta).clamp(0, count as isize - 1) as usize;
    }

    pub fn next_page(&mut self) -> bool {
        if self.has_more {
            self.offset += self.limit;
            true
        } else {
            false
        }
    }

    pub fn prev_page(&mut self) -> bool {
        if self.offset >= self.limit {
            self.offset -= self.limit;
            true
        } else {
            false
        }
    }
}
