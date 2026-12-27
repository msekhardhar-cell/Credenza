//! The command line.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail, ensure};

pub const USAGE: &str = "\
Usage: file-explorer [options] [folder]

  --place <folder>                     a folder to begin at, beside the home folder and the
                                       drives; can be given several times
  --stdio                              speak to Hub over the standard input and output
  --windowed                           in a window rather than the whole screen
  --gamepad-mapping <mapping>          where the buttons of a gamepad are, as SDL writes it;
                                       can be given several times";

/// What the explorer was started with.
#[derive(PartialEq, Default, Debug)]
pub struct Options {
    /// Where to begin, instead of with all places.
    pub folder: Option<PathBuf>,
    pub places: Vec<PathBuf>,
    pub stdio: bool,
    pub windowed: bool,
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
                    let folder = &mut options.folder;
                    ensure!(folder.is_none(), "only one folder can be opened\n\n{USAGE}");
                    *folder = Some(PathBuf::from(argument));
                    continue;
                }
            };
            let mut value = || {
                let value = arguments.next();
                value.with_context(|| format!("{name} needs a value\n\n{USAGE}"))
            };
            match name {
                "--place" => options.places.push(value()?.into()),
                "--stdio" => options.stdio = true,
                "--windowed" => options.windowed = true,
                "--gamepad-mapping" => {
                    let mapping = value()?.into_string();
                    let mapping = mapping.map_err(|text| anyhow!("{text:?} is not text"))?;
                    options.gamepad_mappings.push(mapping);
                }
                _ => bail!("unknown option {name}\n\n{USAGE}"),
            }
        }
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Options> {
        Options::parse(arguments.iter().map(OsString::from))
    }

    #[test]
    fn every_option_is_read() {
        let options = parse(&[
            "--place",
            "/games",
            "--place",
            "/my videos",
            "--stdio",
            "--windowed",
            "--gamepad-mapping",
            "0300,Pad,a:b0",
            "/home",
        ]);
        let expected = Options {
            folder: Some("/home".into()),
            places: vec!["/games".into(), "/my videos".into()],
            stdio: true,
            windowed: true,
            gamepad_mappings: vec!["0300,Pad,a:b0".into()],
        };
        assert_eq!(options.unwrap(), expected);
        assert_eq!(parse(&[]).unwrap(), Options::default());
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        for arguments in [&["--place"][..], &["--unknown"], &["/a", "/b"]] {
            assert!(parse(arguments).is_err(), "{arguments:?}");
        }
    }
}
