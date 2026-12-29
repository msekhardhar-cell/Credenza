//! How evenly the frames of the player get to the screen, for the log.

use std::time::{Duration, Instant};

/// How long frames waited, counted by tenths of milliseconds: enough to tell what most did.
const STEPS: usize = 1000;

pub struct Pace {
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
        if self.waiting.replace(now).is_some() {
            self.dropped += 1;
        }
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
        for frame in 0..100 {
            let came = frame * 16_000;
            pace.came(at(came));
            let waits = if frame < 98 { 1_000 } else { 9_000 };
            pace.drew(at(came + waits));
        }
        // Nothing new to draw.
        pace.drew(at(5_000_000));
        assert_eq!((pace.drawn, pace.dropped), (100, 0));
        assert_eq!(pace.within(50), Duration::from_micros(1_100));
        assert_eq!(pace.within(99), Duration::from_micros(9_100));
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
