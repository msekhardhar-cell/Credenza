//! What the program is told when it is started.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

pub const USAGE: &str = "\
Usage: hub-compositor [--windowed | --direct [--display <id>]] --folder <path>

Shows Credenza and the programs that it opens in one window, or without a desktop.

  --windowed       in a window rather than on the whole screen
  --direct         on the console it is started from, where there is no desktop
  --display <id>   the display to show on, if it is there
  --folder <path>  where programs find it: there are the displays \"hub\", \"around\",
                   \"player\" and \"over\" in there, for WAYLAND_DISPLAY

It speaks with Credenza over the standard input and output.";

#[derive(PartialEq, Debug)]
pub struct Options {
    pub windowed: bool,
    pub direct: bool,
    /// The id of the display that is chosen, by which the graphics card is.
    pub display: Option<String>,
    /// Where the sockets are.
    pub folder: PathBuf,
}

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let (mut windowed, mut direct) = (false, false);
        let (mut display, mut folder) = (None, None);
        while let Some(option) = arguments.next() {
            match option.to_str() {
                Some("--windowed") => windowed = true,
                Some("--direct") => direct = true,
                Some("--display") => {
                    let id = arguments.next().and_then(|id| id.into_string().ok());
                    display = Some(id.context("no display is named")?);
                }
                Some("--folder") => {
                    let path = arguments.next().map(PathBuf::from);
                    let path = path.filter(|path| path.is_absolute());
                    folder = Some(path.context("the folder needs a whole path")?);
                }
                _ => bail!("{option:?} is not known"),
            }
        }
        let folder = folder.context("no folder is named")?;
        if windowed && direct {
            bail!("without a desktop there is no window");
        }
        if display.is_some() && !direct {
            bail!("the desktop has the displays");
        }
        Ok(Self {
            windowed,
            direct,
            display,
            folder,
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
    fn the_folder_is_needed_and_the_rest_is_not() {
        let options = |windowed, direct| Options {
            windowed,
            direct,
            display: None,
            folder: "/run/a".into(),
        };
        assert_eq!(typed("--folder /run/a").unwrap(), options(false, false));
        assert_eq!(
            typed("--windowed --folder /run/a").unwrap(),
            options(true, false)
        );
        assert_eq!(
            typed("--direct --folder /run/a").unwrap(),
            options(false, true)
        );
        let chosen = typed("--direct --display SAM-1 --folder /run/a").unwrap();
        assert_eq!(chosen.display.as_deref(), Some("SAM-1"));
        for wrong in [
            "--direct --folder /a --display",
            "--display SAM-1 --folder /a",
            "",
            "--windowed",
            "--folder",
            "--folder a",
            "--folder /a b",
            "--windowed --direct --folder /a",
        ] {
            assert!(typed(wrong).is_err(), "{wrong}");
        }
    }
}
