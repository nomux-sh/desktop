//! When the app asks for releases.

use std::time::Duration;

/// The shortest time between two checks.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// The time of the last check. The app checks at its start, then the one
/// timer of the app wakes it when [`CHECK_INTERVAL`] has passed since the
/// last check, a check that the user asked for included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CheckSchedule {
    last_ms: Option<u64>,
}

impl CheckSchedule {
    /// A schedule with no check yet: a check is due.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Notes a check at `now_ms`.
    pub fn record(&mut self, now_ms: u64) {
        self.last_ms = Some(now_ms);
    }

    /// The time to wait until the next check: zero if one is due. A clock
    /// that went back counts as a full interval, not as a longer wait.
    #[must_use]
    pub fn wait(&self, now_ms: u64) -> Duration {
        let Some(last_ms) = self.last_ms else {
            return Duration::ZERO;
        };
        let elapsed = Duration::from_millis(now_ms.saturating_sub(last_ms));
        CHECK_INTERVAL.saturating_sub(elapsed)
    }
}
