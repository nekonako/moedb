use crate::config::{
    Config, ConnectionConfig, DatabaseConfig, PgParams, RedisParams, parse_postgres_url,
};

pub const FORM_FIELDS: [&str; 6] = ["Name", "Host", "Port", "Database", "Username", "Password"];

/// Driver selected in the connection form (row 6, cycled with Left/Right).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormDriver {
    #[default]
    Postgres,
    Redis,
}

impl FormDriver {
    pub fn name(self) -> &'static str {
        match self {
            Self::Postgres => "PostgreSQL",
            Self::Redis => "Redis",
        }
    }

    /// Cycles through the drivers, wrapping around.
    pub fn cycle(self, delta: isize) -> Self {
        let drivers = [Self::Postgres, Self::Redis];
        let idx = usize::from(self == Self::Redis);
        drivers[((idx as isize + delta).rem_euclid(2)) as usize]
    }
}

#[derive(Debug, Clone)]
pub struct ConnectionFormState {
    pub editing_index: Option<usize>,
    pub driver: FormDriver,
    pub fields: [String; 6],
    pub active_field: usize,
    pub error: Option<String>,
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
        };
        Self {
            editing_index: Some(index),
            driver,
            fields: [cfg.name.clone(), host, port, db_name, username, password],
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
                if self.fields[2] == "6379" {
                    self.fields[2] = "5432".into();
                }
            }
            FormDriver::Redis => {
                if self.fields[2] == "5432" {
                    self.fields[2] = "6379".into();
                }
                if self.fields[3].parse::<u16>().is_err() {
                    self.fields[3] = "0".into();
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
        }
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
