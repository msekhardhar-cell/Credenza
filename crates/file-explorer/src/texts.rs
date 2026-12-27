//! Every text of the interface.

use std::path::PathBuf;

use crate::names::name_of;
use crate::work::{Outcome, Task, Why};

pub const TITLE: &str = "Files";
pub const HOME: &str = "Home";
pub const SYSTEM: &str = "System";

pub const OPEN: &str = "Open";
pub const SELECT: &str = "Select";
pub const SELECT_ALL: &str = "Select all";
pub const COPY: &str = "Copy";
pub const MOVE: &str = "Move";
pub const RENAME: &str = "Rename";
pub const NEW_FOLDER: &str = "New folder";
pub const TRASH: &str = "Move to trash";
pub const SORT: &str = "Sort by";
pub const BY_NAME: &str = "Name";
pub const NEWEST: &str = "Newest first";
pub const LARGEST: &str = "Largest first";
pub const HIDDEN: &str = "Hidden files";
pub const ON: &str = "On";
pub const OFF: &str = "Off";

pub const KEEP_BOTH: &str = "Keep both";
pub const REPLACE: &str = "Replace";
pub const SKIP: &str = "Skip";
pub const CANCEL: &str = "Cancel";
pub const DELETE_FOREVER: &str = "Delete forever";
pub const GO_ON: &str = "Continue";
pub const STOP: &str = "Stop";
pub const STOP_THIS: &str = "Stop here?";

pub const SHIFT: &str = "Shift";
pub const SPACE: &str = "Space";
pub const DELETE: &str = "Delete";
pub const DONE: &str = "Done";

pub const NAME_IS_TAKEN: &str = "There is something with this name";
pub const NAME_IS_IMPOSSIBLE: &str = "Nothing can have this name";
pub const EMPTY: &str = "Nothing here";

/// These, by name if it is one.
fn these(paths: &[PathBuf]) -> String {
    match paths {
        [one] => format!("“{}”", name_of(one)),
        _ => format!("{} items", paths.len()),
    }
}

pub fn selected(count: usize) -> String {
    format!("{count} selected")
}

/// What the user can put into a folder.
pub fn held(paths: &[PathBuf], moves: bool) -> String {
    format!("{} {}", if moves { MOVE } else { COPY }, these(paths))
}

/// The row that puts them there.
pub fn paste(paths: &[PathBuf], moves: bool) -> String {
    format!("{} here", held(paths, moves))
}

pub fn already_here(names: &[String], of: usize) -> String {
    match names {
        [name] => format!("“{name}” is already here"),
        _ => format!("{} of {of} items are already here", names.len()),
    }
}

pub fn no_trash(paths: &[PathBuf]) -> String {
    let these = these(paths);
    format!(
        "{these} cannot go to the trash. Delete {} forever?",
        if paths.len() == 1 { "it" } else { "them" }
    )
}

/// What is being done.
pub fn doing(task: &Task) -> String {
    match task {
        Task::Transfer { paths, moves, .. } => {
            format!(
                "{} {}",
                if *moves { "Moving" } else { "Copying" },
                these(paths)
            )
        }
        Task::Trash(paths) => format!("Moving {} to the trash", these(paths)),
        Task::Delete(paths) => format!("Deleting {}", these(paths)),
        Task::Rename(path, _) => format!("Renaming “{}”", name_of(path)),
        Task::NewFolder(..) => NEW_FOLDER.into(),
    }
}

/// What the user has to know about how a task went, if anything.
pub fn trouble(outcome: &Outcome) -> Option<String> {
    if outcome.is_lost {
        return Some("Something went wrong".into());
    }
    let (path, why) = outcome.failed.first()?;
    let reason = match why {
        Why::Io(error) => self::error(error),
        Why::IntoItself => "a folder cannot go into itself".into(),
        Why::Exists => "there is something with this name".into(),
        Why::Special => "it is not a file".into(),
        Why::Link(name) => format!("this disk cannot have the link “{name}”"),
        Why::Name(name) => format!("this disk cannot have the name “{name}”"),
        Why::Trash(reason) => format!("the trash does not take it: {reason}"),
        Why::StillThere(error) => {
            format!(
                "it was copied, but is also still where it was: {}",
                self::error(error)
            )
        }
        Why::Stopped => return None,
    };
    let one = format!("“{}”: {reason}", name_of(path));
    Some(match outcome.failed.len() {
        1 => one,
        more => format!("{one} (and {} more)", more - 1),
    })
}

pub fn cannot_look(name: &str, error: &std::io::Error) -> String {
    format!("“{name}” cannot be opened: {}", self::error(error))
}

pub fn cannot_open(name: &str) -> String {
    format!("“{name}” cannot be opened")
}

/// What the system says, without its number.
fn error(error: &std::io::Error) -> String {
    let text = error.to_string();
    let text = text.split(" (os error").next().unwrap_or(&text);
    let mut chars = text.chars();
    let first = chars.next().map(|first| first.to_lowercase().to_string());
    first.unwrap_or_default() + chars.as_str()
}

/// So many bytes, as disks are sold.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["kB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1000.0;
    let mut unit = 0;
    // What would be rounded to 1000 is one of the next.
    while size >= 999.5 && unit + 1 < UNITS.len() {
        size /= 1000.0;
        unit += 1;
    }
    let digits = usize::from(size < 9.95);
    format!("{size:.digits$} {}", UNITS[unit])
}

pub fn amount(done: u64, total: u64) -> String {
    format!("{} / {}", size(done), size(total))
}

#[cfg(test)]
mod tests {
    use std::io::Error;

    use super::*;

    #[test]
    fn sizes_are_short() {
        let sizes = [0, 999, 1000, 9_949, 9_950, 999_499, 999_500, 4_700_000_000];
        let shown = [
            "0 B", "999 B", "1.0 kB", "9.9 kB", "10 kB", "999 kB", "1.0 MB", "4.7 GB",
        ];
        assert_eq!(sizes.map(size), shown);
    }

    #[test]
    fn trouble_is_told_with_its_reason() {
        let full = || Why::Io(Error::from_raw_os_error(28));
        let mut outcome = Outcome::default();
        assert_eq!(trouble(&outcome), None);
        outcome.failed.push(("/a/b.iso".into(), full()));
        let told = trouble(&outcome).unwrap();
        assert_eq!(told, "“b.iso”: no space left on device");
        outcome.failed.push(("/a/c".into(), Why::Exists));
        assert!(trouble(&outcome).unwrap().ends_with("(and 1 more)"));
    }
}
