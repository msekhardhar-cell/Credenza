//! What the program is told when it is started.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

pub const USAGE: &str = "\
Usage: hub-compositor [--windowed | --direct] --folder <path>

Shows Credenza and the programs that it opens in one window, or without a desktop.

  --windowed       in a window rather than on the whole screen
  --direct         on the console it is started from, where there is no desktop
  --folder <path>  where programs find it: there are the displays \"hub\", \"around\",
                   \"player\" and \"over\" in there, for WAYLAND_DISPLAY

It speaks with Credenza over the standard input and output.";

#[derive(PartialEq, Debug)]
pub struct Options {
    pub windowed: bool,
    pub direct: bool,
    /// Where the sockets are.
    pub folder: PathBuf,
}

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut arguments = arguments.into_iter();
        let (mut windowed, mut direct, mut folder) = (false, false, None);
        while let Some(option) = arguments.next() {
            match option.to_str() {
                Some("--windowed") => windowed = true,
                Some("--direct") => direct = true,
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
        Ok(Self {
            windowed,
            direct,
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
        for wrong in [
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
