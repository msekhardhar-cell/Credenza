//! Changes to what emulators keep their settings in. What Hub does not set stays as it is.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// Says what is in a file.
type Read<'a> = &'a dyn Fn(&Path) -> io::Result<String>;

/// The files of an emulator, as they are to be for a game.
pub(super) struct Files<'a> {
    read: Read<'a>,
    /// What one that is not there would have been given first.
    first: Option<(PathBuf, String)>,
    /// Those that were asked for: where each is, what is in it now, and whether that is new.
    files: Vec<(PathBuf, String, bool)>,
}

impl<'a> Files<'a> {
    pub(super) fn new(read: Read<'a>, first: Option<(PathBuf, String)>) -> Self {
        Self {
            read,
            first,
            files: Vec::new(),
        }
    }

    /// Writes a file that is Hub's alone.
    pub(super) fn write(&mut self, path: PathBuf, contents: String) {
        self.files.push((path, contents, true));
    }

    /// Changes a file that has more in it. Nothing takes the place of one that cannot be read.
    pub(super) fn change(&mut self, path: PathBuf, change: impl Fn(&str) -> String) {
        if let Some((_, contents, is_new)) = self.files.iter_mut().find(|file| file.0 == path) {
            let now = change(contents);
            *is_new |= now != *contents;
            *contents = now;
            return;
        }
        let was = match (self.read)(&path) {
            Ok(was) => was,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let first = self.first.take_if(|first| first.0 == path);
                first.map(|(_, contents)| contents).unwrap_or_default()
            }
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "cannot set up an emulator");
                return;
            }
        };
        let now = change(&was);
        let is_new = now != was;
        self.files.push((path, now, is_new));
    }

    /// Those to be written, with what is in them.
    pub(super) fn changed(self) -> impl Iterator<Item = (PathBuf, String)> {
        let files = self.files.into_iter();
        files.filter_map(|(path, contents, is_new)| is_new.then_some((path, contents)))
    }
}

/// The file that `was`, with the lines `ours` in `section` in place of those that are to be
/// `replaced`. The section is added if there is none.
pub(super) fn with_lines(
    was: &str,
    section: &str,
    replaced: impl Fn(&str) -> bool,
    ours: &str,
) -> String {
    let mut file = String::with_capacity(was.len() + ours.len());
    let (mut is_in, mut is_done) = (false, false);
    for line in was.lines() {
        if line.trim_start().starts_with('[') {
            is_in = line.trim() == section;
        } else if is_in && replaced(line) {
            continue;
        }
        file += line;
        file.push('\n');
        if is_in && !is_done {
            file += ours;
            is_done = true;
        }
    }
    if !is_done {
        file += &format!("\n{section}\n{ours}");
    }
    file
}
