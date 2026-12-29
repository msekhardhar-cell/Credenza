//! What Hub asks the `music-player` for, and what that says. Times are in milliseconds.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Asked {
    /// To play these instead of what there is, and to show the window.
    Open(Opening),
    /// To play these as well, right after the current one or last. The window stays as it is.
    Add {
        tracks: Vec<Track>,
        next: bool,
    },
    /// To show which files are favorites. Until this is said, there are none to show or change.
    Favorites {
        paths: Vec<PathBuf>,
    },
    Play,
    Pause,
    Toggle,
    Previous,
    Next,
    /// To show the window.
    Show,
    /// Whether the window is to have something around what is playing (ADR-0090).
    Decorated {
        on: bool,
    },
    /// To play on this device from the next time that it opens one, or on the usual one. What plays now
    /// is brought there by Hub.
    Device {
        device: Option<String>,
    },
    /// Something of Hub is over the window, or not any more. Gamepads are not for the player until
    /// then, which hears them all the same.
    Aside {
        on: bool,
    },
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Said {
    /// It does this now. Said when something about it is other than before, or when the track
    /// went on from another place.
    Status(Status),
    /// The user made this file a favorite, or it is none any more.
    Marked { path: PathBuf, on: bool },
    /// So much of this file was heard that it counts.
    Heard { path: PathBuf },
    /// This is what it can play on.
    Devices { devices: Vec<Device> },
}

/// A new queue, and how to play it.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case", default)]
pub struct Opening {
    pub tracks: Vec<Track>,
    /// The place of the first one to play, counted from 0.
    pub start: usize,
    /// What is set for all music. Without it, that is up to the player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_gain: Option<ReplayGain>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gapless: Option<bool>,
    /// The name of what to play on; nothing for the usual device.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Whether there is something around what is playing.
    #[serde(skip_serializing_if = "is_false")]
    pub decorated: bool,
}

/// A track in a queue, as it is shown and played. Where a text is empty, there is nothing to
/// say about it, and the file is only asked if there is no title.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case", default)]
pub struct Track {
    pub path: PathBuf,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub artist: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub album: String,
    /// The picture to show. Without one, the player looks in the file and beside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<PathBuf>,
    /// How loud it is, in percent of the others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
    /// Whether it is left out when shuffling.
    #[serde(skip_serializing_if = "is_false")]
    pub unshuffled: bool,
    /// Whether it goes on where it was left, as for a long recording.
    #[serde(skip_serializing_if = "is_false")]
    pub resume: bool,
    /// What is other for this track than for all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gapless: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_gain: Option<ReplayGain>,
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde passes it so")]
fn is_false(value: &bool) -> bool {
    !value
}

/// Which loudness that the files name is evened out.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum ReplayGain {
    Off,
    /// That of each track.
    Track,
    /// That of the album.
    Album,
}

#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Status {
    /// Whether the window is there.
    pub shown: bool,
    /// What it plays, or has only paused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<Playing>,
}

/// The current track.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Playing {
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub artist: String,
    /// Whether it is not paused.
    pub plays: bool,
    /// The file with its picture, unless that is in the track itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<PathBuf>,
    /// How long it is, once that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<u64>,
    /// Where it is.
    pub position: u64,
}

/// Something to play on.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Device {
    pub name: String,
    /// What PipeWire or PulseAudio call it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{line, read};

    #[test]
    fn hub_asks_in_lines() {
        let track = Track {
            path: "/m/Một\n\"1\".mp3".into(),
            title: "Một".into(),
            artist: "A".into(),
            album: "B".into(),
            cover: Some("/c/1.jpg".into()),
            volume: Some(80),
            unshuffled: true,
            resume: true,
            gapless: Some(false),
            replay_gain: Some(ReplayGain::Track),
        };
        let plain = Track {
            path: "/m/2.mp3".into(),
            ..Track::default()
        };
        let opening = Opening {
            tracks: vec![track, plain.clone()],
            start: 1,
            replay_gain: Some(ReplayGain::Off),
            ..Opening::default()
        };
        let text = r#"{"jsonrpc":"2.0","method":"open","params":{"tracks":[{"path":"/m/Một\n\"1\".mp3","title":"Một","artist":"A","album":"B","cover":"/c/1.jpg","volume":80,"unshuffled":true,"resume":true,"gapless":false,"replay-gain":"track"},{"path":"/m/2.mp3"}],"start":1,"replay-gain":"off"}}"#;
        let add = Asked::Add {
            tracks: vec![plain],
            next: true,
        };
        let favorites = Asked::Favorites {
            paths: vec!["/m/2.mp3".into()],
        };
        for (asked, text) in [
            (Asked::Open(opening), text),
            (
                add,
                r#"{"jsonrpc":"2.0","method":"add","params":{"tracks":[{"path":"/m/2.mp3"}],"next":true}}"#,
            ),
            (
                favorites,
                r#"{"jsonrpc":"2.0","method":"favorites","params":{"paths":["/m/2.mp3"]}}"#,
            ),
            (Asked::Toggle, r#"{"jsonrpc":"2.0","method":"toggle"}"#),
            (
                Asked::Device {
                    device: Some("alsa.1".into()),
                },
                r#"{"jsonrpc":"2.0","method":"device","params":{"device":"alsa.1"}}"#,
            ),
            (
                Asked::Aside { on: true },
                r#"{"jsonrpc":"2.0","method":"aside","params":{"on":true}}"#,
            ),
        ] {
            assert_eq!(line(&asked).unwrap(), text);
            assert_eq!(read(text), Some(asked));
        }
    }

    #[test]
    fn the_player_says_what_it_does() {
        let playing = Playing {
            title: "Một".into(),
            plays: true,
            length: Some(5000),
            position: 20,
            ..Playing::default()
        };
        let status = |shown, track| Said::Status(Status { shown, track });
        let device = |name: &str, node: Option<&str>| Device {
            name: name.into(),
            node: node.map(Into::into),
        };
        for (said, params) in [
            (
                status(true, Some(playing)),
                r#""status","params":{"shown":true,"track":{"title":"Một","plays":true,"length":5000,"position":20}}"#,
            ),
            (status(false, None), r#""status","params":{"shown":false}"#),
            (
                Said::Marked {
                    path: "/a".into(),
                    on: false,
                },
                r#""marked","params":{"path":"/a","on":false}"#,
            ),
            (
                Said::Heard { path: "/a".into() },
                r#""heard","params":{"path":"/a"}"#,
            ),
            (
                Said::Devices {
                    devices: vec![device("Loa", Some("alsa.1")), device("TV", None)],
                },
                r#""devices","params":{"devices":[{"name":"Loa","node":"alsa.1"},{"name":"TV"}]}"#,
            ),
        ] {
            let text = format!(r#"{{"jsonrpc":"2.0","method":{params}}}"#);
            assert_eq!(line(&said).unwrap(), text);
            assert_eq!(read(&text), Some(said));
        }
    }
}
