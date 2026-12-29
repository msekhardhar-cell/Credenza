//! The command line.

use std::ffi::OsString;

use anyhow::{Context, Result, bail};

use crate::region::Region;

pub const USAGE: &str = "\
Usage: hub-compositor [--region <x,y,width,height>] [--windowed] [--stdio] [--overlay-key]
                      -- <program> [<argument>...]

Shows the windows of a program in a part of the screen.

  --region <x,y,width,height>  which part, in fractions of the screen; all of it if not given
  --windowed                   in a window rather than on the whole screen
  --stdio                      speak with Credenza over the standard input and output
  --overlay-key                have Shift+Tab be for Credenza rather than for the program";

/// What is asked for.
#[derive(PartialEq, Debug)]
pub struct Options {
    pub region: Region,
    pub windowed: bool,
    pub stdio: bool,
    pub overlay_key: bool,
    pub program: OsString,
    pub arguments: Vec<OsString>,
}

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut region = Region::WHOLE;
        let (mut windowed, mut stdio, mut overlay_key) = (false, false, false);
        loop {
            let option = arguments.next().context("no program is named")?;
            match option.to_str() {
                Some("--region") => {
                    let value = arguments.next().unwrap_or_default();
                    let value = value.to_string_lossy();
                    region = Region::parse(&value)
                        .with_context(|| format!("{value:?} is no part of a screen"))?;
                }
                Some("--windowed") => windowed = true,
                Some("--stdio") => stdio = true,
                Some("--overlay-key") => overlay_key = true,
                Some("--") => break,
                _ => bail!("{option:?} is not known"),
            }
        }
        Ok(Self {
            region,
            windowed,
            stdio,
            overlay_key,
            program: arguments.next().context("no program is named")?,
            arguments: arguments.collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(line: &str) -> Result<Options> {
        Options::parse(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn what_follows_the_dashes_is_the_programs() {
        let options = typed("--stdio --region 0,0,0.5,1 -- game --windowed -- x").unwrap();
        assert_eq!(options.region, Region::parse("0,0,0.5,1").unwrap());
        assert!(options.stdio && !options.windowed && !options.overlay_key);
        assert_eq!(options.program, "game");
        assert_eq!(options.arguments, ["--windowed", "--", "x"]);
        assert_eq!(typed("-- game").unwrap().region, Region::WHOLE);
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        for line in [
            "",
            "game",
            "--",
            "--region 2,0,1,1 -- game",
            "--region",
            "--else -- game",
        ] {
            assert!(typed(line).is_err(), "{line}");
        }
    }
}
