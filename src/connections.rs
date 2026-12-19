use crate::config::Database;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Create,
    Edit,
}

#[derive(Debug, Clone)]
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
}

impl Default for ConnectionEditor {
    fn default() -> Self {
        Self::new()
    }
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
        }
    }

    pub fn from_config(name: &str, db: &Database) -> Self {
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
        }
    }

    pub fn fields(&self) -> [&str; 7] {
        [
            "Name",
            "Driver",
            "Host",
            "Port",
            "Database",
            "Username",
            "Password",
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

    pub fn validate(&self) -> Result<(), String> {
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

    pub fn to_config(&self) -> Database {
        Database {
            driver: self.driver.clone(),
            host: self.host.clone(),
            port: self.port.parse().unwrap_or(5432),
            db_name: self.database.clone(),
            username: self.username.clone(),
            password: self.password.clone(),
        }
    }
}
