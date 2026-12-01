//! The state of the connection to the daemon, and the rules of its retries.
//!
//! - A dropped connection is [`Link::Down`]: the client shows the reason and
//!   sends no keys. The keys typed while down are dropped, not queued.
//! - A connection that cannot be made, and that a new attempt does not
//!   change (an unknown host key, a refused key), is [`Link::Blocked`]: the
//!   client waits for the user.
//! - A down link is tried again with [`RetryBackoff`]: 1 s, 2 s, 5 s, then
//!   each 10 s.
//! - A gap of the clock longer than [`WAKE_GAP`] means that the system slept:
//!   the connection is tested at once ([`slept`]).

use std::time::{Duration, SystemTime};

use crate::{HostFinding, HostKeyProblem};

/// The pauses before the attempts to connect, in order. The last one repeats.
const RETRY_PAUSES: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
];

/// The gap of the clock between two checks that means that the system slept.
pub const WAKE_GAP: Duration = Duration::from_secs(5);

/// Whether the connection to the daemon is up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// The client has a connection to the daemon.
    Up,
    /// The first connection of a remote host is on its way.
    Connecting,
    /// The connection dropped or cannot be made. `reason` is in English for
    /// the user. The client tries again by itself.
    Down {
        /// Why the connection is down.
        reason: String,
    },
    /// The connection cannot be made, and the same attempt gives the same
    /// result. The client tries again only when the user asks.
    Blocked {
        /// Why the connection is not made, in English for the user.
        reason: String,
    },
    /// The host answered the probe and needs a change that only the user
    /// may start: the programs of nomux are missing or older. Nothing is
    /// written on the host until the user presses the button.
    NeedsInstall(HostFinding),
    /// The host sent a key that the client does not trust. The user decides
    /// for an unknown key; a changed key stays refused.
    KeyProblem(HostKeyProblem),
}

impl Link {
    /// `true` if the keys of the user go to the session.
    #[must_use]
    pub fn forwards_input(&self) -> bool {
        matches!(self, Self::Up)
    }
}

/// The pauses between the attempts to connect. The count restarts when a
/// connection is made.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetryBackoff {
    failed_attempts: usize,
}

impl RetryBackoff {
    /// The pause before the next attempt. Counts the attempt.
    pub fn next_pause(&mut self) -> Duration {
        let index = self.failed_attempts.min(RETRY_PAUSES.len() - 1);
        self.failed_attempts = self.failed_attempts.saturating_add(1);
        RETRY_PAUSES[index]
    }

    /// Starts the pauses again from the first one.
    pub fn reset(&mut self) {
        self.failed_attempts = 0;
    }
}

/// `true` if the clock moved more than [`WAKE_GAP`] from `previous` to `now`:
/// the system slept between the two checks.
#[must_use]
pub fn slept(previous: SystemTime, now: SystemTime) -> bool {
    now.duration_since(previous)
        .is_ok_and(|elapsed| elapsed > WAKE_GAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pauses_are_one_two_five_then_ten_seconds() {
        let mut backoff = RetryBackoff::default();
        let pauses: Vec<u64> = (0..6).map(|_| backoff.next_pause().as_secs()).collect();

        assert_eq!(pauses, [1, 2, 5, 10, 10, 10]);
    }

    #[test]
    fn a_connection_restarts_the_pauses() {
        let mut backoff = RetryBackoff::default();
        backoff.next_pause();
        backoff.next_pause();
        backoff.reset();

        assert_eq!(backoff.next_pause(), Duration::from_secs(1));
    }

    #[test]
    fn keys_are_dropped_while_the_link_is_down() {
        let down = Link::Down {
            reason: "the daemon closed the connection".to_owned(),
        };

        assert!(Link::Up.forwards_input());
        assert!(!down.forwards_input());
    }

    #[test]
    fn a_gap_longer_than_the_wake_gap_is_a_sleep() {
        let start = SystemTime::UNIX_EPOCH;

        assert!(slept(start, start + Duration::from_secs(60)));
        assert!(!slept(start, start + Duration::from_secs(1)));
        assert!(!slept(start + Duration::from_secs(60), start));
    }
}
