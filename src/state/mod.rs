pub mod connections;
pub mod data_viewer;
pub mod execution;
pub mod explorer;
pub mod palette;
pub mod query_editor;
pub mod tab;
pub mod workspace;

pub use connections::{ConnectionFormState, ConnectionsState};
pub use data_viewer::DataViewerState;
pub use execution::{QueryExecutionState, QueryStatus};
pub use explorer::ExplorerState;
pub use palette::{PaletteItem, PaletteState, PaletteTarget};
pub use query_editor::QueryEditor;
pub use tab::{QueryTab, TabKind};
pub use workspace::WorkspaceState;

use std::path::PathBuf;

use crate::action::SplitDrag;

use crate::config::Config;
use crate::storage::SavedQuery;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    Running,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Connections,
    Workspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Explorer,
    Editor,
    Results,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone)]
pub struct Notice {
    pub message: String,
    pub kind: NoticeKind,
    pub ttl_ticks: u16,
}

/// One editable column in the InsertRow dialog form.
#[derive(Debug, Clone)]
pub struct InsertField {
    pub name: String,
    /// Column type name from the grid, used for literal formatting.
    pub col_type: String,
    /// Raw user input; empty + not `null` means "omit → server DEFAULT".
    pub input: String,
    /// Explicitly insert NULL (overrides `input`).
    pub null: bool,
}

#[derive(Debug, Clone)]
pub enum Dialog {
    ConnectionForm(ConnectionFormState),
    UrlImportPrompt {
        url: String,
        error: Option<String>,
    },
    DeleteConfirm {
        name: String,
        index: usize,
    },
    /// Create/rename a project (single-line name input).
    ProjectForm {
        name: String,
        error: Option<String>,
        editing: Option<usize>,
    },
    DeleteProjectConfirm {
        name: String,
        index: usize,
    },
    Help,
    CommandPalette(PaletteState),
    Inspect {
        title: String,
        content: String,
        scroll: u16,
    },
    ExportPrompt {
        path: String,
        tab_id: u64,
        error: Option<String>,
    },
    FilterPrompt {
        value: String,
        tab_id: u64,
    },
    EditCell {
        tab_id: u64,
        path: Vec<String>,
        column: String,
        col_type: String,
        value: String,
        is_null: bool,
        pk_conditions: Vec<(String, String)>,
        /// SQL text shown in the dialog (built with the connection's dialect).
        sql_preview: String,
    },
    /// Multi-field form for inserting a new row into a table preview tab.
    /// Empty, non-NULL fields are omitted so the server applies DEFAULT.
    InsertRow {
        tab_id: u64,
        path: Vec<String>,
        fields: Vec<InsertField>,
        active: usize,
    },
    DeleteRowConfirm {
        tab_id: u64,
        sql: String,
    },
    ConfirmDestructiveSql {
        tab_id: u64,
        connection_name: String,
        sql: String,
        reason: String,
    },
    ModeSwitchConfirm {
        target: crate::mode::DbMode,
    },
    SaveQueryPrompt {
        name: String,
        sql: String,
        error: Option<String>,
    },
}

pub struct State {
    pub app_state: AppState,
    pub screen: Screen,
    pub focus: Focus,
    pub dialog: Option<Dialog>,
    pub notice: Option<Notice>,

    pub config_path: PathBuf,
    pub history_path: PathBuf,
    pub saved_queries_path: PathBuf,
    pub global_history: Vec<String>,
    pub saved_queries: Vec<SavedQuery>,

    pub connections: ConnectionsState,
    pub workspace: Option<WorkspaceState>,

    pub spinner_tick: usize,
    pub clipboard: Option<String>,
    pub pending_g: bool,
    pub last_term_size: (u16, u16),
    /// Splitter currently being dragged with the mouse, if any.
    pub drag_split: Option<SplitDrag>,
}

impl State {
    pub fn new(
        config: &Config,
        config_path: PathBuf,
        history_path: PathBuf,
        saved_queries_path: PathBuf,
        global_history: Vec<String>,
        saved_queries: Vec<SavedQuery>,
    ) -> Self {
        Self {
            app_state: AppState::Running,
            screen: Screen::Connections,
            focus: Focus::Explorer,
            dialog: None,
            notice: None,
            config_path,
            history_path,
            saved_queries_path,
            global_history,
            saved_queries,
            connections: ConnectionsState::new(config),
            workspace: None,
            spinner_tick: 0,
            clipboard: None,
            pending_g: false,
            last_term_size: (80, 24),
            drag_split: None,
        }
    }

    pub fn set_notice(&mut self, kind: NoticeKind, message: impl Into<String>) {
        let ttl_ticks = match kind {
            NoticeKind::Error => 80,
            _ => 40,
        };
        self.notice = Some(Notice {
            message: message.into(),
            kind,
            ttl_ticks,
        });
    }

    pub fn record_global_history(&mut self, query: &str) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.global_history.last().map(String::as_str) != Some(trimmed) {
            self.global_history.push(trimmed.to_string());
            if self.global_history.len() > crate::storage::MAX_PERSISTED_HISTORY {
                self.global_history.remove(0);
            }
        }
    }

    pub fn is_busy(&self) -> bool {
        if self.connections.connecting.is_some() {
            return true;
        }
        if let Some(ws) = &self.workspace {
            if ws.explorer.has_loading() {
                return true;
            }
            if ws
                .tabs
                .iter()
                .any(|t| t.viewer.loading || t.execution.status == QueryStatus::Executing)
            {
                return true;
            }
        }
        false
    }

    pub fn should_tick(&self) -> bool {
        self.is_busy() || self.notice.is_some()
    }
}
