//! What the reader remembers: the user's own settings, and how far each comic was read.
//!
//! Two small files in its data folder. They are written anew each time, to a file beside
//! them first, so there is always a whole one.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::settings::Choices;

const SETTINGS: &str = "settings.json";
const POSITIONS: &str = "positions.json";

/// How far a comic was read.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Progress {
    /// The page that was showing, counted from 1.
    pub page: usize,
    /// How many there are.
    pub pages: usize,
    /// Whether the last one was seen.
    pub finished: bool,
}

/// The same as it is stored.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Kept {
    #[serde(flatten)]
    pub progress: Progress,
    /// When that was, in seconds since the Unix epoch. An older reader did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<i64>,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// The one of this user.
    pub fn of_user() -> Result<Self> {
        let project = ProjectDirs::from("", "", "comic-reader");
        let project = project.context("this user has no home directory")?;
        Ok(Self::at(project.data_dir()))
    }

    pub fn at(dir: &Path) -> Self {
        Self { dir: dir.into() }
    }

    pub fn settings(&self) -> Choices {
        self.read(SETTINGS)
    }

    pub fn save_settings(&self, settings: &Choices) -> Result<()> {
        self.write(SETTINGS, settings)
    }

    /// The page to open `comic` at, counted from 0. One that was read to its end begins anew.
    pub fn page(&self, comic: &Path) -> usize {
        let positions = self.positions();
        let kept = positions.get(&*comic.to_string_lossy());
        let progress = kept.map(|kept| kept.progress);
        let unfinished = progress.filter(|progress| !progress.finished);
        unfinished.map_or(0, |progress| progress.page.saturating_sub(1))
    }

    /// Remembers how far `comic` was read at a `time`, in seconds since the Unix epoch.
    pub fn save_progress(&self, comic: &Path, progress: Progress, time: i64) -> Result<()> {
        // Read again, as another reader may have written it.
        let mut positions = self.positions();
        let kept = Kept {
            progress,
            time: Some(time),
        };
        positions.insert(comic.to_string_lossy().into_owned(), kept);
        self.write(POSITIONS, &positions)
    }

    /// How far each comic was read, by its path.
    pub fn positions(&self) -> BTreeMap<String, Kept> {
        self.read(POSITIONS)
    }

    /// What the file called `name` has. One that cannot be understood is kept under another
    /// name, as it is about to be replaced.
    fn read<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let path = self.dir.join(name);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                if error.kind() != ErrorKind::NotFound {
                    tracing::warn!(path = %path.display(), "cannot read a file: {error}");
                }
                return T::default();
            }
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!(path = %path.display(), "cannot understand a file: {error}");
            if let Err(error) = std::fs::rename(&path, path.with_extension("broken")) {
                tracing::warn!("cannot set it aside: {error}");
            }
            T::default()
        })
    }

    fn write(&self, name: &str, value: &impl Serialize) -> Result<()> {
        let path = self.dir.join(name);
        let write = || {
            std::fs::create_dir_all(&self.dir)?;
            let beside = path.with_extension(format!("{}.new", std::process::id()));
            std::fs::write(&beside, serde_json::to_vec_pretty(value)?)?;
            std::fs::rename(&beside, &path)
        };
        write().with_context(|| format!("cannot write {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn progress(page: usize, finished: bool) -> Progress {
        Progress {
            page,
            pages: 40,
            finished,
        }
    }

    #[test]
    fn a_comic_goes_on_where_it_was_left() {
        let dir = TempDir::new("positions");
        let store = Store::at(&dir.path().join("new"));
        let (one, two) = (Path::new("/c/Một 1.cbz"), Path::new("/c/2.cbz"));
        assert_eq!(store.page(one), 0);
        store.save_progress(one, progress(7, false), 1).unwrap();
        store.save_progress(two, progress(40, true), 2).unwrap();
        let again = Store::at(&dir.path().join("new"));
        assert_eq!((again.page(one), again.page(two)), (6, 0));
    }

    #[test]
    fn settings_are_kept_and_what_is_broken_is_set_aside() {
        let dir = TempDir::new("settings");
        let store = Store::at(dir.path());
        assert_eq!(store.settings(), Choices::default());
        let choices = Choices {
            two_pages: Some(false),
            ..Choices::default()
        };
        store.save_settings(&choices).unwrap();
        assert_eq!(store.settings(), choices);
        std::fs::write(dir.path().join(SETTINGS), "{\"two-pages\": fal").unwrap();
        assert_eq!(store.settings(), Choices::default());
        let kept = std::fs::read_to_string(dir.path().join("settings.broken"));
        assert_eq!(kept.unwrap(), "{\"two-pages\": fal");
    }
}
