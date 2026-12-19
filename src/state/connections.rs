use crate::config::{Config, ConnectionConfig, DatabaseConfig, PgParams, SslMode, parse_postgres_url};

pub const FORM_FIELDS: [&str; 7] = [
    "Name", "Host", "Port", "Database", "Username", "Password", "SSL Mode",
];

#[derive(Debug, Clone)]
pub struct ConnectionFormState {
    pub editing_index: Option<usize>,
    pub fields: [String; 6],
    pub ssl_mode: SslMode,
    pub active_field: usize,
    pub error: Option<String>,
}

impl ConnectionFormState {
    pub fn new_postgres() -> Self {
        Self {
            editing_index: None,
            fields: [
                String::new(),
                "127.0.0.1".into(),
                "5432".into(),
                "postgres".into(),
                "postgres".into(),
                String::new(),
            ],
            ssl_mode: SslMode::Disable,
            active_field: 0,
            error: None,
        }
    }

    pub fn edit_postgres(index: usize, cfg: &ConnectionConfig) -> Self {
        let DatabaseConfig::Postgres(p) = &cfg.database;
        Self {
            editing_index: Some(index),
            fields: [
                cfg.name.clone(),
                p.host.clone(),
                p.port.to_string(),
                p.db_name.clone(),
                p.username.clone(),
                p.password.clone(),
            ],
            ssl_mode: p.ssl_mode,
            active_field: 0,
            error: None,
        }
    }

    pub fn apply_url(&mut self, url: &str) -> Result<(), String> {
        let p = parse_postgres_url(url)?;
        if self.fields[0].trim().is_empty() {
            self.fields[0] = format!("{}/{}", p.host, p.db_name);
        }
        self.fields[1] = p.host;
        self.fields[2] = p.port.to_string();
        self.fields[3] = p.db_name;
        self.fields[4] = p.username;
        self.fields[5] = p.password;
        self.ssl_mode = p.ssl_mode;
        self.error = None;
        Ok(())
    }

    pub fn move_field(&mut self, delta: isize) {
        let len = FORM_FIELDS.len() as isize;
        self.active_field = ((self.active_field as isize + delta).rem_euclid(len)) as usize;
        self.error = None;
    }

    pub fn insert_char(&mut self, ch: char) {
        if self.active_field == 6 {
            if ch == ' ' {
                self.ssl_mode = self.ssl_mode.cycle();
            }
            return;
        }
        self.fields[self.active_field].push(ch);
        self.error = None;
    }

    pub fn backspace(&mut self) {
        if self.active_field == 6 {
            self.ssl_mode = self.ssl_mode.cycle();
            return;
        }
        self.fields[self.active_field].pop();
        self.error = None;
    }

    pub fn clear_field(&mut self) {
        if self.active_field == 6 {
            self.ssl_mode = SslMode::Disable;
            return;
        }
        self.fields[self.active_field].clear();
        self.error = None;
    }

    pub fn cycle_ssl_mode(&mut self) {
        self.ssl_mode = self.ssl_mode.cycle();
        self.error = None;
    }

    pub fn build(&self) -> Result<ConnectionConfig, String> {
        let name = self.fields[0].trim();
        let host = self.fields[1].trim();
        let port_str = self.fields[2].trim();
        let db_name = self.fields[3].trim();
        let username = self.fields[4].trim();
        let password = self.fields[5].clone();

        if name.is_empty() {
            return Err("Name is required".into());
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
        if db_name.is_empty() {
            return Err("Database name is required".into());
        }
        if username.is_empty() {
            return Err("Username is required".into());
        }

        Ok(ConnectionConfig {
            name: name.to_string(),
            database: DatabaseConfig::Postgres(PgParams {
                host: host.to_string(),
                port,
                db_name: db_name.to_string(),
                username: username.to_string(),
                password,
                ssl_mode: self.ssl_mode,
            }),
        })
    }
}

pub struct ConnectionsState {
    pub items: Vec<ConnectionConfig>,
    pub selected: usize,
    pub connecting: Option<String>,
}

impl ConnectionsState {
    pub fn new(config: &Config) -> Self {
        Self {
            items: config.connections.clone(),
            selected: 0,
            connecting: None,
        }
    }

    pub fn selected_config(&self) -> Option<&ConnectionConfig> {
        self.items.get(self.selected)
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let len = self.items.len() as isize;
        self.selected = ((self.selected as isize + delta).rem_euclid(len)) as usize;
    }

    pub fn upsert(&mut self, editing_index: Option<usize>, cfg: ConnectionConfig) {
        match editing_index {
            Some(i) if i < self.items.len() => {
                self.items[i] = cfg;
                self.selected = i;
            }
            _ => {
                self.items.push(cfg);
                self.selected = self.items.len() - 1;
            }
        }
    }

    pub fn to_config(&self) -> Config {
        Config {
            connections: self.items.clone(),
        }
    }
}
