use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QueryStatus {
    #[default]
    Idle,
    Executing,
    Success,
    Failed,
    Cancelled,
}

#[derive(Default)]
pub struct QueryExecutionState {
    pub status: QueryStatus,
    pub duration: Option<Duration>,
    pub error: Option<String>,
    pub request_id: u64,
}

impl QueryExecutionState {
    pub fn begin(&mut self) -> u64 {
        self.request_id = self.request_id.wrapping_add(1);
        self.status = QueryStatus::Executing;
        self.duration = None;
        self.error = None;
        self.request_id
    }

    pub fn succeed(&mut self, d: Duration) {
        self.status = QueryStatus::Success;
        self.duration = Some(d);
        self.error = None;
    }

    pub fn fail(&mut self, d: Duration, e: String) {
        self.status = QueryStatus::Failed;
        self.duration = Some(d);
        self.error = Some(e);
    }

    pub fn cancel(&mut self, d: Duration) {
        self.status = QueryStatus::Cancelled;
        self.duration = Some(d);
        self.error = Some("Query cancelled".into());
    }
}
