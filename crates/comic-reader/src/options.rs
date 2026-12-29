//! The command line.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::settings::{Choices, Direction};

pub const USAGE: &str = "\
Usage: comic-reader [options] <file.cbz>
       comic-reader covers <list>
       comic-reader positions

How to show comics, instead of what is set in the menu, until the reader is closed:
  --direction ltr|rtl|strip            the way pages follow each other
  --default-direction ltr|rtl|strip    the same, for comics that do not say theirs
  --two-pages yes|no                   two pages side by side, on a wide screen
  --cover-alone yes|no                 the first page by itself then
  --fit screen|width                   whole pages, or as wide as the screen
  --split-wide yes|no                  the two halves of a wide page one after the other
  --crop yes|no                        cut off empty borders
  --background black|gray|white        what is around the pages

  --page <number>                      where to begin, instead of where the comic was left
  --decorated                          smaller, with the comics of its folder beside it
  --stdio                              speak to Hub over the standard input and output
  --windowed                           in a window rather than the whole screen
  --gamepad-mapping <mapping>          where the buttons of a gamepad are, as SDL writes it;
                                       can be given several times

With covers, images of covers are made, as a file says: on each line
{\"comic\": <file.cbz>, \"cover\": <image.jpg>}

With positions, it says how far each comic was read, as with --stdio, and does nothing else";

/// What the reader was started with.
#[derive(PartialEq, Debug)]
pub struct Options {
    pub comic: PathBuf,
    pub choices: Choices,
    pub default_direction: Option<Direction>,
    /// Counted from 1.
    pub page: Option<usize>,
    pub stdio: bool,
    pub windowed: bool,
    pub decorated: bool,
    pub gamepad_mappings: Vec<String>,
}

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut comic = None;
        let mut options = Self {
            comic: PathBuf::new(),
            choices: Choices::default(),
            default_direction: None,
            page: None,
            stdio: false,
            windowed: false,
            decorated: false,
            gamepad_mappings: Vec::new(),
        };
        while let Some(argument) = arguments.next() {
            let name = match argument.to_str() {
                Some(name) if name.starts_with("--") => name,
                _ => {
                    ensure!(comic.is_none(), "only one comic can be opened\n\n{USAGE}");
                    comic = Some(PathBuf::from(argument));
                    continue;
                }
            };
            let mut value = || {
                let value = arguments.next();
                value.with_context(|| format!("{name} needs a value\n\n{USAGE}"))
            };
            let choices = &mut options.choices;
            match name {
                "--direction" => choices.direction = Some(named(name, &value()?)?),
                "--default-direction" => {
                    options.default_direction = Some(named(name, &value()?)?);
                }
                "--two-pages" => choices.two_pages = Some(yes(name, &value()?)?),
                "--cover-alone" => choices.cover_alone = Some(yes(name, &value()?)?),
                "--fit" => choices.fit = Some(named(name, &value()?)?),
                "--split-wide" => choices.split_wide = Some(yes(name, &value()?)?),
                "--crop" => choices.crop = Some(yes(name, &value()?)?),
                "--background" => choices.background = Some(named(name, &value()?)?),
                "--page" => {
                    let value = value()?;
                    let page = value.to_str().and_then(|page| page.parse().ok());
                    let page = page.filter(|page| *page > 0);
                    options.page = Some(page.with_context(|| {
                        format!("{name} is a number from 1 on, not {value:?}\n\n{USAGE}")
                    })?);
                }
                "--stdio" => options.stdio = true,
                "--windowed" => options.windowed = true,
                "--decorated" => options.decorated = true,
                "--gamepad-mapping" => {
                    let mapping = value()?.into_string();
                    let mapping = mapping.map_err(|text| anyhow!("{text:?} is not text"))?;
                    options.gamepad_mappings.push(mapping);
                }
                _ => bail!("unknown option {name}\n\n{USAGE}"),
            }
        }
        options.comic = comic.with_context(|| USAGE.to_string())?;
        Ok(options)
    }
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
    use crate::settings::{Background, Fit};

    fn parse(arguments: &[&str]) -> Result<Options> {
        Options::parse(arguments.iter().map(OsString::from))
    }

    #[test]
    fn every_option_is_read() {
        let options = parse(&[
            "--direction",
            "strip",
            "--default-direction",
            "rtl",
            "--two-pages",
            "no",
            "--cover-alone",
            "yes",
            "--fit",
            "width",
            "a b.cbz",
            "--split-wide",
            "yes",
            "--crop",
            "no",
            "--background",
            "gray",
            "--page",
            "12",
            "--stdio",
            "--windowed",
            "--decorated",
            "--gamepad-mapping",
            "0300,Pad,a:b0",
            "--gamepad-mapping",
            "0301,Pad,a:b1",
        ]);
        let expected = Options {
            comic: "a b.cbz".into(),
            choices: Choices {
                direction: Some(Direction::Strip),
                two_pages: Some(false),
                cover_alone: Some(true),
                fit: Some(Fit::Width),
                split_wide: Some(true),
                crop: Some(false),
                background: Some(Background::Gray),
            },
            default_direction: Some(Direction::RightToLeft),
            page: Some(12),
            stdio: true,
            windowed: true,
            decorated: true,
            gamepad_mappings: vec!["0300,Pad,a:b0".into(), "0301,Pad,a:b1".into()],
        };
        assert_eq!(options.unwrap(), expected);
    }

    #[test]
    fn mistakes_are_explained() {
        for (arguments, says) in [
            (&[][..], "Usage"),
            (&["a.cbz", "b.cbz"], "only one"),
            (&["a.cbz", "--fit"], "--fit needs a value"),
            (&["a.cbz", "--fit", "height"], "--fit cannot be \"height\""),
            (&["a.cbz", "--crop", "maybe"], "yes or no"),
            (&["a.cbz", "--page", "0"], "from 1 on"),
            (&["a.cbz", "--loud"], "unknown option --loud"),
        ] {
            let error = parse(arguments).unwrap_err().to_string();
            assert!(error.contains(says), "{error}");
        }
    }
}
