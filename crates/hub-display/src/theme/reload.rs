//! Showing another theme, or edits to the current one, while Hub runs.
//!
//! Slint cannot put another component into an existing window, so this takes
//! a second window in the state of the first and then closes that one.

use std::cell::{Cell, RefCell};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use anyhow::Result;
use slint_interpreter::{ComponentHandle, ComponentInstance};

use crate::theme::package;

/// How often to look for edits. A reload waits for one interval without any, so
/// as not to read files an editor is still writing.
const CHECK_EVERY: Duration = Duration::from_millis(250);
/// How much of a theme to look at. A directory with more is not a theme.
const MAX_FILES: usize = 2_000;

/// The open window, for as long as Hub runs.
pub type Current = Rc<RefCell<ComponentInstance>>;

/// The directories of the themes in use and the state their files were in.
pub struct Watched {
    dirs: Vec<PathBuf>,
    fingerprint: u64,
}

impl Watched {
    /// Notes the state of `dirs`. Do this before reading the themes, so that an
    /// edit made meanwhile is not missed.
    pub fn new(dirs: Vec<PathBuf>) -> Self {
        Self {
            fingerprint: fingerprints(&dirs),
            dirs,
        }
    }
}

/// Watches the themes and calls `edited` after each edit. Runs until the timer is
/// dropped.
pub fn watch(themes: Watched, edited: impl Fn() + 'static) -> slint::Timer {
    let shown = Cell::new(themes.fingerprint);
    let last = Cell::new(shown.get());
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, CHECK_EVERY, move || {
        let now = fingerprints(&themes.dirs);
        let settled = last.replace(now) == now;
        if !settled || shown.replace(now) == now {
            return;
        }
        edited();
    });
    timer
}

/// Replaces the open window by `new`, at the same size.
pub fn take_over(current: &Current, new: ComponentInstance) -> Result<()> {
    let old = current.borrow().clone_strong();
    let (from, to) = (old.window(), new.window());
    to.set_size(from.size());
    to.set_maximized(from.is_maximized());
    to.set_fullscreen(from.is_fullscreen());
    // In this order: Slint quits when no window is left.
    new.show()?;
    old.hide()?;
    current.replace(new);
    Ok(())
}

/// Changes when any file under one of `dirs` does.
fn fingerprints(dirs: &[PathBuf]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for dir in dirs {
        fingerprint(dir).hash(&mut hasher);
    }
    hasher.finish()
}

/// Changes when any file under `dir` is added, removed or written.
fn fingerprint(dir: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut pending = vec![dir.to_path_buf()];
    let mut seen = 0;
    let root = dir;
    while let Some(dir) = pending.pop() {
        let top = dir == root;
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            seen += 1;
            if seen > MAX_FILES {
                return hasher.finish();
            }
            // What is not part of the theme does not change how it looks.
            if top && package::is_authoring(&path) {
                continue;
            }
            // Not following links, which could lead in circles.
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            (&path, metadata.len(), metadata.modified().ok()).hash(&mut hasher);
            if metadata.is_dir() {
                pending.push(path);
            }
        }
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_anywhere_in_a_theme_are_noticed() {
        let dir = std::env::temp_dir().join(format!("hub-reload-{}", std::process::id()));
        fs::create_dir_all(dir.join("img")).unwrap();
        fs::write(dir.join("theme.toml"), "a").unwrap();
        let before = fingerprint(&dir);
        assert_eq!(fingerprint(&dir), before);
        fs::write(dir.join("img/a.svg"), "").unwrap();
        let added = fingerprint(&dir);
        fs::write(dir.join("theme.toml"), "ab").unwrap();
        let edited = fingerprint(&dir);
        fs::create_dir(dir.join("screenshots")).unwrap();
        fs::write(dir.join("screenshots/a.png"), "").unwrap();
        assert_eq!(fingerprint(&dir), edited, "not part of the theme");
        fs::remove_dir_all(&dir).unwrap();
        assert!(before != added && added != edited);
    }
}
