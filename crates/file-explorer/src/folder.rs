//! What is in a folder.

use std::cmp::Ordering;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::names::{compare, name_of};
use crate::settings::{Settings, Sort};

/// What something is, for its picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Home,
    Drive,
    Folder,
    Video,
    Music,
    Picture,
    Book,
    Game,
    Archive,
    File,
}

impl Kind {
    /// What a file called `name` seems to be.
    fn of_file(name: &str) -> Self {
        let extension = Path::new(name).extension().unwrap_or_default();
        match &*extension.to_string_lossy().to_lowercase() {
            "mkv" | "mp4" | "avi" | "mov" | "webm" | "m4v" | "ts" | "wmv" | "mpg" => Self::Video,
            "mp3" | "flac" | "ogg" | "opus" | "m4a" | "wav" | "aac" | "wma" | "m3u8" => Self::Music,
            "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "bmp" | "svg" => Self::Picture,
            "cbz" | "cbr" | "cb7" | "epub" | "pdf" => Self::Book,
            "chd" | "iso" | "cue" | "bin" | "nes" | "sfc" | "smc" | "gb" | "gbc" | "gba"
            | "nds" | "3ds" | "n64" | "z64" | "gen" | "md" | "sms" | "gg" | "pce" | "cso"
            | "pbp" | "rvz" | "wbfs" | "m3u" => Self::Game,
            "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "zst" | "bz2" => Self::Archive,
            _ => Self::File,
        }
    }
}

/// Something in a folder, or a place to begin at.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    /// In bytes, of a file.
    pub size: Option<u64>,
    /// When it was changed last.
    pub modified: Option<SystemTime>,
}

impl Entry {
    /// A place called `name`.
    pub fn place(name: String, path: PathBuf, kind: Kind) -> Self {
        Self {
            name,
            path,
            kind,
            size: None,
            modified: None,
        }
    }

    /// Whether it can be gone into.
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, Kind::Home | Kind::Drive | Kind::Folder)
    }
}

/// Everything in the folder at `path`, in no order. A link is what it leads to, if that is there.
pub fn read(path: &Path) -> io::Result<Vec<Entry>> {
    let entries = std::fs::read_dir(path)?.map(|entry| {
        let path = entry?.path();
        let metadata = path.metadata().or_else(|_| path.symlink_metadata()).ok();
        let name = name_of(&path);
        let is_folder = metadata.as_ref().is_some_and(std::fs::Metadata::is_dir);
        Ok(Entry {
            kind: if is_folder {
                Kind::Folder
            } else {
                Kind::of_file(&name)
            },
            size: metadata
                .as_ref()
                .filter(|_| !is_folder)
                .map(|file| file.len()),
            modified: metadata.and_then(|file| file.modified().ok()),
            name,
            path,
        })
    });
    entries.collect()
}

/// The `entries` to show, in order.
pub fn arrange(entries: &[Entry], settings: Settings) -> Vec<Entry> {
    let shown = entries.iter();
    let shown = shown.filter(|entry| settings.hidden || !entry.name.starts_with('.'));
    let mut shown: Vec<_> = shown.cloned().collect();
    shown.sort_by(|a, b| {
        let by_choice = match settings.sort {
            Sort::Name => Ordering::Equal,
            Sort::Newest => b.modified.cmp(&a.modified),
            Sort::Largest => b.size.cmp(&a.size),
        };
        let folders_first = b.is_folder().cmp(&a.is_folder());
        let by_name = || compare(&a.name, &b.name);
        folders_first.then(by_choice).then_with(by_name)
    });
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn folders_come_first_and_hidden_files_are_left_out() {
        let dir = TempDir::new("read").with(&[
            ("b 10.mkv", "123"),
            ("b 2.mkv", "12345"),
            (".secret", ""),
            ("z/in.txt", ""),
        ]);
        std::os::unix::fs::symlink("nowhere", dir.path().join("a link")).unwrap();
        std::os::unix::fs::symlink("z", dir.path().join("to z")).unwrap();
        let entries = read(dir.path()).unwrap();
        let names = |sort, hidden| {
            let shown = arrange(&entries, Settings { sort, hidden });
            let names = shown.into_iter().map(|entry| entry.name);
            names.collect::<Vec<_>>().join(",")
        };
        assert_eq!(names(Sort::Name, false), "to z,z,a link,b 2.mkv,b 10.mkv");
        assert_eq!(
            names(Sort::Largest, true),
            "to z,z,a link,b 2.mkv,b 10.mkv,.secret",
            "a link that leads nowhere has the size of its text"
        );
        let video = entries.iter().find(|entry| entry.name == "b 2.mkv");
        let video = video.unwrap();
        assert_eq!((video.kind, video.size), (Kind::Video, Some(5)));
        assert!(read(&dir.path().join("none")).is_err());
    }
}
