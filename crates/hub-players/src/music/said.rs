//! What the music-player says.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use hub_core::{NowPlaying, Output, Place};
use hub_pipe::music::{Playing, Said};

/// What the music-player does.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Status {
    /// Whether its window is there.
    pub shown: bool,
    /// What it plays, or has only paused.
    pub track: Option<NowPlaying>,
}

/// What there is to know from it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum News {
    /// It does this now.
    Status(Status),
    /// The user made the track in this file a favorite there, or it is none any more.
    Marked(PathBuf, bool),
    /// So much of the track in this file was heard that it counts.
    Heard(PathBuf),
}

/// What this `line` says, just `now`.
pub fn read(line: &str, now: Instant) -> Option<News> {
    match hub_pipe::read(line)? {
        Said::Status(status) => Some(News::Status(Status {
            shown: status.shown,
            track: status.track.map(|track| playing(track, now)),
        })),
        Said::Marked { path, on } => Some(News::Marked(path, on)),
        Said::Heard { path } => Some(News::Heard(path)),
        Said::Devices { .. } => {
            tracing::warn!("nobody asked what music can be played on");
            None
        }
    }
}

fn playing(track: Playing, now: Instant) -> NowPlaying {
    NowPlaying {
        title: track.title,
        artist: track.artist,
        plays: track.plays,
        cover: track.cover,
        length: track.length.map(Duration::from_millis),
        place: Some(Place {
            at: Duration::from_millis(track.position),
            since: now,
        }),
    }
}

/// What it can play on, if one of these `lines` says that.
pub fn outputs<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<Vec<Output>> {
    let mut said = lines.into_iter().filter_map(hub_pipe::read);
    said.find_map(|said| match said {
        Said::Devices { devices } => {
            let outputs = devices.into_iter().map(|device| Output {
                name: device.name,
                node: device.node,
            });
            Some(outputs.collect())
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use hub_pipe::music::{Device, Status as Does};

    use super::*;

    #[test]
    fn what_plays_is_what_it_says() {
        let now = Instant::now();
        let said = Said::Status(Does {
            shown: true,
            track: Some(Playing {
                title: "Một".into(),
                artist: "A".into(),
                plays: true,
                cover: Some("/a b/Đ.jpg".into()),
                length: Some(5000),
                position: 2000,
            }),
        });
        let heard = NowPlaying {
            title: "Một".into(),
            artist: "A".into(),
            plays: true,
            cover: Some("/a b/Đ.jpg".into()),
            length: Some(Duration::from_secs(5)),
            place: Some(Place {
                at: Duration::from_secs(2),
                since: now,
            }),
        };
        let status = Status {
            shown: true,
            track: Some(heard),
        };
        let line = hub_pipe::line(&said).unwrap();
        assert_eq!(read(&line, now), Some(News::Status(status)));
        assert_eq!(read("GStreamer says something", now), None);
    }

    #[test]
    fn devices_are_outputs() {
        let device = Device {
            name: "Loa".into(),
            node: Some("alsa.1".into()),
        };
        let line = hub_pipe::line(&Said::Devices {
            devices: vec![device],
        });
        let output = Output {
            name: "Loa".into(),
            node: Some("alsa.1".into()),
        };
        assert_eq!(outputs(["", &*line.unwrap()]), Some(vec![output]));
        assert_eq!(outputs([]), None);
    }
}
