use crate::config::{
    Config, ConnectionConfig, DatabaseConfig, MongoParams, MySqlParams, PgParams, Project,
    RedisParams, SqliteParams, parse_mongo_url, parse_mysql_url, parse_postgres_url,
};

pub const FORM_FIELDS: [&str; 6] = ["Name", "Host", "Port", "Database", "Username", "Password"];

/// Driver selected in the connection form (row 6, cycled with Left/Right).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormDriver {
    #[default]
    Postgres,
    Redis,
    Mongo,
    Mysql,
    Sqlite,
}

impl FormDriver {
    pub fn name(self) -> &'static str {
        match self {
            Self::Postgres => "PostgreSQL",
            Self::Redis => "Redis",
            Self::Mongo => "MongoDB",
            Self::Mysql => "MySQL / MariaDB",
            Self::Sqlite => "SQLite",
        }
    }

    /// Cycles through the drivers, wrapping around.
    pub fn cycle(self, delta: isize) -> Self {
        let drivers = [
            Self::Postgres,
            Self::Redis,
            Self::Mongo,
            Self::Mysql,
            Self::Sqlite,
        ];
        let idx = match self {
            Self::Postgres => 0,
            Self::Redis => 1,
            Self::Mongo => 2,
            Self::Mysql => 3,
            Self::Sqlite => 4,
        };
        drivers[((idx as isize + delta).rem_euclid(5)) as usize]
    }
}

#[derive(Debug, Clone)]
pub struct ConnectionFormState {
    pub editing_index: Option<usize>,
    pub driver: FormDriver,
    pub fields: [String; 6],
    pub active_field: usize,
    pub error: Option<String>,
    /// Set when a pasted/imported URL carried a `sslmode` parameter; surfaced
    /// on submit because moedb connects without TLS regardless of the mode.
    pub sslmode_note: Option<String>,
}

impl ConnectionFormState {
    pub fn new_postgres() -> Self {
        Self {
            editing_index: None,
            driver: FormDriver::Postgres,
            fields: [
                String::new(),
                "127.0.0.1".into(),
                "5432".into(),
                "postgres".into(),
                "postgres".into(),
                String::new(),
            ],
            active_field: 0,
            error: None,
            sslmode_note: None,
        }
    }

    /// Prefill the form from a stored connection (any driver). TODO(driver-form):
    /// field labels/visibility should become driver-aware; Redis has no username.
    pub fn edit(index: usize, cfg: &ConnectionConfig) -> Self {
        let (driver, host, port, db_name, username, password) = match &cfg.database {
            DatabaseConfig::Postgres(p) => (
                FormDriver::Postgres,
                p.host.clone(),
                p.port.to_string(),
                p.db_name.clone(),
                p.username.clone(),
                p.password.clone(),
            ),
            DatabaseConfig::Redis(p) => (
                FormDriver::Redis,
                p.host.clone(),
                p.port.to_string(),
                p.db.to_string(),
                String::new(),
                p.password.clone(),
            ),
            DatabaseConfig::Mongo(p) => (
                FormDriver::Mongo,
                p.host.clone(),
                p.port.to_string(),
                p.db.clone(),
                p.username.clone(),
                p.password.clone(),
            ),
            DatabaseConfig::Mysql(p) => (
                FormDriver::Mysql,
                p.host.clone(),
                p.port.to_string(),
                p.db.clone(),
                p.username.clone(),
                p.password.clone(),
            ),
            DatabaseConfig::Sqlite(p) => (
                FormDriver::Sqlite,
                String::new(),
                "0".into(),
                p.path.clone(),
                String::new(),
                String::new(),
            ),
        };
        Self {
            editing_index: Some(index),
            driver,
            fields: [cfg.name.clone(), host, port, db_name, username, password],
            active_field: 0,
            error: None,
            sslmode_note: None,
        }
    }

    pub fn apply_url(&mut self, url: &str) -> Result<(), String> {
        match self.driver {
            FormDriver::Postgres => {
                let p = parse_postgres_url(url)?;
                if self.fields[0].trim().is_empty() {
                    self.fields[0] = format!("{}/{}", p.host, p.db_name);
                }
                self.fields[1] = p.host;
                self.fields[2] = p.port.to_string();
                self.fields[3] = p.db_name;
                self.fields[4] = p.username;
                self.fields[5] = p.password;
                // sslmode=disable is a no-op anyway; other values deserve a warning.
                self.sslmode_note =
                    crate::config::url_sslmode(url).filter(|m| !m.eq_ignore_ascii_case("disable"));
            }
            FormDriver::Mongo => {
                let m = parse_mongo_url(url)?;
                if self.fields[0].trim().is_empty() {
                    self.fields[0] = format!("{}/{}", m.host, m.db);
                }
                self.fields[1] = m.host;
                self.fields[2] = m.port.to_string();
                self.fields[3] = m.db;
                self.fields[4] = m.username;
                self.fields[5] = m.password;
                // No auth-db field in the form; empty = driver default.
            }
            FormDriver::Mysql => {
                let m = parse_mysql_url(url)?;
                if self.fields[0].trim().is_empty() {
                    self.fields[0] = format!("{}/{}", m.host, m.db);
                }
                self.fields[1] = m.host;
                self.fields[2] = m.port.to_string();
                self.fields[3] = m.db;
                self.fields[4] = m.username;
                self.fields[5] = m.password;
            }
            FormDriver::Sqlite => {
                // sqlite:///abs/path.db → path; bare paths paste through.
                let path = url
                    .strip_prefix("sqlite://")
                    .map(|rest| {
                        let rest = rest.strip_prefix('/').unwrap_or(rest);
                        format!("/{rest}")
                    })
                    .unwrap_or_else(|| url.to_string());
                if self.fields[0].trim().is_empty() {
                    self.fields[0] = format!("sqlite/{}", path);
                }
                self.fields[3] = path;
            }
            FormDriver::Redis => {
                // Redis URLs (redis://…) don't map onto the host/port/db
                // fields cleanly; paste the pieces into the fields instead.
                self.error = Some("paste host/port/db into the fields for redis".to_string());
                return Err("redis URL pasting is not supported".to_string());
            }
        }
        self.error = None;
        Ok(())
    }

    pub fn move_field(&mut self, delta: isize) {
        // +1: the driver row sits after the six text fields.
        let len = (FORM_FIELDS.len() + 1) as isize;
        self.active_field = ((self.active_field as isize + delta).rem_euclid(len)) as usize;
        self.error = None;
    }

    /// Switches the driver and adjusts defaults that don't carry over:
    /// port 5432 <-> 6379, database "postgres" <-> index "0".
    pub fn cycle_driver(&mut self, delta: isize) {
        self.driver = self.driver.cycle(delta);
        match self.driver {
            FormDriver::Postgres => {
                if self.fields[2] == "6379" || self.fields[2] == "27017" {
                    self.fields[2] = "5432".into();
                }
            }
            FormDriver::Redis => {
                if self.fields[2] == "5432" || self.fields[2] == "27017" {
                    self.fields[2] = "6379".into();
                }
                if self.fields[3].parse::<u16>().is_err() {
                    self.fields[3] = "0".into();
                }
            }
            FormDriver::Mongo => {
                if self.fields[2] == "5432" || self.fields[2] == "6379" {
                    self.fields[2] = "27017".into();
                }
                if self.fields[3] == "0" || self.fields[3].is_empty() {
                    self.fields[3] = "test".into();
                }
            }
            FormDriver::Mysql => {
                if self.fields[2] == "5432" || self.fields[2] == "6379" {
                    self.fields[2] = "3306".into();
                }
                if self.fields[3] == "0" || self.fields[3].is_empty() {
                    self.fields[3] = "mysql".into();
                }
            }
            FormDriver::Sqlite => {
                // No host/port; the Database field is the file path.
                if self.fields[3].is_empty() {
                    self.fields[3] = "moedb.db".into();
                }
            }
        }
        self.error = None;
    }

    pub fn insert_char(&mut self, ch: char) {
        if self.active_field == FORM_FIELDS.len() {
            return; // Driver row: cycled with Left/Right, not typed.
        }
        self.fields[self.active_field].push(ch);
        self.error = None;
    }

    pub fn backspace(&mut self) {
        if self.active_field == FORM_FIELDS.len() {
            return;
        }
        self.fields[self.active_field].pop();
        self.error = None;
    }

    pub fn clear_field(&mut self) {
        if self.active_field == FORM_FIELDS.len() {
            return;
        }
        self.fields[self.active_field].clear();
        self.error = None;
    }

    pub fn build(&self) -> Result<ConnectionConfig, String> {
        let name = self.fields[0].trim();
        let host = self.fields[1].trim();
        let port_str = self.fields[2].trim();
        let db_field = self.fields[3].trim();
        let username = self.fields[4].trim();
        let password = self.fields[5].clone();

        if name.is_empty() {
            return Err("Name is required".into());
        }

        if self.driver == FormDriver::Sqlite {
            // SQLite is a local file: only the name and path matter.
            if db_field.is_empty() {
                return Err("Path is required".into());
            }
            return Ok(ConnectionConfig {
                name: name.to_string(),
                database: DatabaseConfig::Sqlite(SqliteParams {
                    path: db_field.to_string(),
                }),
                default_mode: None,
                locked_mode: None,
            });
        }

        if host.is_empty() {
            return Err("Host is required".into());
        }
        let port: u16 = port_str
            .parse()
            .map_err(|_| "Port must be a number (1-65535)".to_string())?;
        if port == 0 {
            return Err("Port must be between 1 and 65535".into());
        }
        if db_field.is_empty() {
            return Err("Database is required".into());
        }

        match self.driver {
            FormDriver::Postgres => {
                if username.is_empty() {
                    return Err("Username is required".into());
                }
                Ok(ConnectionConfig {
                    name: name.to_string(),
                    database: DatabaseConfig::Postgres(PgParams {
                        host: host.to_string(),
                        port,
                        db_name: db_field.to_string(),
                        username: username.to_string(),
                        password,
                    }),
                    default_mode: None,
                    locked_mode: None,
                })
            }
            FormDriver::Redis => {
                let db: u16 = db_field
                    .parse()
                    .map_err(|_| "Redis database must be an index (0-255)".to_string())?;
                if db > 255 {
                    return Err("Redis database index must be 0-255".into());
                }
                Ok(ConnectionConfig {
                    name: name.to_string(),
                    database: DatabaseConfig::Redis(RedisParams {
                        host: host.to_string(),
                        port,
                        db,
                        password,
                    }),
                    default_mode: None,
                    locked_mode: None,
                })
            }
            FormDriver::Mongo => {
                // Username is optional here (local/unauthenticated servers).
                Ok(ConnectionConfig {
                    name: name.to_string(),
                    database: DatabaseConfig::Mongo(MongoParams {
                        host: host.to_string(),
                        port,
                        db: db_field.to_string(),
                        username: username.to_string(),
                        password,
                        // No auth-db field in the form; empty = driver default.
                        auth_db: String::new(),
                    }),
                    default_mode: None,
                    locked_mode: None,
                })
            }
            FormDriver::Mysql => Ok(ConnectionConfig {
                name: name.to_string(),
                database: DatabaseConfig::Mysql(MySqlParams {
                    host: host.to_string(),
                    port,
                    db: db_field.to_string(),
                    username: username.to_string(),
                    password,
                }),
                default_mode: None,
                locked_mode: None,
            }),
            FormDriver::Sqlite => unreachable!("handled above"),
        }
    }
}

/// One visible row of the project tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeRow {
    /// A project node; its connections appear below when expanded.
    Project(usize),
    /// A connection nested under `project`.
    Conn { project: usize, conn: usize },
}

pub struct ConnectionsState {
    /// Connections of the target project (`open_project`) — kept in sync
    /// with the tree selection so the existing form/CRUD machinery works.
    pub items: Vec<ConnectionConfig>,
    /// Index into `items` of the selected connection row.
    pub selected: usize,
    pub connecting: Option<String>,
    /// All saved projects — the canonical source of truth for persistence.
    pub projects: Vec<Project>,
    /// Collapse flags, parallel to `projects` (true = expanded).
    pub expanded: Vec<bool>,
    /// Flat index into [`ConnectionsState::visible_rows`].
    pub tree_selected: usize,
    /// Index into `projects` targeted by connection CRUD (mirrors `items`).
    pub open_project: Option<usize>,
}

impl ConnectionsState {
    pub fn new(config: &Config) -> Self {
        let mut s = Self {
            items: Vec::new(),
            selected: 0,
            connecting: None,
            projects: config.projects.clone(),
            expanded: vec![true; config.projects.len()],
            tree_selected: 0,
            open_project: None,
        };
        s.sync_target();
        s
    }

    /// The flat list of rows currently visible in the tree.
    pub fn visible_rows(&self) -> Vec<TreeRow> {
        let mut rows = Vec::new();
        for (p, proj) in self.projects.iter().enumerate() {
            rows.push(TreeRow::Project(p));
            if self.expanded.get(p).copied().unwrap_or(true) {
                for c in 0..proj.connections.len() {
                    rows.push(TreeRow::Conn {
                        project: p,
                        conn: c,
                    });
                }
            }
        }
        rows
    }

    pub fn selected_row(&self) -> Option<TreeRow> {
        self.visible_rows().get(self.tree_selected).copied()
    }

    /// Row index of the connection at (`project`, `conn`), if visible.
    pub fn row_of(&self, project: usize, conn: usize) -> Option<usize> {
        self.visible_rows()
            .iter()
            .position(|r| *r == TreeRow::Conn { project, conn })
    }

    /// Move the tree cursor (clamped, no wrap) and re-sync the target project.
    pub fn move_selection(&mut self, delta: isize) {
        let len = self.visible_rows().len();
        if len == 0 {
            return;
        }
        let next = (self.tree_selected as isize + delta).clamp(0, len as isize - 1) as usize;
        self.tree_selected = next;
        self.sync_target();
    }

    pub fn jump_top(&mut self) {
        self.tree_selected = 0;
        self.sync_target();
    }

    pub fn jump_bottom(&mut self) {
        let len = self.visible_rows().len();
        if len > 0 {
            self.tree_selected = len - 1;
        }
        self.sync_target();
    }

    /// Toggle the fold state of the selected project — or of the project a
    /// selected connection belongs to.
    pub fn toggle_selected(&mut self) {
        if let Some(TreeRow::Project(p)) = self.selected_row() {
            if let Some(e) = self.expanded.get_mut(p) {
                *e = !*e;
            }
        } else if let Some(TreeRow::Conn { project, .. }) = self.selected_row() {
            if let Some(e) = self.expanded.get_mut(project) {
                *e = !*e;
            }
        }
    }

    /// Select project `index` (expand + cursor + sync). Convenience for tests
    /// and programmatic jumps.
    #[allow(dead_code)]
    pub fn open_project_at(&mut self, index: usize) {
        if index >= self.projects.len() {
            return;
        }
        if let Some(e) = self.expanded.get_mut(index) {
            *e = true;
        }
        let rows = self.visible_rows();
        if let Some(pos) = rows.iter().position(|r| *r == TreeRow::Project(index)) {
            self.tree_selected = pos;
        }
        self.sync_target();
    }

    /// Re-derive `open_project` / `items` / `selected` from the tree cursor.
    pub fn sync_target(&mut self) {
        match self.selected_row() {
            Some(TreeRow::Project(p)) => {
                self.open_project = Some(p);
                self.items = self.projects[p].connections.clone();
                self.selected = 0;
            }
            Some(TreeRow::Conn { project, conn }) => {
                self.open_project = Some(project);
                self.items = self.projects[project].connections.clone();
                self.selected = conn;
            }
            None => {
                self.open_project = None;
                self.items = Vec::new();
                self.selected = 0;
            }
        }
    }

    /// After `projects` changes (CRUD, config reload): fix `expanded`'s
    /// length, clamp the cursor, and re-sync the target.
    pub fn clamp_tree(&mut self) {
        self.expanded.resize(self.projects.len(), true);
        let len = self.visible_rows().len();
        if len == 0 {
            self.tree_selected = 0;
        } else if self.tree_selected >= len {
            self.tree_selected = len - 1;
        }
        self.sync_target();
    }

    /// Move the tree cursor to the named connection's row, expanding its
    /// project. Returns false when no such connection exists.
    pub fn move_to_connection(&mut self, name: &str) -> bool {
        for (pi, p) in self.projects.iter().enumerate() {
            if let Some(ci) = p.connections.iter().position(|c| c.name == name) {
                if let Some(e) = self.expanded.get_mut(pi) {
                    *e = true;
                }
                if let Some(row) = self.row_of(pi, ci) {
                    self.tree_selected = row;
                    self.sync_target();
                    return true;
                }
            }
        }
        false
    }

    /// Find a saved connection by name across all projects (e.g. for
    /// locked-mode lookups and palette connects).
    pub fn find_config(&self, name: &str) -> Option<&ConnectionConfig> {
        self.projects
            .iter()
            .flat_map(|p| p.connections.iter())
            .find(|c| c.name == name)
    }

    pub fn to_config(&self) -> Config {
        Config {
            projects: self.projects.clone(),
            connections: Vec::new(),
        }
    }
}
