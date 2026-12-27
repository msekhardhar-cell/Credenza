//! Names of files: their order, and new ones.

use std::cmp::Ordering;
use std::ffi::{OsStr, OsString};
use std::iter::Peekable;
use std::path::Path;
use std::str::Chars;

/// Compares names so that `Part 2` comes before `Part 10`, ignoring case. As in the comic-reader.
pub fn compare(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let order = match (left.peek(), right.peek()) {
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let (a, b) = (number(&mut left), number(&mut right));
                // Without leading zeros, the longer one is the larger one.
                a.len().cmp(&b.len()).then(a.cmp(&b))
            }
            (Some(_), Some(_)) => {
                let lower = |chars: &mut Peekable<Chars<'_>>| {
                    let next = chars.next().into_iter();
                    next.flat_map(char::to_lowercase).collect::<String>()
                };
                lower(&mut left).cmp(&lower(&mut right))
            }
            // Those that differ only in case or zeros still have one order.
            (None, None) => return a.cmp(b),
            (left, right) => return left.is_some().cmp(&right.is_some()),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// Takes the digits that come next, without leading zeros.
fn number(chars: &mut Peekable<Chars<'_>>) -> String {
    let digits = std::iter::from_fn(|| chars.next_if(char::is_ascii_digit));
    let digits: String = digits.collect();
    digits.trim_start_matches('0').into()
}

/// What the last part of `path` is called.
pub fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// A `name` without what says the kind of file, and that with its dot. A folder has none.
pub fn split(name: &OsStr, is_folder: bool) -> (OsString, OsString) {
    let path = Path::new(name);
    match (path.file_stem(), path.extension()) {
        (Some(stem), Some(extension)) if !is_folder => {
            let mut dotted = OsString::from(".");
            dotted.push(extension);
            (stem.into(), dotted)
        }
        _ => (name.into(), OsString::new()),
    }
}

/// The first of `name`, `name (2)`, `name (3)`... that nothing `is_taken` by.
pub fn free(name: &OsStr, is_folder: bool, is_taken: impl Fn(&OsStr) -> bool) -> OsString {
    let (stem, extension) = split(name, is_folder);
    let numbered = (2_u32..).map(|number| {
        let mut name = stem.clone();
        name.push(format!(" ({number})"));
        name.push(&extension);
        name
    });
    let mut all = std::iter::once(name.to_os_string()).chain(numbered);
    all.find(|name| !is_taken(name)).unwrap_or_default()
}

/// Whether a file can be called `name`.
pub fn is_valid(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\0'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_count_as_numbers() {
        let mut names = ["p10.sfc", "P2.sfc", "p1.sfc", "p02b.sfc", "p2.sfc", "p"];
        names.sort_by(|a, b| compare(a, b));
        let sorted = ["p", "p1.sfc", "P2.sfc", "p2.sfc", "p02b.sfc", "p10.sfc"];
        assert_eq!(names, sorted);
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let taken = ["Zelda.sfc", "Zelda (2).sfc", "Disc 1.5", ".profile"];
        let free = |name: &str, is_folder| {
            let is_taken = |name: &OsStr| taken.iter().any(|taken| name == *taken);
            super::free(name.as_ref(), is_folder, is_taken)
        };
        assert_eq!(free("Mario.sfc", false), "Mario.sfc");
        assert_eq!(free("Zelda.sfc", false), "Zelda (3).sfc");
        assert_eq!(free("Disc 1.5", true), "Disc 1.5 (2)");
        assert_eq!(free(".profile", false), ".profile (2)");
    }

    #[test]
    fn some_names_are_impossible() {
        assert!(is_valid("Zelda (USA).sfc") && is_valid("..."));
        for name in ["", ".", "..", "a/b"] {
            assert!(!is_valid(name), "{name}");
        }
    }
}
