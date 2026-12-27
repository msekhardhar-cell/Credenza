//! What tests need: a folder of their own.

use std::path::{Path, PathBuf};

/// A folder that is gone when this is.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        Self::within(&std::env::temp_dir(), name)
    }

    /// One in the folder `within`.
    pub fn within(within: &Path, name: &str) -> Self {
        let dir = within.join(format!("file-explorer-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Writes these files, and the folders they are in.
    pub fn with(self, files: &[(&str, &str)]) -> Self {
        for (name, contents) in files {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
        self
    }

    /// Everything in it, folders with a slash at the end, sorted.
    pub fn all(&self) -> Vec<String> {
        fn walk(dir: &Path, root: &Path, all: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                let name = path.strip_prefix(root).unwrap().to_string_lossy();
                let is_folder = entry.file_type().unwrap().is_dir();
                all.push(format!("{name}{}", if is_folder { "/" } else { "" }));
                if is_folder {
                    walk(&path, root, all);
                }
            }
        }
        let mut all = Vec::new();
        walk(&self.0, &self.0, &mut all);
        all.sort();
        all
    }

    pub fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
