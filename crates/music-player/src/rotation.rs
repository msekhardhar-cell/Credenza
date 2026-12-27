//! Going from one visual to another without being asked (ADR-0061).

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::settings::Visual;
use crate::trial;

/// More than this between two looks was nothing to be seen.
const LONGEST: Duration = Duration::from_secs(3);

/// When there is another visual.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Change {
    #[default]
    Off,
    /// With each track.
    Track,
    OneMinute,
    ThreeMinutes,
    FiveMinutes,
}

impl Change {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Track,
        Self::OneMinute,
        Self::ThreeMinutes,
        Self::FiveMinutes,
    ];

    /// How many minutes one stays, if it goes by those.
    pub fn minutes(self) -> Option<u32> {
        match self {
            Self::Off | Self::Track => None,
            Self::OneMinute => Some(1),
            Self::ThreeMinutes => Some(3),
            Self::FiveMinutes => Some(5),
        }
    }
}

/// The visual in place of the one the user chose, and those before it.
#[derive(Default, Debug)]
pub struct Rotation {
    shown: Option<Visual>,
    /// Each comes once before one comes again.
    seen: Vec<Visual>,
    /// For how long there was music with this one.
    time: Duration,
    /// When it was looked at last, while there was music.
    last: Option<Instant>,
    /// The track it was looked at with.
    track: Option<u64>,
}

impl Rotation {
    /// What is shown where the user chose `own`.
    pub fn shown(&self, own: Visual) -> Visual {
        // Nobody who wants nothing wants something else.
        let shown = self.shown.filter(|_| own != Visual::Off);
        shown.unwrap_or(own)
    }

    /// The user chose one, or how it goes on.
    pub fn restart(&mut self) {
        *self = Self {
            track: self.track,
            ..Self::default()
        };
    }

    /// Goes to another visual if it is time by `change`, where the user chose `own`. `track` is
    /// playing at `now`, or is only paused. `pick` chooses one of so many.
    pub fn go_on(
        &mut self,
        change: Change,
        own: Visual,
        (track, plays): (Option<u64>, bool),
        now: Instant,
        pick: impl FnOnce(usize) -> usize,
    ) {
        let last = std::mem::replace(&mut self.last, plays.then_some(now));
        if let (Some(last), true) = (last, plays) {
            self.time += now.saturating_duration_since(last).min(LONGEST);
        }
        let before = std::mem::replace(&mut self.track, track);
        let is_due = match change.minutes() {
            Some(minutes) => self.time >= trial::minute() * minutes,
            None => change == Change::Track && before.is_some() && before != track,
        };
        if !is_due || own == Visual::Off {
            return;
        }
        self.time = Duration::ZERO;
        let current = self.shown(own);
        self.seen.push(current);
        let all = Visual::ALL.into_iter().filter(|one| *one != Visual::Off);
        let mut rest: Vec<_> = all.clone().filter(|one| !self.seen.contains(one)).collect();
        if rest.is_empty() {
            self.seen = vec![current];
            rest = all.filter(|one| *one != current).collect();
        }
        self.shown = rest.get(pick(rest.len())).copied();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is shown after each second, where another track begins every ten.
    fn shown(change: Change, own: Visual, plays: impl Fn(u64) -> bool) -> Vec<Visual> {
        let (mut rotation, start) = (Rotation::default(), Instant::now());
        let shown = (0..1200).map(|second| {
            let now = start + Duration::from_secs(second);
            let music = (Some(second / 10), plays(second));
            rotation.go_on(change, own, music, now, |count| second as usize % count);
            rotation.shown(own)
        });
        shown.collect()
    }

    /// The seconds after which there was another.
    fn changes(shown: &[Visual]) -> Vec<usize> {
        let pairs = shown.windows(2).enumerate();
        let changes = pairs.filter(|(_, pair)| pair[0] != pair[1]);
        changes.map(|(second, _)| second + 1).collect()
    }

    #[test]
    fn another_visual_comes_with_a_track_or_after_minutes() {
        let own = Visual::Fire;
        let at = |change| changes(&shown(change, own, |_| true));
        assert!(at(Change::Off).is_empty());
        assert_eq!(at(Change::Track)[..3], [10, 20, 30]);
        assert_eq!(at(Change::OneMinute)[..3], [60, 120, 180]);
        assert_eq!(at(Change::ThreeMinutes)[..2], [180, 360]);
        assert_eq!(at(Change::FiveMinutes)[..2], [300, 600]);
        assert!(changes(&shown(Change::Track, Visual::Off, |_| true)).is_empty());
        // Half a minute without music.
        let paused = shown(Change::OneMinute, own, |second| !(20..50).contains(&second));
        assert_eq!(changes(&paused)[0], 91);
    }

    #[test]
    fn each_comes_once_before_one_comes_again() {
        let shown = shown(Change::Track, Visual::Fire, |_| true);
        let each: Vec<_> = shown.iter().step_by(10).copied().collect();
        assert_eq!(each[0], Visual::Fire, "first the one of the user");
        let count = Visual::ALL.len() - 1;
        for one in &each[..count] {
            assert_eq!(
                each[..count].iter().filter(|other| *other == one).count(),
                1
            );
        }
        assert!(each.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(!each.contains(&Visual::Off));
    }

    #[test]
    fn choosing_one_begins_anew() {
        let (mut rotation, start) = (Rotation::default(), Instant::now());
        let look = |rotation: &mut Rotation, second: u64| {
            let now = start + Duration::from_secs(second);
            rotation.go_on(Change::OneMinute, Visual::Bars, (Some(1), true), now, |_| 0);
            rotation.shown(Visual::Bars) != Visual::Bars
        };
        assert!(!(0..60).any(|second| look(&mut rotation, second)));
        assert!(look(&mut rotation, 60));
        rotation.restart();
        assert_eq!(rotation.shown(Visual::Wave), Visual::Wave);
        assert!(!(61..121).any(|second| look(&mut rotation, second)));
        assert!(look(&mut rotation, 121));
        // It was not to be seen for an hour.
        assert!(rotation.shown == Some(Visual::Ring));
        look(&mut rotation, 3721);
        assert!(rotation.shown == Some(Visual::Ring));
    }
}
