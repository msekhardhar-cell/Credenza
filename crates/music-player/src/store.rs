//! What the player remembers: the user's settings, what was playing, and where long
//! recordings were left.
//!
//! Small files in its data folder. They are written anew each time, to a file beside them
//! first, so there is always a whole one.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::queue::Repeat;
use crate::settings::Choices;
use crate::track::Track;

const SETTINGS: &str = "settings.json";
const QUEUE: &str = "queue.json";
const PLAYING: &str = "playing.json";
const POSITIONS: &str = "positions.json";

/// What was playing, and how.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case", default)]
pub struct Playing {
    /// The place of the track in the queue, as that was put in.
    pub at: usize,
    /// How far into it, in seconds.
    pub seconds: u64,
    pub shuffled: bool,
    pub repeat: Repeat,
    /// In percent.
    pub volume: u32,
}

impl Default for Playing {
    fn default() -> Self {
        Self {
            at: 0,
            seconds: 0,
            shuffled: false,
            repeat: Repeat::Off,
            volume: 100,
        }
    }
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// The one of this user.
    pub fn of_user() -> Result<Self> {
        let project = ProjectDirs::from("", "", "music-player");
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

    /// The tracks that were in the queue. Apart from the rest, as there can be thousands.
    pub fn queue(&self) -> Vec<Track> {
        self.read(QUEUE)
    }

    pub fn save_queue(&self, tracks: &[&Track]) -> Result<()> {
        self.write(QUEUE, &tracks)
    }

    pub fn playing(&self) -> Playing {
        self.read(PLAYING)
    }

    pub fn save_playing(&self, playing: &Playing) -> Result<()> {
        self.write(PLAYING, playing)
    }

    /// Where the recording at `path` was left.
    pub fn position(&self, path: &Path) -> Duration {
        let positions: BTreeMap<String, u64> = self.read(POSITIONS);
        let position = positions.get(&*path.to_string_lossy());
        position.map_or(Duration::ZERO, |seconds| Duration::from_secs(*seconds))
    }

    /// Remembers where the recording at `path` was left, or that it is to begin anew.
    pub fn save_position(&self, path: &Path, position: Duration) -> Result<()> {
        let mut positions: BTreeMap<String, u64> = self.read(POSITIONS);
        let path = path.to_string_lossy().into_owned();
        match position.as_secs() {
            0 => positions.remove(&path),
            seconds => positions.insert(path, seconds),
        };
        self.write(POSITIONS, &positions)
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

    #[test]
    fn what_was_playing_and_long_recordings_go_on() {
        let dir = TempDir::new("store");
        let store = Store::at(&dir.path().join("new"));
        assert_eq!(store.playing(), Playing::default());
        let playing = Playing {
            at: 1,
            seconds: 12,
            shuffled: true,
            repeat: Repeat::One,
            volume: 40,
        };
        store.save_playing(&playing).unwrap();
        assert_eq!(store.playing(), playing);
        let track = Track::of("/m/Một.mp3".into());
        store.save_queue(&[&track]).unwrap();
        assert_eq!(store.queue(), [track]);
        let (one, other) = (Path::new("/m/1.mp3"), Path::new("/m/2.mp3"));
        store
            .save_position(one, Duration::from_millis(61_500))
            .unwrap();
        assert_eq!(store.position(one), Duration::from_secs(61));
        assert_eq!(store.position(other), Duration::ZERO);
        store.save_position(one, Duration::ZERO).unwrap();
        assert_eq!(store.position(one), Duration::ZERO);
        std::fs::write(dir.path().join("new").join(PLAYING), "{").unwrap();
        assert_eq!(store.playing(), Playing::default());
        assert!(dir.path().join("new/playing.broken").is_file());
    }
}
