//! The command line.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::settings::Choices;

pub const USAGE: &str = "\
Usage: music-player [options] [file or folder...]
       music-player devices

Plays files, folders with everything in them, and playlists (.m3u, .m3u8). Without any, it goes
on with what was playing last.

What comes with this queue, instead of what is set in the menu:
  --replay-gain off|track|album        which loudness that the files name is evened out
  --gapless yes|no                     whether tracks follow each other without a gap
  --visual bars|ring|wave|flow|off     what moves with the music

  --start <number>                     the track to begin with, counted from 1
  --shuffle yes|no                     whether to play in random order
  --device <name>                      what to play on, instead of the usual device
  --background                         go on playing when the window is left
  --decorated                          with the record and what is playing beside each other
  --windowed                           in a window rather than the whole screen
  --gamepad-mapping <mapping>          where the buttons of a gamepad are, as SDL writes it;
                                       can be given several times

  --devices                            only list the names of the devices
  --stdio                              speak to Credenza over the standard input and output

The second form only says what can be played on, as lines of JSON.";

/// What the player was started with.
#[derive(PartialEq, Default, Debug)]
pub struct Options {
    /// What to play, in this order. Nothing to go on with what there was.
    pub paths: Vec<PathBuf>,
    pub choices: Choices,
    /// The place of the first track to play, from 0.
    pub start: usize,
    pub shuffle: Option<bool>,
    pub device: Option<String>,
    pub background: bool,
    pub windowed: bool,
    pub decorated: bool,
    /// Whether Hub started the player, and says what to play.
    pub stdio: bool,
    pub gamepad_mappings: Vec<String>,
}

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut options = Self::default();
        while let Some(argument) = arguments.next() {
            let name = match argument.to_str() {
                Some(name) if name.starts_with("--") => name,
                _ => {
                    options.paths.push(argument.into());
                    continue;
                }
            };
            let mut value = || {
                let value = arguments.next();
                value.with_context(|| format!("{name} needs a value\n\n{USAGE}"))
            };
            let choices = &mut options.choices;
            match name {
                "--replay-gain" => choices.replay_gain = Some(named(name, &value()?)?),
                "--gapless" => choices.gapless = Some(yes(name, &value()?)?),
                "--visual" => choices.visual = Some(named(name, &value()?)?),
                "--start" => {
                    let number = value()?
                        .to_str()
                        .and_then(|text| text.parse::<usize>().ok());
                    let number = number.and_then(|number| number.checked_sub(1));
                    let number = number.with_context(|| format!("{name} counts from 1\n\n{USAGE}"));
                    options.start = number?;
                }
                "--shuffle" => options.shuffle = Some(yes(name, &value()?)?),
                "--device" => options.device = Some(text(value()?)?),
                "--background" => options.background = true,
                "--windowed" => options.windowed = true,
                "--decorated" => options.decorated = true,
                "--stdio" => options.stdio = true,
                "--gamepad-mapping" => options.gamepad_mappings.push(text(value()?)?),
                _ => bail!("unknown option {name}\n\n{USAGE}"),
            }
        }
        Ok(options)
    }
}

fn text(value: OsString) -> Result<String> {
    value
        .into_string()
        .map_err(|text| anyhow!("{text:?} is not text"))
}

/// Reads what is stored by the same name.
fn named<T: DeserializeOwned>(option: &str, value: &OsStr) -> Result<T> {
    let text = value.to_string_lossy();
    let known = serde_json::from_value(Value::String(text.clone().into_owned()));
    known.map_err(|_| anyhow!("{option} cannot be {text:?}\n\n{USAGE}"))
}

fn yes(option: &str, value: &OsStr) -> Result<bool> {
    match value.to_str() {
        Some("yes") => Ok(true),
        Some("no") => Ok(false),
        _ => bail!("{option} is yes or no, not {value:?}\n\n{USAGE}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Visual;
    use crate::track::ReplayGain;

    fn parse(arguments: &[&str]) -> Result<Options> {
        Options::parse(arguments.iter().map(OsString::from))
    }

    #[test]
    fn options_and_paths_can_be_mixed() {
        let line = "a.mp3 --replay-gain track --gapless no --visual ring --start 3 --shuffle yes \
                    --background --windowed --decorated --stdio --gamepad-mapping 03,Pad,a:b1 b";
        let options = parse(&line.split_whitespace().collect::<Vec<_>>()).unwrap();
        let expected = Options {
            paths: vec!["a.mp3".into(), "b".into()],
            choices: Choices {
                replay_gain: Some(ReplayGain::Track),
                gapless: Some(false),
                visual: Some(Visual::Ring),
                cover: None,
                lyrics: None,
                ..Choices::default()
            },
            start: 2,
            shuffle: Some(true),
            device: None,
            background: true,
            windowed: true,
            decorated: true,
            stdio: true,
            gamepad_mappings: vec!["03,Pad,a:b1".into()],
        };
        assert_eq!(options, expected);
        assert_eq!(parse(&[]).unwrap(), Options::default());
        for wrong in [
            &["--start", "0"][..],
            &["--gapless", "maybe"],
            &["--replay-gain"],
            &["--replay-gain", "loud"],
            &["--loud"],
        ] {
            assert!(parse(wrong).is_err(), "{wrong:?}");
        }
    }
}
