//! What mpv says over its socket: a line of JSON for each event and each answer.

use std::path::PathBuf;

use hub_core::Reached;
use serde::Deserialize;
use serde_json::{Value, json};

use super::WATCHED_PERCENT;

/// What Hub wants to know, by the names mpv has for it.
const PATH: &str = "path";
const POSITION: &str = "time-pos";
const LENGTH: &str = "duration";

/// How far a video was watched.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Watched {
    pub path: PathBuf,
    /// Where it was, in seconds.
    pub position: u32,
    /// How long it is.
    pub length: u32,
    /// Whether nothing but the credits was left.
    pub finished: bool,
}

impl Watched {
    /// The same without which video it is, as Hub keeps it.
    pub fn reached(&self) -> Reached {
        Reached::at(self.position, self.length, self.finished)
    }
}

/// What to send to be told what a [`Watch`] takes in: a line for each request.
pub fn observe() -> String {
    let names = [PATH, POSITION, LENGTH];
    let lines = names.iter().zip(1..).map(|(name, id)| {
        let request = json!({ "command": ["observe_property", id, name] });
        format!("{request}\n")
    });
    lines.collect()
}

/// What to send so that the script has the video wait and hears nothing, or goes on.
pub(super) fn aside(on: bool) -> String {
    let on = if on { "yes" } else { "no" };
    let request = json!({ "command": ["script-message", "hub-aside", on] });
    format!("{request}\n")
}

/// A line from mpv. What else is in it does not matter here.
#[derive(Deserialize)]
struct Line {
    event: Option<String>,
    name: Option<String>,
    data: Option<Value>,
    reason: Option<String>,
}

/// Works out how far videos were watched from what mpv says.
#[derive(Default, Debug)]
pub struct Watch {
    path: Option<PathBuf>,
    position: Option<f64>,
    length: Option<f64>,
}

impl Watch {
    /// Takes in a `line`, and returns how far the video that plays was watched, if that is
    /// another second than before. Lines that make no sense are left out.
    pub fn take(&mut self, line: &str) -> Option<Watched> {
        let line: Line = serde_json::from_str(line).ok()?;
        match line.event.as_deref()? {
            "property-change" => {
                let number = || line.data.as_ref().and_then(Value::as_f64);
                match line.name.as_deref()? {
                    PATH => {
                        // There is none between two videos, when what is left of the last
                        // one is still to be told.
                        let path = PathBuf::from(line.data?.as_str()?);
                        if self.path.as_ref() != Some(&path) {
                            *self = Self {
                                path: Some(path),
                                ..Self::default()
                            };
                        }
                        None
                    }
                    LENGTH => {
                        self.length = number().or(self.length);
                        None
                    }
                    POSITION => {
                        let before = self.position;
                        self.position = Some(number()?);
                        let is_other = before.map(f64::floor) != self.position.map(f64::floor);
                        self.watched(false).filter(|_| is_other)
                    }
                    _ => None,
                }
            }
            "end-file" => {
                let watched = self.watched(line.reason.as_deref() == Some("eof"));
                *self = Self::default();
                watched
            }
            _ => None,
        }
    }

    /// How far it was watched, which is all of it if it `ended`.
    fn watched(&self, ended: bool) -> Option<Watched> {
        let length = self.length.filter(|length| *length >= 1.0)?;
        let position = self.position?.clamp(0.0, length);
        let finished = ended || position * 100.0 >= length * f64::from(WATCHED_PERCENT);
        Some(Watched {
            path: self.path.clone()?,
            // Never more than fits: a float is cut off at the ends.
            position: position as u32,
            length: length as u32,
            finished,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn property(name: &str, data: &str) -> String {
        format!(r#"{{"event":"property-change","id":1,"name":"{name}","data":{data}}}"#)
    }

    fn watched(path: &str, position: u32, finished: bool) -> Option<Watched> {
        Some(Watched {
            path: path.into(),
            position,
            length: 100,
            finished,
        })
    }

    #[test]
    fn what_is_wanted_is_asked_for() {
        let expected = r#"{"command":["observe_property",1,"path"]}
{"command":["observe_property",2,"time-pos"]}
{"command":["observe_property",3,"duration"]}
"#;
        assert_eq!(observe(), expected);
    }

    #[test]
    fn every_second_is_told_once() {
        let mut watch = Watch::default();
        assert_eq!(watch.take(&property(PATH, r#""/v/Một 1.mkv""#)), None);
        assert_eq!(watch.take(&property(POSITION, "0.5")), None, "no length");
        assert_eq!(watch.take(&property(LENGTH, "100.9")), None);
        let one = |position, finished| watched("/v/Một 1.mkv", position, finished);
        assert_eq!(watch.take(&property(POSITION, "7.1")), one(7, false));
        assert_eq!(watch.take(&property(POSITION, "7.9")), None);
        assert_eq!(watch.take(&property(POSITION, "3")), one(3, false));
        assert_eq!(watch.take(&property(POSITION, "91")), one(91, true));
        // Back from the credits.
        assert_eq!(watch.take(&property(POSITION, "50")), one(50, false));
        assert_eq!(watch.path, Some("/v/Một 1.mkv".into()));
    }

    #[test]
    fn videos_follow_each_other() {
        let mut watch = Watch::default();
        let begin = |watch: &mut Watch, path: &str| {
            watch.take(&property(PATH, path));
            watch.take(&property(LENGTH, "100"));
            watch.take(&property(POSITION, "80"))
        };
        assert_eq!(begin(&mut watch, r#""/1""#), watched("/1", 80, false));
        // What mpv clears comes before or after the end.
        assert_eq!(watch.take(&property(POSITION, "null")), None);
        assert_eq!(watch.take(&property(PATH, "null")), None);
        let end = r#"{"event":"end-file","reason":"eof","playlist_entry_id":1}"#;
        assert_eq!(watch.take(end), watched("/1", 80, true));
        assert_eq!(watch.take(end), None);
        assert_eq!(begin(&mut watch, r#""/2""#), watched("/2", 80, false));
        let end = r#"{"event":"end-file","reason":"quit"}"#;
        assert_eq!(watch.take(end), watched("/2", 80, false));
    }

    #[test]
    fn what_makes_no_sense_is_left_out() {
        let mut watch = Watch::default();
        for line in [
            "",
            "{",
            "[]",
            r#"{"request_id":0,"error":"success"}"#,
            r#"{"event":"idle"}"#,
            r#"{"event":"property-change","name":"path"}"#,
            r#"{"event":"property-change","name":"path","data":7}"#,
            r#"{"event":"property-change","name":"time-pos","data":"x"}"#,
        ] {
            assert_eq!(watch.take(line), None, "{line}");
        }
    }
}
