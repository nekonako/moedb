use std::io::{Stdout, stdout};

use crossterm::{
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{Terminal, backend::CrosstermBackend};

use crate::{
    config::{self, Config},
    database::{Connection, ConnectionManager, Connector, create_connector},
    ui::tree::LoadState,
};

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
pub enum EditorMode {
    Create,
    Edit,
}
//
// #[derive(Debug, Clone, Copy, PartialEq, Eq)]
// pub enum ConnectionField {
//     Name,
//     Driver,
//     Host,
//     Port,
//     Database,
//     Username,
//     Password,
// }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    None,
    Editor,
    ConfirmDelete,
}

// #[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionEditor {
    pub mode: EditorMode,
    pub original_name: Option<String>,

    pub name: String,
    pub driver: String,
    pub host: String,
    pub port: String,
    pub database: String,
    pub username: String,
    pub password: String,

    pub selected_field: usize,
    // pub editing: bool,
}

impl ConnectionEditor {
    pub fn new() -> Self {
        Self {
            mode: EditorMode::Create,
            original_name: None,
            name: String::new(),
            driver: "postgres".into(),
            host: "localhost".into(),
            port: "5432".into(),
            database: "postgres".into(),
            username: "postgres".into(),
            password: String::new(),
            selected_field: 0,
            // editing: false,
        }
    }

    pub fn from_config(name: &str, db: &crate::config::Database) -> Self {
        Self {
            mode: EditorMode::Edit,
            original_name: Some(name.to_string()),

            name: name.to_string(),
            driver: db.driver.clone(),
            host: db.host.clone(),
            port: db.port.to_string(),
            database: db.db_name.clone(),
            username: db.username.clone(),
            password: db.password.clone(),

            selected_field: 0,
            // editing: false,
        }
    }

    pub fn fields(&self) -> [&str; 7] {
        [
            "Name", "Driver", "Host", "Port", "Database", "Username", "Password",
        ]
    }

    pub fn field_value(&self, index: usize) -> &str {
        match index {
            0 => &self.name,
            1 => &self.driver,
            2 => &self.host,
            3 => &self.port,
            4 => &self.database,
            5 => &self.username,
            6 => &self.password,
            _ => "",
        }
    }

    pub fn field_value_mut(&mut self, index: usize) -> &mut String {
        match index {
            0 => &mut self.name,
            1 => &mut self.driver,
            2 => &mut self.host,
            3 => &mut self.port,
            4 => &mut self.database,
            5 => &mut self.username,
            6 => &mut self.password,
            _ => unreachable!(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err("Connection name cannot be empty".into());
        }

        if self.host.trim().is_empty() {
            return Err("Host cannot be empty".into());
        }

        if self.database.trim().is_empty() {
            return Err("Database cannot be empty".into());
        }

        if self.username.trim().is_empty() {
            return Err("Username cannot be empty".into());
        }

        if self.port.parse::<u16>().is_err() {
            return Err("Port must be between 0 and 65535".into());
        }

        if self.driver != "postgres" {
            return Err("Only PostgreSQL is supported currently".into());
        }

        Ok(())
    }

    pub fn to_config(&self) -> crate::config::Database {
        crate::config::Database {
            driver: self.driver.clone(),
            host: self.host.clone(),
            port: self.port.parse().unwrap_or(5432),
            db_name: self.database.clone(),
            username: self.username.clone(),
            password: self.password.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueryEditor {
    pub lines: Vec<String>,
    pub cursor_row: usize,
    pub cursor_col: usize,
}

impl Default for QueryEditor {
    fn default() -> Self {
        Self {
            lines: vec![String::new()],
            cursor_row: 0,
            cursor_col: 0,
        }
    }
}

impl QueryEditor {
    fn byte_index(line: &str, col: usize) -> usize {
        line.char_indices()
            .nth(col)
            .map(|(index, _)| index)
            .unwrap_or(line.len())
    }

    pub fn insert_char(&mut self, ch: char) {
        let line = &mut self.lines[self.cursor_row];
        let index = Self::byte_index(line, self.cursor_col);

        line.insert(index, ch);
        self.cursor_col += 1;
    }

    pub fn insert_newline(&mut self) {
        let line = &mut self.lines[self.cursor_row];
        let index = Self::byte_index(line, self.cursor_col);

        let remaining = line.split_off(index);

        self.lines.insert(self.cursor_row + 1, remaining);

        self.cursor_row += 1;
        self.cursor_col = 0;
    }

    pub fn backspace(&mut self) {
        if self.cursor_col > 0 {
            let line = &mut self.lines[self.cursor_row];

            let start = Self::byte_index(line, self.cursor_col - 1);
            let end = Self::byte_index(line, self.cursor_col);

            line.replace_range(start..end, "");
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            let current = self.lines.remove(self.cursor_row);

            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();

            self.lines[self.cursor_row].push_str(&current);
        }
    }

    pub fn delete(&mut self) {
        let line = &mut self.lines[self.cursor_row];
        let length = line.chars().count();

        if self.cursor_col < length {
            let start = Self::byte_index(line, self.cursor_col);
            let end = Self::byte_index(line, self.cursor_col + 1);

            line.replace_range(start..end, "");
        } else if self.cursor_row + 1 < self.lines.len() {
            let next = self.lines.remove(self.cursor_row + 1);
            self.lines[self.cursor_row].push_str(&next);
        }
    }

    pub fn move_left(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();
        }
    }

    pub fn move_right(&mut self) {
        let length = self.lines[self.cursor_row].chars().count();

        if self.cursor_col < length {
            self.cursor_col += 1;
        } else if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;
            self.cursor_col = 0;
        }
    }

    pub fn move_up(&mut self) {
        if self.cursor_row > 0 {
            self.cursor_row -= 1;

            self.cursor_col = self
                .cursor_col
                .min(self.lines[self.cursor_row].chars().count());
        }
    }

    pub fn move_down(&mut self) {
        if self.cursor_row + 1 < self.lines.len() {
            self.cursor_row += 1;

            self.cursor_col = self
                .cursor_col
                .min(self.lines[self.cursor_row].chars().count());
        }
    }

    pub fn move_home(&mut self) {
        self.cursor_col = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor_col = self.lines[self.cursor_row].chars().count();
    }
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

    // Workspace
    pub selected_table: usize,
    pub selected_row: usize,

    pub explorer: ExplorerState,

    pub dialog: Dialog,
    pub editor: ConnectionEditor,
    pub notice: Option<String>,

    pub query: QueryEditor,

    pub connection_manager: ConnectionManager,
    pub active_connection: Option<String>,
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

            selected_table: 0,
            selected_row: 0,

            explorer: ExplorerState::mock(),

            dialog: Dialog::None,
            editor: ConnectionEditor::new(),
            notice: None,

            query: QueryEditor::default(),

            connection_manager: ConnectionManager::default(),
            active_connection: None,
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
        let selected_table = self.selected_table;
        let selected_row = self.selected_row;
        let explorer = &self.explorer;
        let dialog = self.dialog;
        let editor = &self.editor;
        let notice = self.notice.as_deref();
        let query = &self.query;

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
                selected_table,
                selected_row,
                dialog,
                editor,
                notice,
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
        self.selected_table = 0;
        self.selected_row = 0;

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
        let Some(name) = self.selected_connection_name() else {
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
}
