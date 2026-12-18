#[derive(Debug, Clone, Default)]
pub struct Capabilities {
    pub sql: bool,
    pub transactions: bool,
    pub schemas: bool,
    pub tables: bool,
    pub views: bool,
    pub indexes: bool,
}
