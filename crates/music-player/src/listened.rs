//! How much of a track was heard, and whether that was enough to say so.

use std::time::{Duration, Instant};

/// So much of it is enough, however long it is.
const ENOUGH: Duration = Duration::from_mins(4);
/// More than this between two looks was no music, but a computer that did not get to it.
const LONGEST: Duration = Duration::from_secs(3);

/// What was heard of one track, once from its start or from anywhere else.
#[derive(Default, Debug)]
pub struct Listened {
    time: Duration,
    /// When it was looked at last, while it was playing.
    last: Option<Instant>,
    told: bool,
}

impl Listened {
    /// Notes that the track, which is so long, `plays` at `now`. Returns whether it counts as
    /// heard from now on, which is so once.
    pub fn go_on(&mut self, plays: bool, length: Option<Duration>, now: Instant) -> bool {
        let last = std::mem::replace(&mut self.last, plays.then_some(now));
        if let (Some(last), true) = (last, plays) {
            self.time += now.saturating_duration_since(last).min(LONGEST);
        }
        let enough = length.map(|length| (length / 2).min(ENOUGH));
        let is_new = !self.told && enough.is_some_and(|enough| self.time >= enough);
        self.told |= is_new;
        is_new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After how many seconds a track that is so long counts, looked at every second. It is
    /// paused while `pauses` says so.
    fn counts_after(length: u64, pauses: impl Fn(u64) -> bool) -> Vec<u64> {
        let (mut listened, start) = (Listened::default(), Instant::now());
        let length = Some(Duration::from_secs(length));
        let counts = (0..1000).filter(|second| {
            let now = start + Duration::from_secs(*second);
            listened.go_on(!pauses(*second), length, now)
        });
        counts.collect()
    }

    #[test]
    fn half_of_a_track_or_four_minutes_count_once() {
        assert_eq!(counts_after(200, |_| false), [100]);
        assert_eq!(counts_after(3600, |_| false), [240]);
        // It goes on at 51.
        assert_eq!(
            counts_after(200, |second| (10..=50).contains(&second)),
            [142]
        );
        assert!(counts_after(200, |second| second > 90).is_empty());
    }

    #[test]
    fn what_was_not_looked_at_does_not_count() {
        let (mut listened, start) = (Listened::default(), Instant::now());
        let length = Some(Duration::from_secs(20));
        assert!(!listened.go_on(true, length, start));
        assert!(!listened.go_on(true, length, start + Duration::from_secs(900)));
        // Nobody knows how long it is.
        assert!(!listened.go_on(true, None, start + ENOUGH));
    }
}
