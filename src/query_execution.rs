// src/query_execution.rs

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QueryStatus {
    #[default]
    Idle,
    Executing,
    Success,
    Failed,
}

#[derive(Debug, Default)]
pub struct QueryExecutionState {
    pub status: QueryStatus,
    pub duration: Option<Duration>,
    pub affected_rows: Option<u64>,
    pub error: Option<String>,
}

impl QueryExecutionState {
    pub fn begin(&mut self) {
        self.status = QueryStatus::Executing;
        self.duration = None;
        self.affected_rows = None;
        self.error = None;
    }
    pub fn succeed(&mut self, duration: Duration, affected_rows: u64) {
        self.status = QueryStatus::Success;
        self.duration = Some(duration);
        self.affected_rows = Some(affected_rows);
    }

    pub fn fail(&mut self, duration: Duration, error: String) {
        self.status = QueryStatus::Failed;
        self.duration = Some(duration);
        self.affected_rows = None;
        self.error = Some(error);
    }
}
