use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QueryStatus {
    #[default]
    Idle,
    Executing,
    Success,
    Failed,
}

#[derive(Default)]
pub struct QueryExecutionState {
    pub status: QueryStatus,
    pub duration: Option<Duration>,
    pub error: Option<String>,
}

impl QueryExecutionState {
    pub fn begin(&mut self) {
        self.status = QueryStatus::Executing;
        self.duration = None;
        self.error = None;
    }
    pub fn succeed(&mut self, d: Duration) {
        self.status = QueryStatus::Success;
        self.duration = Some(d);
    }
    pub fn fail(&mut self, d: Duration, e: String) {
        self.status = QueryStatus::Failed;
        self.duration = Some(d);
        self.error = Some(e);
    }
}
