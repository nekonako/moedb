use crate::database::Node;
use crate::state::ResultView;

pub enum Action {
    Quit,
    FocusNext,
    FocusPrev,

    // connections screen
    ConnectionMove(isize),
    ConnectSelected,
    Connected {
        name: String,
    },
    ConnectFailed {
        name: String,
        error: String,
    },

    // explorer
    ExplorerMove(isize),
    ToggleNode,
    ChildrenLoaded {
        path: Vec<usize>,
        children: Vec<Node>,
    },
    ChildrenFailed {
        path: Vec<usize>,
        error: String,
    },

    // tabs
    NewQueryTab,
    CloseTab,
    CycleTab(isize),

    // editor (query tab)
    EditorChar(char),
    EditorBackspace,
    EditorNewline,
    EditorMoveUp,
    EditorMoveDown,
    EditorMoveLeft,
    EditorMoveRight,
    ExecuteQuery,

    // viewer
    OpenPreview,
    ViewerMove(isize),
    NextPage,
    PrevPage,

    // async
    PreviewLoaded {
        result: Result<ResultView, String>,
    },
    QueryFinished {
        result: Result<ResultView, String>,
        duration_ms: u128,
    },
}
