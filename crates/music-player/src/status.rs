//! What there is to tell others about the music: Hub over the pipe, and the desktop over D-Bus.

use std::time::{Duration, Instant};

use crate::playback::Playback;
use crate::queue::Repeat;
use crate::track::Track;

/// What others are told.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Status {
    pub state: State,
    pub shuffled: bool,
    pub repeat: Repeat,
    /// In percent.
    pub volume: u32,
    pub track: Option<Heard>,
    pub has_previous: bool,
    pub has_next: bool,
    /// Whether the window can be seen.
    pub shown: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum State {
    Playing,
    Paused,
    #[default]
    Stopped,
}

/// The current track.
#[derive(Clone, PartialEq, Debug)]
pub struct Heard {
    pub id: u64,
    pub track: Track,
    /// The file of its picture, unless that is in the track itself.
    pub picture: Option<std::path::PathBuf>,
    pub length: Option<Duration>,
}

/// Where the track was, and when that was so.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub at: Duration,
    pub since: Instant,
}

/// From how much on a place is another one, and not only looked up a little late.
const JUMP: Duration = Duration::from_millis(700);

impl Place {
    /// Where the track is by now, if it `plays`.
    pub fn now(self, plays: bool) -> Duration {
        if plays {
            self.at + self.since.elapsed()
        } else {
            self.at
        }
    }
}

impl Status {
    /// What there is to tell about `playback`. What `before` has about the same track is not
    /// looked up again.
    fn of(playback: &Playback, shown: bool, before: &Self) -> Self {
        let mode = playback.mode();
        let queue = playback.queue();
        let track = queue.current().map(|entry| {
            let before = before.track.as_ref();
            let before = before.filter(|heard| heard.id == entry.id);
            let same = before.filter(|heard| heard.track == entry.track);
            let picture = match same {
                Some(heard) => heard.picture.clone(),
                None => entry.track.picture_file(),
            };
            // Not known any more while the device is not in use.
            let length = playback.length();
            Heard {
                id: entry.id,
                track: entry.track.clone(),
                picture,
                length: length.or(before.and_then(|heard| heard.length)),
            }
        });
        let around = queue.repeat != Repeat::Off;
        Self {
            state: if playback.plays() {
                State::Playing
            } else if playback.is_stopped() {
                State::Stopped
            } else {
                State::Paused
            },
            shuffled: mode.shuffled,
            repeat: mode.repeat,
            volume: mode.volume,
            has_previous: !queue.is_empty(),
            has_next: around && !queue.is_empty() || queue.at() + 1 < queue.len(),
            track,
            shown,
        }
    }

    /// The number of the track there is.
    pub fn track_id(&self) -> Option<u64> {
        self.track.as_ref().map(|heard| heard.id)
    }
}

/// What was so when somebody looked last.
#[derive(Debug)]
pub struct Latest {
    pub status: Status,
    pub place: Place,
}

impl Default for Latest {
    fn default() -> Self {
        Self {
            status: Status::default(),
            place: Place {
                at: Duration::ZERO,
                since: Instant::now(),
            },
        }
    }
}

impl Latest {
    /// Looks again. Returns whether the same track went on from another place.
    pub fn look(&mut self, playback: &Playback, shown: bool) -> bool {
        let status = Status::of(playback, shown, &self.status);
        let place = Place {
            at: playback.position(),
            since: Instant::now(),
        };
        let expected = self.place.now(self.status.state == State::Playing);
        let jumped =
            status.track_id() == self.status.track_id() && place.at.abs_diff(expected) > JUMP;
        *self = Self { status, place };
        jumped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_moves_only_while_it_plays() {
        let place = Place {
            at: Duration::from_secs(5),
            since: Instant::now().checked_sub(Duration::from_secs(3)).unwrap(),
        };
        assert_eq!(place.now(false).as_secs(), 5);
        assert_eq!(place.now(true).as_secs(), 8);
    }
}
