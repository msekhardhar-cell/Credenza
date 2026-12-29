//! The command line.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use crate::region::Region;

pub const USAGE: &str = "\
Usage: hub-compositor [--region <x,y,width,height>] [--glow] [--windowed] [--stdio] [--overlay-key]
                      (--socket <path> | -- <program> [<argument>...])

Shows the windows of a program in a part of the screen.

  --region <x,y,width,height>  which part, in fractions of the largest 16:9 in the
                               middle of the screen; all of the screen if not given
  --glow                       have the colors of the program around that part
  --windowed                   in a window rather than on the whole screen
  --stdio                      speak with Credenza over the standard input and output
  --overlay-key                have Shift+Tab be for Credenza rather than for the program
  --socket <path>              start nothing, but wait there for a program that somebody else starts";

/// What is asked for.
#[derive(PartialEq, Debug)]
pub struct Options {
    pub region: Region,
    /// Whether what is around it has its colors.
    pub glow: bool,
    pub windowed: bool,
    pub stdio: bool,
    pub overlay_key: bool,
    pub player: Whom,
}

/// Whose windows are shown.
#[derive(PartialEq, Debug)]
pub enum Whom {
    /// Those of this program, which is started with these arguments.
    Program(OsString, Vec<OsString>),
    /// Those of whoever comes to the socket at this path.
    Comes(PathBuf),
}

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let mut region = Region::Whole;
        let (mut windowed, mut stdio, mut overlay_key) = (false, false, false);
        let mut glow = false;
        let player = loop {
            let option = arguments.next().context("no program is named")?;
            match option.to_str() {
                Some("--region") => {
                    let value = arguments.next().unwrap_or_default();
                    let value = value.to_string_lossy();
                    region = Region::parse(&value)
                        .with_context(|| format!("{value:?} is no part of a screen"))?;
                }
                Some("--glow") => glow = true,
                Some("--windowed") => windowed = true,
                Some("--stdio") => stdio = true,
                Some("--overlay-key") => overlay_key = true,
                Some("--socket") => {
                    let path = arguments.next().map(PathBuf::from);
                    let path = path.filter(|path| path.is_absolute());
                    let path = path.context("the socket needs a whole path")?;
                    if arguments.next().is_some() {
                        bail!("nothing can follow the socket");
                    }
                    break Whom::Comes(path);
                }
                Some("--") => {
                    let program = arguments.next().context("no program is named")?;
                    break Whom::Program(program, arguments.collect());
                }
                _ => bail!("{option:?} is not known"),
            }
        };
        Ok(Self {
            region,
            glow,
            windowed,
            stdio,
            overlay_key,
            player,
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
        let arguments = ["--windowed", "--", "x"].map(OsString::from);
        assert_eq!(
            options.player,
            Whom::Program("game".into(), arguments.into())
        );
        assert_eq!(typed("-- game").unwrap().region, Region::Whole);
    }

    #[test]
    fn a_program_can_come_by_itself() {
        let options = typed("--stdio --socket /run/a").unwrap();
        assert!(options.stdio);
        assert_eq!(options.player, Whom::Comes("/run/a".into()));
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
            "--socket",
            "--socket a",
            "--socket /a -- game",
        ] {
            assert!(typed(line).is_err(), "{line}");
        }
    }
}
