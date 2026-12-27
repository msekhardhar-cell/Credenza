//! The clock port: a monotonic time source the core reads.
//!
//! Under the launcher model (ADR-0012) there are no virtual clocks or a
//! vsync-locked present loop — that machinery belonged to the superseded
//! compositor design. The core still needs *one* honest monotonic reading for
//! animation timing, music-track position and timeouts, and it must get it
//! through a port so the core stays testable with a fake clock instead of real
//! elapsed time.

use std::ops::Add;
use std::time::Duration;

/// A monotonic point in time, measured as the elapsed [`Duration`] since the
/// clock's fixed epoch.
///
/// It is not wall-clock time and never moves backwards. It is kept distinct
/// from a plain `Duration` so a point in time is never accidentally used as an
/// interval (or vice versa).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Timestamp(Duration);

impl Timestamp {
    /// The epoch itself.
    pub const ZERO: Timestamp = Timestamp(Duration::ZERO);

    /// A timestamp `nanos` nanoseconds after the epoch.
    pub const fn from_nanos(nanos: u64) -> Self {
        Timestamp(Duration::from_nanos(nanos))
    }

    /// The elapsed duration since the epoch.
    pub const fn since_epoch(self) -> Duration {
        self.0
    }

    /// The duration from `earlier` to `self`, saturating to zero when `earlier`
    /// is actually the later of the two (which a monotonic clock never
    /// produces, but the saturation keeps the result panic-free regardless).
    pub fn saturating_duration_since(self, earlier: Timestamp) -> Duration {
        self.0.saturating_sub(earlier.0)
    }
}

impl Add<Duration> for Timestamp {
    type Output = Timestamp;

    /// Advances a timestamp by a duration, saturating at the end of the
    /// representable range rather than panicking on overflow.
    fn add(self, rhs: Duration) -> Timestamp {
        Timestamp(self.0.saturating_add(rhs))
    }
}

/// The monotonic clock the core reads for all timing.
///
/// Implementations must be monotonic: a later call to [`now`] never returns an
/// earlier [`Timestamp`] than a previous call. The desktop adapter backs this
/// with [`std::time::Instant`]; a test backs it with a manually advanced fake.
///
/// [`now`]: Clock::now
pub trait Clock {
    /// The current monotonic timestamp.
    fn now(&self) -> Timestamp;
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn timestamp_arithmetic_is_saturating() {
        let base = Timestamp::from_nanos(1_000);
        assert_eq!(
            (base + Duration::from_nanos(500)).since_epoch().as_nanos(),
            1_500
        );

        let later = Timestamp::from_nanos(2_000);
        assert_eq!(
            later.saturating_duration_since(base),
            Duration::from_nanos(1_000)
        );
        // The reverse direction saturates to zero rather than panicking.
        assert_eq!(base.saturating_duration_since(later), Duration::ZERO);
    }

    /// A clock the test drives by hand, proving the port is implementable
    /// without any real time source.
    struct FakeClock {
        elapsed: Cell<Duration>,
    }

    impl Clock for FakeClock {
        fn now(&self) -> Timestamp {
            Timestamp(self.elapsed.get())
        }
    }

    #[test]
    fn a_fake_clock_can_back_the_port() {
        let clock = FakeClock {
            elapsed: Cell::new(Duration::ZERO),
        };
        assert_eq!(clock.now(), Timestamp::ZERO);

        clock.elapsed.set(Duration::from_millis(40));
        assert_eq!(clock.now(), Timestamp::from_nanos(40_000_000));
    }
}
