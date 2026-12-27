//! Walking content directories.

use std::path::{Path, PathBuf};

use hub_traits::{FileSystem, StorageError};

/// Visits `root` and every directory below it, handing `visit` each one with
/// its files, parents before children and in sorted order.
///
/// Hidden entries are skipped, as are directories `enter` rejects. A directory
/// that cannot be read is logged and skipped; a missing root is not worth a
/// warning, since the default roots are only places content *might* be.
pub fn walk(
    fs: &dyn FileSystem,
    root: &Path,
    enter: &dyn Fn(&Path) -> bool,
    visit: &mut dyn FnMut(&Path, &[PathBuf]),
) {
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let entries = match fs.read_dir(&dir) {
            Ok(entries) => entries,
            Err(StorageError::NotFound(_)) => {
                tracing::debug!(path = %dir.display(), "content directory does not exist");
                continue;
            }
            Err(error) => {
                tracing::warn!(path = %dir.display(), %error, "skipping unreadable directory");
                continue;
            }
        };
        let (dirs, files): (Vec<_>, Vec<_>) = entries
            .into_iter()
            .filter(|entry| !file_name(&entry.path).starts_with('.'))
            .partition(|entry| entry.is_dir);
        let files: Vec<_> = files.into_iter().map(|entry| entry.path).collect();
        visit(&dir, &files);
        // Reversed, so the stack pops them in sorted order.
        let dirs = dirs.into_iter().rev().map(|entry| entry.path);
        pending.extend(dirs.filter(|dir| enter(dir)));
    }
}

/// The last component of `path`, lossily decoded for display and matching.
pub fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The file name without its extension, lossily decoded.
pub fn stem(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

/// The extension in lower case, or an empty string.
pub fn extension(path: &Path) -> String {
    let extension = path.extension().unwrap_or_default();
    extension.to_string_lossy().to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::MemoryFs;

    #[test]
    fn visits_in_order_and_skips_hidden_and_rejected() {
        let fs = MemoryFs::empty_files(&[
            "/r/b/2",
            "/r/a/1",
            "/r/a/deep/3",
            "/r/.git/x",
            "/r/skip/y",
            "/r/.hidden",
            "/r/top",
        ]);
        let mut seen = Vec::new();
        walk(
            &fs,
            Path::new("/r"),
            &|dir| file_name(dir) != "skip",
            &mut |_, files| seen.extend(files.iter().map(|f| f.display().to_string())),
        );
        assert_eq!(seen, ["/r/top", "/r/a/1", "/r/a/deep/3", "/r/b/2"]);
    }

    #[test]
    fn a_missing_root_is_empty() {
        let fs = MemoryFs::default();
        walk(&fs, Path::new("/nope"), &|_| true, &mut |_, _| {
            panic!("nothing to visit")
        });
    }
}
