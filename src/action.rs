use crate::config::ConnectionConfig;
use crate::database::{DbCapabilities, Node, QueryLanguage, QueryResult, ResultView};
use crate::state::Focus;

/// Which workspace splitter a mouse drag is currently adjusting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDrag {
    ExplorerWidth,
    EditorHeight,
}

/// Input event for `update()`. `Clone` is required by the per-domain
/// routing chain in `update()`, which hands each handler its own copy.
#[derive(Clone)]
pub enum Action {
    Quit,
    Tick,
    ClearNotice,
    ClearPendingG,
    SetPendingG,
    ToggleHelp,
    CloseDialog,

    // Command Palette
    OpenCommandPalette,
    PaletteChar(char),
    PaletteBackspace,
    PaletteMove(isize),
    PaletteSubmit,

    // Layout & Focus
    FocusSet(Focus),
    FocusNext,
    FocusPrev,
    ToggleSidebar,
    ToggleZoom,
    /// Resize the explorer sidebar (delta in percent of body width).
    ResizeExplorer(isize),
    /// Resize the editor/results split (delta in percent; positive grows editor).
    ResizeEditor(isize),
    /// Mouse grabbed a splitter; subsequent `SplitDragMove` events resize it.
    BeginSplitDrag(SplitDrag),
    /// Drag move: target share in percent (clamped per-splitter in `update`).
    SplitDragMove(u8),
    EndSplitDrag,
    OpenConnectionsScreen,
    Disconnect,
    /// Switch the workspace to another already-open connection (no reconnect).
    SwitchConnection { name: String },
    /// Cycle the active connection through `open_connections`.
    CycleConnection(isize),

    // Transaction control
    ToggleTransaction,
    TransactionChanged {
        connection_name: String,
        active: bool,
        result: Result<String, String>,
    },

    // Connections screen & CRUD dialogs
    ConnectionMove(isize),
    ConnectionJumpTop,
    ConnectionJumpBottom,
    ConnectSelected,
    ConnectIndex(usize),
    Connected {
        name: String,
        language: QueryLanguage,
        caps: DbCapabilities,
    },
    ConnectFailed {
        name: String,
        error: String,
    },
    OpenNewConnection,
    OpenEditConnection,
    OpenDeleteConnection,
    ConfirmDeleteConnection,
    FormFieldMove(isize),
    FormCycleDriver(isize),
    FormChar(char),
    FormBackspace,
    FormClearField,
    FormSubmit,
    OpenUrlImport,
    UrlImportChar(char),
    UrlImportBackspace,
    UrlImportSubmit,
    ConfigSaved {
        items: Vec<ConnectionConfig>,
        message: String,
    },
    ConfigSaveFailed {
        error: String,
    },

    // Explorer
    ExplorerMove(isize),
    ExplorerJumpTop,
    ExplorerJumpBottom,
    ExplorerExpand,
    ExplorerCollapse,
    ExplorerToggle,
    ExplorerRefresh,
    ExplorerStartSearch,
    ExplorerFinishSearch,
    ExplorerSearchChar(char),
    ExplorerSearchBackspace,
    ExplorerClearSearch,
    ExplorerDescribe,
    ExplorerOpenSampleQuery,
    ExplorerYankName,
    ChildrenLoaded {
        connection_name: String,
        path: Vec<usize>,
        name_path: Vec<String>,
        children: Vec<Node>,
    },
    ChildrenFailed {
        connection_name: String,
        path: Vec<usize>,
        error: String,
    },
    // ── SQL Autocomplete ───────────────────────────────────
    ToggleCompletion,
    CompletionMove(isize),
    CompletionAccept,
    CompletionClose,
    ColumnsLoaded {
        connection_name: String,
        name_path: Vec<String>,
        children: Vec<Node>,
    },
    SchemaLoadFailed {
        connection_name: String,
        name_path: Vec<String>,
        error: String,
    },

    // Tabs
    NewQueryTab,
    CloseTab,
    CycleTab(isize),
    SwitchTab(usize),

    // Saved queries
    OpenSaveQueryPrompt,
    SaveQueryChar(char),
    SaveQueryBackspace,
    SaveQuerySubmit,

    // Editor
    EditorChar(char),
    EditorInsertTab,
    EditorBackspace,
    EditorDelete,
    EditorDeleteWordBack,
    EditorKillLineStart,
    EditorUndo,
    EditorRedo,
    EditorNewline,
    EditorMoveUp,
    EditorMoveDown,
    EditorMoveLeft,
    EditorMoveRight,
    EditorMoveHome,
    EditorMoveEnd,
    EditorMoveWordLeft,
    EditorMoveWordRight,
    EditorPaste,
    EditorHistoryPrev,
    EditorHistoryNext,
    ExecuteQuery {
        run_all: bool,
    },
    ConfirmDestructiveSql,
    ExplainAnalyze,
    CancelQuery,

    // Viewer / Results
    OpenPreview,
    RefreshActiveTab,
    EditTableAsQuery,
    ViewerMoveRow(isize),
    ViewerMoveCol(isize),
    ViewerSelectCell {
        row: usize,
        col: usize,
    },
    ViewerJumpTop,
    ViewerJumpBottom,
    ViewerJumpFirstCol,
    ViewerJumpLastCol,
    ViewerResizeCol(i16),
    ViewerResetColWidth,
    ViewerToggleFreezeCol,
    NextPage,
    PrevPage,
    CycleSort,
    ViewerStartSearch,
    ViewerFinishSearch,
    ViewerSearchChar(char),
    ViewerSearchBackspace,
    ViewerClearSearch,
    OpenFilterPrompt,
    FilterChar(char),
    FilterBackspace,
    FilterClear,
    FilterApply,
    InspectCell,
    InspectRow,
    InspectScroll(isize),
    YankCell,
    YankRow,
    JumpForeignKey,

    // Inline Edit / Delete Row (CRUD)
    OpenEditCell,
    EditCellChar(char),
    EditCellBackspace,
    EditCellToggleNull,
    EditCellSubmit,
    OpenDeleteRow,
    DeleteRowConfirm,

    // Export
    OpenExportPrompt,
    ExportChar(char),
    ExportBackspace,
    ExportSubmit,
    ExportFinished {
        path: String,
        result: Result<usize, String>,
    },

    // Async results (tagged with tab_id + request_id)
    PreviewLoaded {
        tab_id: u64,
        request_id: u64,
        result: Result<QueryResult, String>,
    },
    InfoLoaded {
        tab_id: u64,
        request_id: u64,
        result: Result<ResultView, String>,
    },
    PlanLoaded {
        tab_id: u64,
        request_id: u64,
        result: Result<ResultView, String>,
        duration_ms: u128,
    },
    QueryFinished {
        tab_id: u64,
        request_id: u64,
        result: Result<ResultView, String>,
        cancelled: bool,
        duration_ms: u128,
    },
    DmlFinished {
        tab_id: u64,
        request_id: u64,
        result: Result<String, String>,
        refresh_result: Option<Result<QueryResult, String>>,
    },
    CancelFinished {
        result: Result<(), String>,
    },
    SampleQueryReady {
        connection_name: String,
        title: String,
        sql: String,
    },
}
