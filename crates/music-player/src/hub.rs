//! Hub, when that started the player: what it asks for, and what it is told (ADR-0076).

use std::cell::RefCell;

use anyhow::{Context, Result};
use hub_pipe::music::{Asked, Device, Playing, Said, Status};
use hub_pipe::{Heard, Pipe};

use crate::app::{App, later};
use crate::playback::{Action, News};
use crate::status::{Latest, State};

/// Speaks to Hub. When this is dropped, it waits a moment until everything is said.
pub struct Hub {
    pipe: RefCell<Pipe>,
    /// What it was told last, and about which track.
    told: RefCell<Option<(Status, Option<u64>)>>,
}

impl Hub {
    /// To be called before anything else can write to the standard output.
    pub fn open() -> Result<Self> {
        let pipe = Pipe::open().context("speaking to Hub")?;
        Ok(Self {
            pipe: RefCell::new(pipe),
            told: RefCell::default(),
        })
    }

    /// Has the app do what Hub asks for, from now on.
    pub fn listen(&self) -> Result<()> {
        let hear = |heard| {
            later(move |app| match heard {
                Heard::Asked(asked) => answer(app, asked),
                Heard::Quit => app.quit(),
                Heard::Gone => app.go_on_alone(),
            });
        };
        let mut pipe = self.pipe.borrow_mut();
        pipe.listen(hear).context("listening to Hub")
    }

    /// Tells what the player does, if that is other than the last time or if the track `jumped`
    /// to another place.
    pub fn tell(&self, latest: &Latest, jumped: bool) {
        let status = status(latest);
        let still = still(&status);
        let now = Some((still, latest.status.track_id()));
        if self.told.replace(now.clone()) != now || jumped {
            self.pipe.borrow().say(&Said::Status(status));
        }
    }

    pub fn announce(&self, news: News) {
        self.pipe.borrow().say(&match news {
            News::Marked(path, on) => Said::Marked { path, on },
            News::Heard(path) => Said::Heard { path },
        });
    }
}

fn answer(app: &App, asked: Asked) {
    match asked {
        Asked::Open(opening) => {
            app.show_or_log();
            app.open(opening.into());
        }
        Asked::Add { tracks, next } => {
            app.add(tracks.into_iter().map(Into::into).collect(), next);
        }
        Asked::Favorites { paths } => {
            app.act(Action::Favorites(Some(paths.into_iter().collect())));
        }
        Asked::Play => app.act(Action::Play),
        Asked::Pause => app.act(Action::Pause),
        Asked::Toggle => app.act(Action::Toggle),
        Asked::Previous => app.act(Action::Previous),
        Asked::Next => app.act(Action::Next),
        Asked::Show => app.show_or_log(),
        Asked::Decorated { on } => app.act(Action::Decorate(on)),
        Asked::Device { device } => app.act(Action::Device(device)),
        Asked::Aside { on } => app.input.borrow_mut().set_away(on),
    }
}

/// What Hub is told of the `latest`.
fn status(latest: &Latest) -> Status {
    let status = &latest.status;
    let heard = status.track.as_ref();
    let track = heard
        .filter(|_| status.state != State::Stopped)
        .map(|heard| Playing {
            title: heard.track.name(),
            artist: heard.track.artist.clone(),
            plays: status.state == State::Playing,
            // Another name cannot be said, and is no reason to say nothing.
            cover: heard.picture.clone().filter(|path| path.to_str().is_some()),
            length: heard.length.map(millis),
            position: millis(latest.place.at),
        });
    Status {
        shown: status.shown,
        track,
    }
}

/// The same `status`, but for what is other at every moment.
fn still(status: &Status) -> Status {
    let mut still = status.clone();
    if let Some(track) = &mut still.track {
        track.position = 0;
    }
    still
}

fn millis(time: std::time::Duration) -> u64 {
    time.as_millis().try_into().unwrap_or(u64::MAX)
}

/// Says what can be played on, on the standard output, and nothing else.
pub fn list_devices() {
    let devices = crate::engine::devices().into_iter();
    let devices = devices.map(|(name, node)| Device { name, node }).collect();
    if let Some(line) = hub_pipe::line(&Said::Devices { devices }) {
        println!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::status::Heard as Current;
    use crate::track::Track;

    #[test]
    fn a_track_that_goes_on_is_nothing_new() {
        let mut latest = Latest::default();
        latest.status.state = State::Paused;
        latest.status.track = Some(Current {
            id: 7,
            track: Track::of("/m/Một.mp3".into()),
            picture: None,
            length: Some(Duration::from_secs(3)),
        });
        latest.place.at = Duration::from_millis(1500);
        let first = status(&latest);
        let playing = Playing {
            title: "Một".into(),
            length: Some(3000),
            position: 1500,
            ..Playing::default()
        };
        assert_eq!(first.track, Some(playing));
        latest.place.at = Duration::from_millis(1800);
        assert_ne!(status(&latest), first);
        assert_eq!(still(&status(&latest)), still(&first));
        latest.status.state = State::Playing;
        assert_ne!(still(&status(&latest)), still(&first));
        latest.status.state = State::Stopped;
        assert_eq!(status(&latest).track, None);
    }
}
