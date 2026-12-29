//! How evenly the frames of the player get to the screen, for the log.

use std::time::{Duration, Instant};

/// How long frames waited, counted by tenths of milliseconds: enough to tell what most did.
const STEPS: usize = 1000;

/// How soon the next frame of a player comes that goes on.
pub const SOON: Duration = Duration::from_millis(50);

pub struct Pace {
    /// When the last frame came.
    last: Option<Instant>,
    /// When the frame came that was not drawn yet.
    waiting: Option<Instant>,
    /// Frames by how long they waited. The last one is for all that waited longer.
    waits: Vec<u32>,
    drawn: u32,
    /// Those that another one took the place of before they were drawn.
    dropped: u32,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            last: None,
            waiting: None,
            waits: vec![0; STEPS],
            drawn: 0,
            dropped: 0,
        }
    }
}

impl Pace {
    /// Takes in that a frame came.
    pub fn came(&mut self, now: Instant) {
        self.last = Some(now);
        if self.waiting.replace(now).is_some() {
            self.dropped += 1;
        }
    }

    /// Whether there will be another one soon.
    pub fn goes_on(&self, now: Instant) -> bool {
        let last = self.last;
        last.is_some_and(|last| now.saturating_duration_since(last) < SOON)
    }

    /// Whether one is to be drawn.
    pub fn waits(&self) -> bool {
        self.waiting.is_some()
    }

    /// Takes in that what came is drawn.
    pub fn drew(&mut self, now: Instant) {
        if let Some(since) = self.waiting.take() {
            let step = now.duration_since(since).as_micros() / 100;
            let step = usize::try_from(step).unwrap_or(STEPS).min(STEPS - 1);
            self.waits[step] += 1;
            self.drawn += 1;
        }
    }

    /// Within what time so many of a hundred frames were drawn.
    fn within(&self, percent: u32) -> Duration {
        let mut left = u64::from(self.drawn) * u64::from(percent);
        let step = self.waits.iter().position(|count| {
            left = left.saturating_sub(u64::from(*count) * 100);
            left == 0
        });
        Duration::from_micros(step.map_or(0, |step| step as u64 * 100 + 100))
    }
}

/// Has a player that fell behind catch up.
///
/// It makes a frame each time that it is answered, and that is drawn as soon as it comes. If
/// something else was drawn just before, it waits for the desktop to want the next one, and so does
/// every frame after it: all are shown a whole frame later than they could be. If one answer comes
/// a frame later, the next is in time again and none is lost. A player that needs long for a
/// frame falls behind each time, so that is tried less and less.
pub struct CatchUp {
    /// How many frames in a row were behind, and how many were not.
    behind: u32,
    in_time: u32,
    /// How many have to be behind.
    after: u32,
}

/// That at first, and by how much that grows.
const BEHIND: u32 = 30;
const GROWS: u32 = 8;
/// After how many in time it is as at first.
const SETTLED: u32 = 600;

impl Default for CatchUp {
    fn default() -> Self {
        Self {
            behind: 0,
            in_time: 0,
            after: BEHIND,
        }
    }
}

impl CatchUp {
    /// Whether to answer later. To be asked each time that the desktop wants a frame, with whether
    /// one of the player waits already.
    pub fn is_due(&mut self, waits: bool) -> bool {
        if !waits {
            self.behind = 0;
            self.in_time += 1;
            if self.in_time == SETTLED {
                self.after = BEHIND;
            }
            return false;
        }
        self.in_time = 0;
        self.behind += 1;
        let is_due = self.behind >= self.after;
        if is_due {
            self.behind = 0;
            self.after = self.after.saturating_mul(GROWS);
        }
        is_due
    }
}

impl std::fmt::Display for Pace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (drawn, dropped) = (self.drawn, self.dropped);
        let (half, most) = (self.within(50), self.within(99));
        write!(
            f,
            "{drawn} frames drawn, {dropped} dropped, half within {half:?}, 99% within {most:?}"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_counted_with_how_long_they_waited() {
        let start = Instant::now();
        let at = |micros| start + Duration::from_micros(micros);
        let mut pace = Pace::default();
        assert!(!pace.goes_on(start));
        for frame in 0..100 {
            let came = frame * 16_000;
            pace.came(at(came));
            let waits = if frame < 98 { 1_000 } else { 9_000 };
            pace.drew(at(came + waits));
        }
        assert!(pace.goes_on(at(99 * 16_000 + 9_000)));
        assert!(!pace.goes_on(at(99 * 16_000) + SOON));
        // Nothing new to draw.
        pace.drew(at(5_000_000));
        assert_eq!((pace.drawn, pace.dropped), (100, 0));
        assert_eq!(pace.within(50), Duration::from_micros(1_100));
        assert_eq!(pace.within(99), Duration::from_micros(9_100));
    }

    #[test]
    fn a_player_catches_up_but_is_not_bothered_again_and_again() {
        let mut catch_up = CatchUp::default();
        let mut until_due = || (1..10_000).find(|_| catch_up.is_due(true));
        assert_eq!(until_due(), Some(30));
        assert_eq!(until_due(), Some(240));
        assert_eq!(until_due(), Some(1920));
        assert!((0..SETTLED).all(|_| !catch_up.is_due(false)));
        assert_eq!((1..99).find(|_| catch_up.is_due(true)), Some(30));
    }

    #[test]
    fn one_that_is_replaced_was_dropped() {
        let start = Instant::now();
        let mut pace = Pace::default();
        pace.came(start);
        pace.came(start);
        pace.drew(start + Duration::from_secs(9));
        assert_eq!((pace.drawn, pace.dropped), (1, 1));
        assert_eq!(pace.within(99), Duration::from_millis(100));
    }
}
