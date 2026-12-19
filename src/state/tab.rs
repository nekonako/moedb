use super::{DataViewerState, QueryEditor, QueryExecutionState};

pub struct QueryTab {
    pub title: String,
    pub kind: TabKind,
    pub editor: QueryEditor,
    pub viewer: DataViewerState,
    pub execution: QueryExecutionState,
    pub preview_path: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    Table,
    Query,
}

impl QueryTab {
    pub fn table(title: impl Into<String>, path: Vec<String>) -> Self {
        Self {
            title: title.into(),
            kind: TabKind::Table,
            editor: QueryEditor::default(),
            viewer: DataViewerState::default(),
            execution: QueryExecutionState::default(),
            preview_path: Some(path),
        }
    }

    pub fn query(n: usize) -> Self {
        Self {
            title: format!("query-{n}"),
            kind: TabKind::Query,
            editor: QueryEditor::default(),
            viewer: DataViewerState::default(),
            execution: QueryExecutionState::default(),
            preview_path: None,
        }
    }
}
