//! What counts only when it is pressed a second time.

use std::time::{Duration, Instant};

/// How soon the second press has to be there: as long as RetroArch waits for it.
const WITHIN: Duration = Duration::from_secs(3);

/// Presses of which every second counts, if it follows soon.
#[derive(Default, Debug)]
pub(crate) struct Twice(Option<Instant>);

impl Twice {
    /// Notes a press at `now`, and returns whether it is the second.
    pub(crate) fn press(&mut self, now: Instant) -> bool {
        let first = self.0.take();
        let is_second = first.is_some_and(|first| now.duration_since(first) <= WITHIN);
        if !is_second {
            self.0 = Some(now);
        }
        is_second
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_second_press_that_is_soon_counts() {
        let start = Instant::now();
        let mut twice = Twice::default();
        // The third one comes too late for the first, but not the fourth for it.
        let presses = [0, 2, 3, 10, 13, 14].map(|at| start + Duration::from_secs(at));
        let counted = presses.map(|now| twice.press(now));
        assert_eq!(counted, [false, true, false, false, true, false]);
    }
}
