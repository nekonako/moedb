#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum QueryLanguage {
    Sql,
    MongoShell,
    RedisCli,
}

impl QueryLanguage {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Sql => "SQL",
            Self::MongoShell => "MongoDB",
            Self::RedisCli => "Redis",
        }
    }
}
