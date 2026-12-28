//! What is remembered about the browser, in a file beside it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// How long an answer about the newest version counts, in seconds.
const DAY: i64 = 24 * 60 * 60;

/// What is remembered.
#[derive(Clone, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The version that is installed.
    pub version: Option<String>,
    /// When there last was an answer about the newest one, in seconds since the Unix epoch.
    pub asked: Option<i64>,
    /// Whether it is still to be installed, as that broke off.
    pub is_awaited: bool,
}

impl Kept {
    fn path(folder: &Path) -> PathBuf {
        folder.join("browser.json")
    }

    /// Reads it from the `folder` of the browser. Nothing is remembered if that cannot be done:
    /// then it is installed once more, over the one there is.
    pub fn read(folder: &Path) -> Self {
        let read = fs::read(Self::path(folder)).ok();
        let kept = read.and_then(|read| serde_json::from_slice(&read).ok());
        kept.unwrap_or_default()
    }

    /// Writes it there, whole or not at all.
    pub fn write(&self, folder: &Path) {
        let write = || -> Result<()> {
            fs::create_dir_all(folder)?;
            let path = Self::path(folder);
            let new = path.with_extension("new");
            fs::write(&new, serde_json::to_vec(self)?)?;
            Ok(fs::rename(new, path)?)
        };
        if let Err(error) = write() {
            tracing::warn!("cannot remember how it is with the browser: {error:#}");
        }
    }

    /// Whether to ask for a newer one at the time `now`. A clock can have been wrong.
    pub fn is_due(&self, now: i64) -> bool {
        self.asked
            .is_none_or(|asked| !(asked..asked.saturating_add(DAY)).contains(&now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_asked_for_once_a_day() {
        let asked = |asked| Kept {
            asked,
            ..Kept::default()
        };
        assert!(asked(None).is_due(5));
        assert!(!asked(Some(5)).is_due(5));
        assert!(!asked(Some(5)).is_due(4 + DAY));
        assert!(asked(Some(5)).is_due(5 + DAY));
        assert!(asked(Some(5)).is_due(4), "the clock was ahead");
    }
}
