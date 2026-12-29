//! What the program is told when it is started.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

pub const USAGE: &str = "\
Usage: hub-compositor [--windowed] --folder <path>

Shows Credenza and the programs that it opens in one window.

  --windowed       in a window rather than on the whole screen
  --folder <path>  where programs find it: there are the displays \"hub\", \"around\",
                   \"player\" and \"over\" in there, for WAYLAND_DISPLAY

It speaks with Credenza over the standard input and output.";

#[derive(PartialEq, Debug)]
pub struct Options {
    pub windowed: bool,
    /// Where the sockets are.
    pub folder: PathBuf,
}

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let (mut windowed, mut folder) = (false, None);
        while let Some(option) = arguments.next() {
            match option.to_str() {
                Some("--windowed") => windowed = true,
                Some("--folder") => {
                    let path = arguments.next().map(PathBuf::from);
                    let path = path.filter(|path| path.is_absolute());
                    folder = Some(path.context("the folder needs a whole path")?);
                }
                _ => bail!("{option:?} is not known"),
            }
        }
        let folder = folder.context("no folder is named")?;
        Ok(Self { windowed, folder })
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
        let options = |windowed| Options {
            windowed,
            folder: "/run/a".into(),
        };
        assert_eq!(typed("--folder /run/a").unwrap(), options(false));
        assert_eq!(typed("--windowed --folder /run/a").unwrap(), options(true));
        for wrong in ["", "--windowed", "--folder", "--folder a", "--folder /a b"] {
            assert!(typed(wrong).is_err(), "{wrong}");
        }
    }
}
