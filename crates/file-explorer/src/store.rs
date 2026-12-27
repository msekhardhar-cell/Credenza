//! What the explorer remembers: the user's settings, in a small file in its data folder.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;

use crate::settings::Settings;

pub struct Store {
    path: PathBuf,
}

impl Store {
    /// The one of this user.
    pub fn of_user() -> Result<Self> {
        let project = ProjectDirs::from("", "", "file-explorer");
        let project = project.context("this user has no home directory")?;
        Ok(Self::at(project.data_dir()))
    }

    fn at(dir: &Path) -> Self {
        Self {
            path: dir.join("settings.json"),
        }
    }

    /// The settings, or those that everyone begins with.
    pub fn settings(&self) -> Settings {
        let text = match std::fs::read(&self.path) {
            Ok(text) => text,
            Err(error) => {
                if error.kind() != ErrorKind::NotFound {
                    tracing::warn!(path = %self.path.display(), "cannot read a file: {error}");
                }
                return Settings::default();
            }
        };
        let settings = serde_json::from_slice(&text);
        settings.unwrap_or_else(|error| {
            tracing::warn!(path = %self.path.display(), "cannot understand a file: {error}");
            Settings::default()
        })
    }

    /// Writes the settings to a file beside the one there is first, so there is always a whole
    /// one.
    pub fn save(&self, settings: Settings) -> Result<()> {
        let write = || {
            std::fs::create_dir_all(self.path.parent().unwrap_or(Path::new("")))?;
            let beside = self
                .path
                .with_extension(format!("{}.new", std::process::id()));
            std::fs::write(&beside, serde_json::to_vec_pretty(&settings)?)?;
            std::fs::rename(&beside, &self.path)
        };
        write().with_context(|| format!("cannot write {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Sort;
    use crate::testing::TempDir;

    #[test]
    fn settings_are_kept() {
        let dir = TempDir::new("settings");
        let store = Store::at(&dir.path().join("new"));
        assert_eq!(store.settings(), Settings::default());
        let settings = Settings {
            sort: Sort::Newest,
            hidden: true,
        };
        store.save(settings).unwrap();
        assert_eq!(store.settings(), settings);
        std::fs::write(&store.path, "{\"sort\": \"new").unwrap();
        assert_eq!(store.settings(), Settings::default());
    }
}
