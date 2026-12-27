//! Repeating what is held.

use std::time::{Duration, Instant};

use hub_traits::NavInput;

/// How long a direction is held before it repeats.
const REPEAT_AFTER: Duration = Duration::from_millis(400);
/// How often it then repeats.
const REPEAT_EVERY: Duration = Duration::from_millis(120);
/// How long it is held before it repeats fast, for getting through a long list.
const FAST_AFTER: Duration = Duration::from_millis(1500);
/// How often it repeats then.
const FAST_EVERY: Duration = Duration::from_millis(40);

/// Whether holding `nav` does it again. The others do something once per press.
pub(crate) fn repeats(nav: NavInput) -> bool {
    matches!(
        nav,
        NavInput::Up
            | NavInput::Down
            | NavInput::Left
            | NavInput::Right
            | NavInput::PrevSection
            | NavInput::NextSection
    )
}

/// Decides when a held input repeats.
#[derive(Default)]
pub(crate) struct Repeater {
    held: Option<Held>,
}

struct Held {
    nav: NavInput,
    since: Instant,
    next: Instant,
}

impl Repeater {
    /// Notes that `nav` was pressed, instead of whatever was held before.
    pub(crate) fn press(&mut self, nav: NavInput, now: Instant) {
        self.held = Some(Held {
            nav,
            since: now,
            next: now + REPEAT_AFTER,
        });
    }

    /// What was pressed last and may be held still.
    pub(crate) fn last(&self) -> Option<NavInput> {
        self.held.as_ref().map(|held| held.nav)
    }

    /// The held input if it is due again. At most one, however late the poll is:
    /// focus must not leap after a stall.
    pub(crate) fn poll(
        &mut self,
        now: Instant,
        is_held: impl Fn(NavInput) -> bool,
    ) -> Option<NavInput> {
        let held = self.held.as_mut()?;
        if !is_held(held.nav) {
            self.held = None;
            return None;
        }
        if now < held.next {
            return None;
        }
        let fast = now.duration_since(held.since) >= FAST_AFTER;
        held.next = now + if fast { FAST_EVERY } else { REPEAT_EVERY };
        Some(held.nav)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// When `nav`, held from the start, fires within `ms` of polling every 10 ms.
    fn fires(ms: u64) -> Vec<u64> {
        let start = Instant::now();
        let mut repeater = Repeater::default();
        repeater.press(NavInput::Down, start);
        let times = (0..=ms).step_by(10);
        times
            .filter(|ms| {
                let now = start + Duration::from_millis(*ms);
                repeater.poll(now, |_| true).is_some()
            })
            .collect()
    }

    #[test]
    fn holding_repeats_after_a_while_and_then_faster() {
        assert!(fires(390).is_empty(), "a tap is one move");
        assert_eq!(fires(640), [400, 520, 640]);
        let fast = fires(2500);
        assert_eq!(fast[fast.len() - 1] - fast[fast.len() - 2], 40);
    }

    #[test]
    fn letting_go_or_another_direction_starts_over() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut repeater = Repeater::default();
        repeater.press(NavInput::Down, start);
        assert_eq!(repeater.poll(at(450), |_| false), None);
        assert_eq!(repeater.poll(at(900), |_| true), None, "it was let go");

        repeater.press(NavInput::Down, at(1000));
        repeater.press(NavInput::Up, at(1300));
        assert_eq!(repeater.poll(at(1500), |_| true), None);
        assert_eq!(repeater.poll(at(1700), |_| true), Some(NavInput::Up));
        // A stall yields one move, not all that were missed.
        assert_eq!(repeater.poll(at(9000), |_| true), Some(NavInput::Up));
        assert_eq!(repeater.poll(at(9010), |_| true), None);
    }
}
