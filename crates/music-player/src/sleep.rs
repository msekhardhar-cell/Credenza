//! Stopping by itself, for who falls asleep to music (ADR-0059).

use std::time::{Duration, Instant};

use crate::trial;

/// How long before the end it begins to get quieter.
const FADE: Duration = Duration::from_secs(20);

/// When to stop.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Sleep {
    #[default]
    Off,
    /// After so many minutes.
    Minutes(u32),
    /// Before the next track.
    EndOfTrack,
}

impl Sleep {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Minutes(15),
        Self::Minutes(30),
        Self::Minutes(60),
        Self::EndOfTrack,
    ];
}

/// Runs whether there is music or not: it is the user who falls asleep.
#[derive(Clone, Copy, Default, Debug)]
pub struct SleepTimer {
    choice: Sleep,
    end: Option<Instant>,
}

impl SleepTimer {
    /// Begins at `now`.
    pub fn new(choice: Sleep, now: Instant) -> Self {
        let end = match choice {
            Sleep::Minutes(minutes) => Some(now + trial::minute() * minutes),
            Sleep::Off | Sleep::EndOfTrack => None,
        };
        Self { choice, end }
    }

    pub fn choice(self) -> Sleep {
        self.choice
    }

    fn left(self, now: Instant) -> Option<Duration> {
        Some(self.end?.saturating_duration_since(now))
    }

    /// How many minutes are left, counting the one that has begun.
    pub fn minutes_left(self, now: Instant) -> Option<u32> {
        let left = self.left(now)?.as_secs_f64() / trial::minute().as_secs_f64();
        Some(left.ceil() as u32)
    }

    /// How loud it is at `now`, where 1 is as loud as ever.
    pub fn fade(self, now: Instant) -> f64 {
        let left = self.left(now);
        left.map_or(1.0, |left| left.div_duration_f64(FADE).min(1.0))
    }

    pub fn is_over(self, now: Instant) -> bool {
        self.left(now).is_some_and(|left| left.is_zero())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_gets_quieter_and_is_over() {
        let start = Instant::now();
        let after = |seconds: u64| start + Duration::from_secs(seconds);
        let timer = SleepTimer::new(Sleep::Minutes(15), start);
        let left = [0, 1, 60, 61, 899, 900].map(|at| timer.minutes_left(after(at)).unwrap());
        assert_eq!(left, [15, 15, 14, 14, 1, 0]);
        assert_eq!(
            [0, 880, 890, 900].map(|at| timer.fade(after(at))),
            [1.0, 1.0, 0.5, 0.0]
        );
        assert_eq!(
            [0, 899, 900, 5000].map(|at| timer.is_over(after(at))),
            [false, false, true, true]
        );
        for never in [Sleep::Off, Sleep::EndOfTrack] {
            let timer = SleepTimer::new(never, start);
            assert!(!timer.is_over(after(90_000)) && timer.fade(after(90_000)) == 1.0);
        }
    }
}
