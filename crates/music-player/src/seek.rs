//! Going elsewhere in a track, as the controls over a video do it (`controls.lua` in
//! `hub-players`), so both change together: a press goes one step, and a button that is held
//! goes on, faster and faster, until it is let go.

use std::time::{Duration, Instant};

/// How far one press goes.
pub const STEP: Duration = Duration::from_secs(10);
/// How long a button is held before it goes on.
const HOLD_AFTER: Duration = Duration::from_millis(400);
/// How fast it then begins, in seconds of the track per second, and how many times faster it is
/// after each second.
const SLOWEST: f64 = 10.0;
const FASTER: f64 = 2.0;
/// The most there is: all of the track in so many seconds, but at least so fast.
const ALL_IN: f64 = 15.0;
const FASTEST: f64 = 30.0;
/// So much of a track is left at least, after a step and while going on. The next one is
/// another button.
const LEFT_BY_STEP: Duration = Duration::from_secs(1);
const LEFT: Duration = Duration::from_secs(5);

/// One step from `at` in a track that is so long.
pub fn step(at: Duration, ahead: bool, length: Duration) -> Duration {
    if ahead {
        (at + STEP).min(length.saturating_sub(LEFT_BY_STEP))
    } else {
        at.saturating_sub(STEP)
    }
}

/// A button to the side that is held.
#[derive(Debug)]
pub struct Hold {
    pub ahead: bool,
    /// The number of the track. Another one may begin meanwhile.
    pub track: u64,
    since: Instant,
    going: Option<Going>,
}

#[derive(Debug)]
struct Going {
    /// In seconds, as the steps are small.
    to: f64,
    since: Instant,
    last: Instant,
}

impl Hold {
    pub fn new(ahead: bool, track: u64, now: Instant) -> Self {
        Self {
            ahead,
            track,
            since: now,
            going: None,
        }
    }

    /// Goes on up to `now`, once it was held long enough. The track is `at` a place and so long.
    pub fn go_on(&mut self, now: Instant, at: Duration, length: Duration) {
        if now.saturating_duration_since(self.since) < HOLD_AFTER {
            return;
        }
        let going = self.going.get_or_insert(Going {
            to: at.as_secs_f64(),
            since: now,
            last: now,
        });
        let seconds = |since| now.saturating_duration_since(since).as_secs_f64();
        let fastest = (length.as_secs_f64() / ALL_IN).max(FASTEST);
        let speed = (SLOWEST * FASTER.powf(seconds(going.since))).min(fastest);
        let by = speed * seconds(going.last) * if self.ahead { 1.0 } else { -1.0 };
        let last = length.saturating_sub(LEFT).as_secs_f64();
        going.to = (going.to + by).clamp(0.0, last);
        going.last = now;
    }

    /// Where it has come to, if it goes on.
    pub fn to(&self) -> Option<Duration> {
        let going = self.going.as_ref();
        going.map(|going| Duration::from_secs_f64(going.to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a hold of so many milliseconds comes to from `at` in a track of `length` seconds.
    fn held(ms: u64, at: u64, length: u64, ahead: bool) -> Option<f64> {
        let start = Instant::now();
        let mut hold = Hold::new(ahead, 1, start);
        for ms in (0..=ms).step_by(16) {
            let now = start + Duration::from_millis(ms);
            hold.go_on(now, Duration::from_secs(at), Duration::from_secs(length));
        }
        hold.to().map(|to| to.as_secs_f64())
    }

    #[test]
    fn a_press_is_one_step_within_the_track() {
        let step = |at, ahead| {
            let at = Duration::from_secs(at);
            step(at, ahead, Duration::from_secs(100)).as_secs()
        };
        assert_eq!((step(50, true), step(50, false)), (60, 40));
        assert_eq!((step(95, true), step(4, false)), (99, 0));
    }

    #[test]
    fn holding_goes_on_faster_and_faster_up_to_a_limit() {
        assert_eq!(held(380, 60, 240, true), None, "a press may take a moment");
        let after = |ms| held(ms, 0, 7200, true).unwrap();
        // Ten seconds a second at first, and twice that after each.
        assert!((10.0..20.0).contains(&after(1400)), "{}", after(1400));
        assert!(after(3400) - after(2400) > 1.8 * (after(2400) - after(1400)));
        let (nine, ten) = (after(9400), after(10400));
        assert!((ten - nine - 480.0).abs() < 10.0, "{}", ten - nine);
        // For a song it is reached soon.
        let song = |ms| held(ms, 0, 240, true).unwrap();
        assert!((song(4400) - song(3400) - 30.0).abs() < 1.0);
    }

    #[test]
    fn holding_stays_within_the_track() {
        assert_eq!(held(20_000, 200, 240, true), Some(235.0));
        assert_eq!(held(20_000, 200, 240, false), Some(0.0));
        assert_eq!(
            held(1000, 1, 3, true),
            Some(0.0),
            "shorter than what is left"
        );
    }
}
