//! Covers and backgrounds the user chose, as copies in the data folder (ADR-0031).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use hub_core::{Edit, Edits};

use crate::images::store;

/// The largest file taken.
const MOST_BYTES: u64 = 100 * 1024 * 1024;

/// The directory with the copies.
pub struct OwnImages(PathBuf);

impl OwnImages {
    /// The copies are in `dir`, which need not exist.
    pub fn new(dir: PathBuf) -> Self {
        Self(dir)
    }

    /// Copies the image in `file`, and returns where the copy is. The same image is
    /// copied once.
    pub fn take(&self, file: &Path) -> Result<PathBuf> {
        let size = std::fs::metadata(file)?.len();
        ensure!(size <= MOST_BYTES, "the file is too large");
        let bytes = std::fs::read(file)?;
        let extension = store::check(&bytes)?;
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let copy = self.0.join(format!("{:016x}.{extension}", hasher.finish()));
        if !copy.is_file() {
            std::fs::create_dir_all(&self.0)
                .with_context(|| format!("creating {}", self.0.display()))?;
            // Whole or not at all.
            let part = copy.with_extension("part");
            std::fs::write(&part, &bytes)
                .and_then(|()| std::fs::rename(&part, &copy))
                .with_context(|| format!("writing {}", copy.display()))?;
        }
        Ok(copy)
    }

    /// Deletes the copy that `edit` was about, unless `edits` still use it.
    pub fn release(&self, edit: &Edit, edits: &Edits) {
        let Edit::Image(copy) = edit else {
            return;
        };
        let is_copy = copy.parent() == Some(&self.0);
        if !is_copy || edits.images().any(|used| used == copy) {
            return;
        }
        if let Err(error) = std::fs::remove_file(copy) {
            tracing::warn!(path = %copy.display(), %error, "cannot delete an image");
        }
    }
}

#[cfg(test)]
mod tests {
    use hub_core::{Field, ItemId, Target};

    use super::*;

    #[test]
    fn a_copy_lives_as_long_as_it_is_used() {
        let dir = std::env::temp_dir().join(format!("hub-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let picture = dir.join("My Picture.JPG");
        image::RgbImage::new(2, 3)
            .save_with_format(&picture, image::ImageFormat::Png)
            .unwrap();
        std::fs::write(dir.join("text.png"), "not an image").unwrap();

        let images = OwnImages::new(dir.join("own"));
        assert!(images.take(&dir.join("text.png")).is_err());
        assert!(images.take(&dir.join("missing.png")).is_err());
        assert!(!dir.join("own").exists());
        let copy = images.take(&picture).unwrap();
        assert_eq!(images.take(&picture).unwrap(), copy);
        assert_eq!(copy.extension().unwrap(), "png", "by what it is");
        std::fs::remove_file(&picture).unwrap();

        let mut edits = Edits::default();
        let edit = Edit::Image(copy.clone());
        let cover = |edits: &mut Edits, id: u64, edit: Option<Edit>| {
            edits.set(&Target::Item(ItemId::new(id)), Field::Cover, edit);
        };
        for id in [1, 2] {
            cover(&mut edits, id, Some(edit.clone()));
        }
        cover(&mut edits, 1, None);
        images.release(&edit, &edits);
        assert!(copy.exists(), "the other item uses it");
        cover(&mut edits, 2, None);
        images.release(&edit, &edits);
        assert!(!copy.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
