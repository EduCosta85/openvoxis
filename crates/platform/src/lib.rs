use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub struct DemoClock(i64, Instant);
impl Default for DemoClock {
    fn default() -> Self {
        Self(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
            Instant::now(),
        )
    }
}
impl meeting_core::Clock for DemoClock {
    fn now_ms(&self) -> i64 {
        self.0 + self.1.elapsed().as_millis() as i64
    }
}
pub mod capture;
