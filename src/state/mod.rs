pub mod connections;
pub mod data_viewer;
pub mod execution;
pub mod explorer;
pub mod query_editor;
pub mod tab;
pub mod workspace;

pub use connections::ConnectionsState;
pub use data_viewer::DataViewerState;
pub use execution::QueryExecutionState;
pub use explorer::ExplorerState;
pub use query_editor::QueryEditor;
pub use workspace::WorkspaceState;

use crate::database::{QueryResult, Value};

pub enum ResultView {
    Grid(QueryResult),
    Scalar(Value),
    List(Vec<Value>),
    Map(Vec<(String, Value)>),
    Text(String),
}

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

pub struct State {
    pub app_state: AppState,
    pub screen: Screen,
    pub focus: Focus,
    pub notice: Option<String>,

    pub connections: ConnectionsState,
    pub workspace: Option<WorkspaceState>,
}

impl State {
    pub fn new(config: &crate::config::Config) -> Self {
        Self {
            app_state: AppState::Running,
            screen: Screen::Connections,
            focus: Focus::Explorer,
            notice: None,
            connections: ConnectionsState::new(config),
            workspace: None,
        }
    }
}
