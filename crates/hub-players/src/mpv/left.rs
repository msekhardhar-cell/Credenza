//! Where a video is and what was chosen for it, so that another mpv can go on with it (ADR-0090).

use std::path::PathBuf;

use hub_core::VideoSettings;
use serde::Deserialize;
use serde_json::{Value, json};

const PATH: &str = "path";
const POSITION: &str = "time-pos";
const AUDIO: &str = "aid";
const SUBTITLES: &str = "sid";
const SUBTITLE_SIZE: &str = "sub-scale";
const SUBTITLE_DELAY: &str = "sub-delay";
/// What mpv is asked, by the names it has for it.
const ASKED: [&str; 6] = [
    PATH,
    POSITION,
    AUDIO,
    SUBTITLES,
    SUBTITLE_SIZE,
    SUBTITLE_DELAY,
];

/// Where a video is.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Left {
    pub path: PathBuf,
    /// In milliseconds.
    pub position: u32,
    pub chosen: Chosen,
}

/// What the user chose while it played, as far as that is known.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Chosen {
    /// The tracks, counted from 1. That of the subtitles is 0 for none.
    audio: Option<u8>,
    subtitles: Option<u8>,
    /// In percent.
    subtitle_size: Option<u16>,
    /// In milliseconds.
    subtitle_delay: Option<i32>,
}

impl Chosen {
    /// Has this in place of what `settings` say.
    pub(super) fn apply(&self, settings: &mut VideoSettings) {
        settings.audio_track = self.audio.or(settings.audio_track);
        match self.subtitles {
            Some(0) => {
                settings.subtitle_track = None;
                settings.subtitles = Some(false);
            }
            Some(track) => settings.subtitle_track = Some(track),
            None => {}
        }
        settings.subtitle_size = self.subtitle_size.or(settings.subtitle_size);
        settings.subtitle_delay = self.subtitle_delay.or(settings.subtitle_delay);
    }
}

/// What to send to be told: a line for each request.
pub(super) fn ask() -> String {
    let lines = ASKED.iter().zip(1..).map(|(name, id)| {
        let request = json!({ "command": ["get_property", name], "request_id": id });
        format!("{request}\n")
    });
    lines.collect()
}

/// An answer. Whatever else comes has no number.
#[derive(Deserialize)]
struct Answer {
    request_id: usize,
    #[serde(default)]
    data: Value,
}

/// Puts the answers together.
#[derive(Default)]
pub(super) struct Answers {
    left: Left,
    is_playing: bool,
    /// How many there were.
    count: usize,
}

impl Answers {
    /// Takes in a `line`, and returns whether that was the last one.
    // The numbers fit, or are cut off at the ends.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn take(&mut self, line: &str) -> bool {
        let Ok(Answer { request_id, data }) = serde_json::from_str(line) else {
            return false;
        };
        let name = request_id.checked_sub(1).and_then(|at| ASKED.get(at));
        let Some(name) = name else { return false };
        self.count += 1;
        let track = || data.as_u64().and_then(|track| u8::try_from(track).ok());
        let thousandths = data.as_f64().map(|seconds| (seconds * 1000.0).round());
        let chosen = &mut self.left.chosen;
        match *name {
            PATH => {
                if let Some(path) = data.as_str() {
                    self.left.path = path.into();
                    self.is_playing = true;
                }
            }
            POSITION => self.left.position = thousandths.unwrap_or(0.0) as u32,
            AUDIO => chosen.audio = track(),
            SUBTITLES if data == Value::Bool(false) => chosen.subtitles = Some(0),
            SUBTITLES => chosen.subtitles = track(),
            SUBTITLE_SIZE => {
                chosen.subtitle_size = data.as_f64().map(|scale| (scale * 100.0).round() as u16);
            }
            _ => chosen.subtitle_delay = thousandths.map(|delay| delay as i32),
        }
        self.count == ASKED.len()
    }

    /// Where the video is, if one plays.
    pub fn left(self) -> Option<Left> {
        self.is_playing.then_some(self.left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_told_from_the_rest() {
        assert_eq!(ask().lines().count(), ASKED.len());
        let mut answers = Answers::default();
        let mut took = |line: &str| answers.take(line);
        assert!(!took(r#"{"event":"seek"}"#));
        assert!(!took(r#"{"request_id":0,"error":"success"}"#));
        assert!(!took(
            r#"{"data":"/v/1.mkv","request_id":1,"error":"success"}"#
        ));
        assert!(!took(
            r#"{"data":61.5004,"request_id":2,"error":"success"}"#
        ));
        assert!(!took(r#"{"data":2,"request_id":3,"error":"success"}"#));
        assert!(!took(r#"{"data":false,"request_id":4,"error":"success"}"#));
        assert!(!took(r#"{"data":1.1,"request_id":5,"error":"success"}"#));
        assert!(took(r#"{"request_id":6,"error":"property unavailable"}"#));
        let left = answers.left().unwrap();
        assert_eq!((left.path, left.position), ("/v/1.mkv".into(), 61_500));

        let mut settings = VideoSettings {
            audio_track: Some(1),
            subtitle_track: Some(3),
            subtitle_delay: Some(250),
            ..VideoSettings::default()
        };
        left.chosen.apply(&mut settings);
        let expected = VideoSettings {
            audio_track: Some(2),
            subtitles: Some(false),
            subtitle_size: Some(110),
            subtitle_delay: Some(250),
            ..VideoSettings::default()
        };
        assert_eq!(settings, expected);
    }

    #[test]
    fn nothing_is_left_where_nothing_plays() {
        assert_eq!(Answers::default().left(), None);
    }
}
