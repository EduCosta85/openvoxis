use serde::Serialize;

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    Completed,
    Interrupted,
}

#[derive(Serialize, Debug)]
pub struct Session {
    pub id: String,
    pub started_ms: i64,
    pub duration_ms: i64,
    pub status: Status,
    pub title: String,
    pub notes: String,
    pub tags: String,
    pub starred: bool,
    pub transcript: String,
}

pub trait Clock {
    fn now_ms(&self) -> i64;
}

pub fn elapsed(start: i64, now: i64) -> i64 {
    now.saturating_sub(start).max(0)
}

#[test]
fn backwards_clock_never_produces_negative_duration() {
    assert_eq!(elapsed(20, 10), 0)
}
