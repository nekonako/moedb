use crate::database::QueryLanguage;

use super::{DataViewerState, QueryEditor, QueryExecutionState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    Table,
    Query,
    Info,
    Plan,
}

pub struct QueryTab {
    pub id: u64,
    #[allow(dead_code)]
    pub connection_name: String,
    pub title: String,
    pub kind: TabKind,
    pub editor: QueryEditor,
    pub viewer: DataViewerState,
    pub execution: QueryExecutionState,
    pub preview_path: Option<Vec<String>>,
}

impl QueryTab {
    pub fn table(
        id: u64,
        connection_name: String,
        title: impl Into<String>,
        path: Vec<String>,
    ) -> Self {
        Self {
            id,
            connection_name,
            title: title.into(),
            kind: TabKind::Table,
            editor: QueryEditor::default(),
            viewer: DataViewerState::default(),
            execution: QueryExecutionState::default(),
            preview_path: Some(path),
        }
    }

    pub fn info(
        id: u64,
        connection_name: String,
        title: impl Into<String>,
        path: Vec<String>,
    ) -> Self {
        Self {
            id,
            connection_name,
            title: format!("info:{}", title.into()),
            kind: TabKind::Info,
            editor: QueryEditor::default(),
            viewer: DataViewerState::default(),
            execution: QueryExecutionState::default(),
            preview_path: Some(path),
        }
    }

    pub fn plan(id: u64, connection_name: String, title: impl Into<String>) -> Self {
        Self {
            id,
            connection_name,
            title: format!("plan:{}", title.into()),
            kind: TabKind::Plan,
            editor: QueryEditor::default(),
            viewer: DataViewerState::default(),
            execution: QueryExecutionState::default(),
            preview_path: None,
        }
    }

    pub fn query(
        id: u64,
        connection_name: String,
        title: String,
        language: QueryLanguage,
        initial_sql: Option<&str>,
    ) -> Self {
        let editor = QueryEditor::with_text(initial_sql.unwrap_or(""), language);
        Self {
            id,
            connection_name,
            title,
            kind: TabKind::Query,
            editor,
            viewer: DataViewerState::default(),
            execution: QueryExecutionState::default(),
            preview_path: None,
        }
    }
}
