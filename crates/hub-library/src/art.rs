//! Finding artwork that is already on disk.

use std::path::{Path, PathBuf};

use hub_traits::FileSystem;

use crate::walk::{extension, stem};

/// The first of `files` that is an image named one of `names`, trying the
/// names in order and ignoring case.
pub fn named(files: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(|name| {
        let is_match = |file: &&PathBuf| is_image(file) && stem(file).eq_ignore_ascii_case(name);
        files.iter().find(is_match).cloned()
    })
}

/// The files directly inside `dir`; empty when it cannot be read.
pub fn files_in(fs: &dyn FileSystem, dir: &Path) -> Vec<PathBuf> {
    let entries = fs.read_dir(dir).unwrap_or_default().into_iter();
    entries
        .filter(|entry| !entry.is_dir)
        .map(|entry| entry.path)
        .collect()
}

/// Whether the file is of a format the frontend can show.
pub fn is_image(path: &Path) -> bool {
    matches!(extension(path).as_str(), "jpg" | "jpeg" | "png")
}
