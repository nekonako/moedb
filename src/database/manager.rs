use std::collections::HashMap;

use super::{Connection, Connector};

pub struct ConnectionManager {
    connections: HashMap<String, Box<dyn Connection>>,
}

impl ConnectionManager {
    pub fn new() -> Self {
        Self {
            connections: HashMap::new(),
        }
    }

    pub fn connect(
        &mut self,
        name: impl Into<String>,
        connector: &dyn Connector,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let name = name.into();

        let connection = connector.connect()?;

        self.connections.insert(name, connection);

        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&dyn Connection> {
        self.connections.get(name).map(Box::as_ref)
    }

    pub fn disconnect(&mut self, name: &str) {
        self.connections.remove(name);
    }

    pub fn is_connected(&self, name: &str) -> bool {
        self.connections.contains_key(name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut dyn Connection> {
        match self.connections.get_mut(name) {
            Some(connection) => Some(connection.as_mut()),
            None => None,
        }
    }
}

impl Default for ConnectionManager {
    fn default() -> Self {
        Self::new()
    }
}
