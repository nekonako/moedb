use std::{
    io::{Stdout, stdout},
    time::Instant,
};

use crossterm::{
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{Terminal, backend::CrosstermBackend};

use crate::{
    config::{self, Config},
    database::{
        Connection, ConnectionManager, Connector, create_connector, data_viewer::DataViewerState,
    },
    query_editor::QueryEditor,
    query_execution::QueryExecutionState,
    ui::tree::{LoadState, NodeKind::Database, TreeNode},
};

use crate::connections::ConnectionEditor;
use crate::ui::tree::ExplorerState;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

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
    Connections,
    Explorer,
    Query,
    Data,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    None,
    Editor,
    ConfirmDelete,
}

pub struct App {
    pub terminal: Terminal<CrosstermBackend<Stdout>>,
    pub config: Config,
    pub config_path: String,
    pub config_backup_for_delete: Option<crate::config::Database>,

    pub state: AppState,
    pub screen: Screen,
    pub focus: Focus,

    // Connection Manager
    pub connection_names: Vec<String>,
    pub selected_connection: usize,

    pub explorer: ExplorerState,

    pub dialog: Dialog,
    pub editor: ConnectionEditor,
    pub notice: Option<String>,

    pub query: QueryEditor,

    pub connection_manager: ConnectionManager,
    pub active_connection: Option<String>,

    pub data_viewer: DataViewerState,
    pub query_execution: QueryExecutionState,
}

impl App {
    pub fn new() -> Result<Self> {
        let config_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config.toml");

        let config = config::load(config_path.to_str().unwrap())?;
        let mut connection_names: Vec<String> = config.databases.keys().cloned().collect();

        connection_names.sort();

        let default_connection = config.general.default_connection.as_deref().unwrap_or("");

        let selected_connection = connection_names
            .iter()
            .position(|name| name == default_connection)
            .unwrap_or(0);

        let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;

        crossterm::terminal::enable_raw_mode()?;
        execute!(terminal.backend_mut(), EnterAlternateScreen)?;

        terminal.clear()?;

        Ok(Self {
            terminal,
            config,
            config_path: config_path.to_string_lossy().into_owned(),
            config_backup_for_delete: None,

            state: AppState::Running,
            screen: Screen::Connections,
            focus: Focus::Connections,

            connection_names,
            selected_connection,

            explorer: ExplorerState::new(TreeNode::new(
                selected_connection.to_string(),
                Database,
                false,
                vec![],
            )),

            dialog: Dialog::None,
            editor: ConnectionEditor::new(),
            notice: None,

            query: QueryEditor::default(),

            connection_manager: ConnectionManager::default(),
            active_connection: None,

            data_viewer: DataViewerState::default(),
            query_execution: QueryExecutionState::default(),
        })
    }

    pub fn run(mut self) -> Result<()> {
        let result = self.run_loop();

        // Always attempt to restore the terminal.
        crossterm::terminal::disable_raw_mode()?;
        execute!(self.terminal.backend_mut(), LeaveAlternateScreen)?;
        self.terminal.show_cursor()?;

        result
    }

    fn run_loop(&mut self) -> Result<()> {
        while self.state == AppState::Running {
            self.draw()?;

            if crossterm::event::poll(std::time::Duration::from_millis(100))? {
                if let crossterm::event::Event::Key(key) = crossterm::event::read()? {
                    crate::event::handle_event(self, key);
                }
            }
        }

        Ok(())
    }

    fn draw(&mut self) -> Result<()> {
        let config = &self.config;
        let connection_names = &self.connection_names;
        let screen = self.screen;
        let focus = self.focus;
        let selected_connection = self.selected_connection;
        let explorer = &self.explorer;
        let dialog = self.dialog;
        let editor = &self.editor;
        let notice = self.notice.as_deref();
        let query = &self.query;
        let data_viewer = &self.data_viewer;

        self.terminal.draw(|frame| {
            crate::ui::render(
                frame,
                config,
                connection_names,
                screen,
                focus,
                explorer,
                query,
                selected_connection,
                dialog,
                editor,
                notice,
                data_viewer,
            );
        })?;

        Ok(())
    }

    pub fn connect_selected(&mut self) -> Result<()> {
        let name = self
            .selected_connection_name()
            .ok_or_else(|| anyhow::anyhow!("No connection selected"))?
            .to_string();

        let database = self
            .config
            .databases
            .get(&name)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Connection configuration not found"))?;

        let connector = create_connector(database)?;

        self.connection_manager.connect(&name, connector.as_ref())?;

        let connection = self
            .connection_manager
            .get_mut(&name)
            .ok_or_else(|| String::from("Connection not found"))?;
        let explorer = Self::load_explorer(connection, &name)?;

        self.explorer = explorer;
        self.active_connection = Some(name);

        self.screen = Screen::Workspace;
        self.focus = Focus::Explorer;

        self.notice = None;

        Ok(())
    }

    pub fn back_to_connections(&mut self) {
        self.screen = Screen::Connections;
        self.focus = Focus::Connections;
    }

    pub fn selected_connection_name(&self) -> Option<&str> {
        self.connection_names
            .get(self.selected_connection)
            .map(String::as_str)
    }

    pub fn create_connection(&mut self) {
        self.editor = ConnectionEditor::new();
        self.dialog = Dialog::Editor;
    }

    pub fn edit_connection(&mut self) {
        let Some(name) = self.selected_connection_name() else {
            return;
        };

        let Some(db) = self.config.databases.get(name) else {
            return;
        };

        self.editor = ConnectionEditor::from_config(name, db);
        self.dialog = Dialog::Editor;
    }

    pub fn delete_connection(&mut self) {
        let Some(_name) = self.selected_connection_name() else {
            return;
        };

        self.notice = None;
        self.dialog = Dialog::ConfirmDelete;
    }

    pub fn save_editor(&mut self) {
        let backup = self.config.clone();

        if let Err(error) = self.editor.validate() {
            self.notice = Some(error.to_string());
            return;
        }

        let name = self.editor.name.trim().to_string();

        // Prevent overwriting another connection.
        if let Some(original) = &self.editor.original_name {
            if original != &name && self.config.databases.contains_key(&name) {
                self.notice = Some("Connection name already exists".into());
                return;
            }
        } else if self.config.databases.contains_key(&name) {
            self.notice = Some("Connection name already exists".into());
            return;
        }

        let database = self.editor.to_config();

        if let Some(original) = &self.editor.original_name {
            if self.config.general.default_connection.as_deref() == Some(original.as_str()) {
                self.config.general.default_connection = Some(name.clone());
            }

            self.config.databases.remove(original);
        }

        self.config.databases.insert(name.clone(), database);

        // Persist to TOML.
        if let Err(error) = crate::config::save(&self.config_path, &self.config) {
            self.config = backup;
            self.notice = Some(format!("Save failed: {error}"));
            return;
        }

        self.refresh_connections(&name);

        self.dialog = Dialog::None;
        self.notice = Some(format!("Connection '{name}' saved"));
    }

    pub fn confirm_delete(&mut self) {
        let backup = self.config.clone();
        let Some(name) = self.selected_connection_name().map(str::to_string) else {
            self.dialog = Dialog::None;
            return;
        };

        self.config_backup_for_delete = self.config.databases.remove(&name);

        if self.config.general.default_connection.as_deref() == Some(&name) {
            self.config.general.default_connection = None;
        }

        if let Err(error) = crate::config::save(&self.config_path, &self.config) {
            self.config = backup;
            self.refresh_connections(&name);
            self.notice = Some(format!("Delete failed: {error}"));
            return;
        }

        self.refresh_connections("");
        self.dialog = Dialog::None;
        self.notice = Some("Connection deleted".into());
        self.config_backup_for_delete = None;
    }

    fn refresh_connections(&mut self, selected: &str) {
        self.connection_names = self.config.databases.keys().cloned().collect();

        self.connection_names.sort();

        self.selected_connection = self
            .connection_names
            .iter()
            .position(|name| name == selected)
            .unwrap_or(0);
    }

    pub fn connect(&mut self, name: &str, connector: &dyn Connector) -> Result<()> {
        self.connection_manager.connect(name, connector)?;

        self.active_connection = Some(name.to_string());

        Ok(())
    }

    pub fn disconnect(&mut self, name: &str) {
        self.connection_manager.disconnect(name);

        if self.active_connection.as_deref() == Some(name) {
            self.active_connection = None;
        }
    }

    pub fn active_connection_mut(&mut self) -> Option<&mut (dyn Connection + '_)> {
        let name = self.active_connection.as_deref()?;

        self.connection_manager.get_mut(name)
    }

    fn load_explorer(
        connection: &mut dyn crate::database::Connection,
        database_name: &str,
    ) -> Result<ExplorerState> {
        let metadata = connection
            .metadata_provider()
            .ok_or_else(|| String::from("Metadata is not supported"))?;

        let schemas = metadata.list_schemas()?;

        Ok(ExplorerState::from_metadata(database_name, schemas))
    }

    pub fn expand_selected_node(&mut self) -> Result<()> {
        let Some((kind, load_state, name)) = self
            .explorer
            .selected_node()
            .map(|node| (node.kind, node.load_state, node.name.clone()))
        else {
            return Ok(());
        };

        match kind {
            crate::ui::tree::NodeKind::Schema => {
                if load_state == LoadState::Loaded {
                    self.explorer.toggle_selected();
                    return Ok(());
                }

                if load_state == LoadState::Loading {
                    return Ok(());
                }

                self.explorer.set_selected_load_state(LoadState::Loading);

                let result = (|| {
                    let connection = self
                        .active_connection_mut()
                        .ok_or_else(|| anyhow::anyhow!("No active connection"))?;

                    let metadata = connection
                        .metadata_provider()
                        .ok_or_else(|| anyhow::anyhow!("Metadata is not supported"))?;

                    metadata.list_relations(&name)
                })();

                match result {
                    Ok(relations) => {
                        self.explorer.set_selected_schema_relations(relations);
                    }
                    Err(error) => {
                        self.explorer.set_selected_load_state(LoadState::Unloaded);
                        return Err(error.into());
                    }
                }
            }

            crate::ui::tree::NodeKind::Table => {
                if load_state == LoadState::Loaded {
                    self.explorer.toggle_selected();
                } else if load_state == LoadState::Unloaded {
                    self.explorer.set_selected_table_columns();
                }
            }

            crate::ui::tree::NodeKind::Columns => {
                if load_state == LoadState::Loaded {
                    self.explorer.toggle_selected();
                    return Ok(());
                }

                if load_state == LoadState::Loading {
                    return Ok(());
                }

                let Some((schema, table)) = self.explorer.selected_table_context() else {
                    return Err(anyhow::anyhow!("Cannot determine schema and table").into());
                };

                self.explorer.set_selected_load_state(LoadState::Loading);

                let result: Result<Vec<crate::database::metadata::Column>> = (|| {
                    let connection = self
                        .active_connection_mut()
                        .ok_or_else(|| anyhow::anyhow!("No active connection"))?;

                    let metadata = connection
                        .metadata_provider()
                        .ok_or_else(|| anyhow::anyhow!("Metadata is not supported"))?;

                    Ok(metadata.list_columns(&schema, &table)?)
                })();

                match result {
                    Ok(columns) => {
                        self.explorer.set_selected_columns(columns);
                    }
                    Err(error) => {
                        self.explorer.set_selected_load_state(LoadState::Unloaded);
                        return Err(error);
                    }
                }
            }

            _ => {
                self.explorer.toggle_selected();
            }
        }

        Ok(())
    }

    pub fn load_table_data(&mut self) {
        let Some(table) = self.data_viewer.table.clone() else {
            return;
        };

        let limit = self.data_viewer.limit;
        let offset = self.data_viewer.offset;

        self.data_viewer.begin_loading();

        let result = match self.active_connection_mut() {
            Some(connection) => match connection.table_reader() {
                Some(reader) => reader
                    .read_table(&table, limit, offset)
                    .map_err(|error| error.to_string()),

                None => Err("Table browsing is not supported".to_string()),
            },

            None => Err("No active connection".to_string()),
        };

        match result {
            Ok(result) => self.data_viewer.set_result(result),
            Err(error) => self.data_viewer.set_error(error),
        }
    }

    pub fn execute_query(&mut self) {
        let sql = self.query.text();

        if sql.trim().is_empty() {
            self.notice = Some("Query is empty".to_string());
            return;
        }

        if self.active_connection.is_none() {
            self.notice = Some("No active connection".to_string());
            return;
        }

        self.query_execution.begin();
        self.data_viewer.begin_query();

        let start = Instant::now();

        // Scope ini memastikan mutable borrow connection selesai
        // sebelum field App lainnya dimutasi.
        let result = (|| {
            let connection = self
                .active_connection_mut()
                .ok_or_else(|| "No active connection".to_string())?;

            let executor = connection
                .sql_executor()
                .ok_or_else(|| "SQL execution is not supported".to_string())?;

            executor.query(&sql).map_err(|error| error.to_string())
        })();

        let duration = start.elapsed();

        match result {
            Ok(result) => {
                let affected_rows = result.affected_rows;

                self.data_viewer.set_query_result(result);
                self.query_execution.succeed(duration, affected_rows);

                self.focus = Focus::Data;

                self.notice = Some(format!("Query executed successfully in {:.2?}", duration));
            }
            Err(error) => {
                self.data_viewer.set_error(error.clone());
                self.query_execution.fail(duration, error.clone());

                self.notice = Some(format!("Query failed in {:.2?}: {}", duration, error));
            }
        }
    }
}

fn debug_log(message: impl AsRef<str>) {
    use std::{fs::OpenOptions, io::Write};

    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/dbx-query.log")
    {
        let _ = writeln!(file, "{}", message.as_ref());
    }
}
