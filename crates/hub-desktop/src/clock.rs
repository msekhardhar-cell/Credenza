//! The [`Clock`] port backed by [`std::time::Instant`].
//!
//! A monotonic reading for animation timing, music position and timeouts
//! (hub-traits `clock`). The epoch is fixed when the clock is built, so
//! [`now`](Clock::now) returns the elapsed time since start — monotonic and
//! never wall-clock.

use std::time::Instant;

use hub_traits::{Clock, Timestamp};

/// A monotonic clock over `std::time::Instant`.
pub struct DesktopClock {
    epoch: Instant,
}

impl DesktopClock {
    /// Starts a clock whose epoch is now.
    pub fn new() -> Self {
        Self {
            epoch: Instant::now(),
        }
    }
}

impl Default for DesktopClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for DesktopClock {
    fn now(&self) -> Timestamp {
        // `Timestamp` holds nanoseconds in a u64; saturate the u128 reading
        // rather than truncating. u64 nanoseconds is ~584 years of uptime, so
        // this never saturates in practice.
        let nanos = self.epoch.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        Timestamp::from_nanos(nanos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_is_monotonic() {
        let clock = DesktopClock::new();
        let first = clock.now();
        let second = clock.now();
        assert!(second >= first, "a later reading is never earlier");
    }
}
