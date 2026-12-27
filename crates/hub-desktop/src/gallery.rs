//! The pictures and videos of the screen that are there (ADR-0064). The files say all there is to
//! know: what they show by the folder they are in, and when by when they were written.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use hub_core::{Capture, Texts, TimeStyle};

use crate::captures::{Folders, KINDS};
use crate::when;

/// How many folders are within each other: the type of what is shown, and its name.
const DEPTH: usize = 2;

/// Everything in `folders`, the newest first, with dates and times in `style`.
pub fn list(folders: &Folders, style: TimeStyle, texts: &Texts) -> Vec<Capture> {
    let mut found = Vec::new();
    gather(&folders.pictures, DEPTH, &mut found);
    if folders.videos != folders.pictures {
        gather(&folders.videos, DEPTH, &mut found);
    }
    let mut found: Vec<_> = { found.into_iter() }
        .filter_map(|(path, at)| {
            let mut found = capture(folders, path)?;
            let moment = when::moment(at, style.zone);
            found.day = style.day(&moment, texts);
            found.time = style.time(&moment, texts);
            Some((at, found))
        })
        .collect();
    // Several of one moment stay in the order of their names.
    found.sort_by(|(at, one), (other_at, other)| {
        other_at.cmp(at).then_with(|| other.path.cmp(&one.path))
    });
    found.into_iter().map(|(_, capture)| capture).collect()
}

/// The files in `folder`, and in those below it up to `depth`.
fn gather(folder: &Path, depth: usize, found: &mut Vec<(PathBuf, SystemTime)>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return; // Nothing was ever captured.
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth > 0 {
                gather(&entry.path(), depth - 1, found);
            }
        } else if let Ok(at) = entry.metadata().and_then(|file| file.modified()) {
            found.push((entry.path(), at));
        }
    }
}

/// What there is to say about the file at `path`, but when it was made.
fn capture(folders: &Folders, path: PathBuf) -> Option<Capture> {
    let is_video = match path.extension().and_then(OsStr::to_str)? {
        "png" => false,
        "mkv" => true,
        _ => return None,
    };
    let root = if path.starts_with(&folders.videos) {
        &folders.videos
    } else {
        &folders.pictures
    };
    let title = title(path.strip_prefix(root).ok()?)?;
    Some(Capture {
        is_video,
        title,
        day: String::new(),
        time: String::new(),
        cover: match is_video {
            true => cover(folders, &path).filter(|cover| cover.is_file()),
            false => Some(path.clone()),
        },
        path,
    })
}

/// What the file at `path` in one of the folders shows.
fn title(path: &Path) -> Option<String> {
    let folder = path.parent().and_then(Path::file_name);
    match folder.and_then(OsStr::to_str) {
        Some(folder) if !KINDS.contains(&folder) => Some(folder.into()),
        // RetroArch puts its own right there, and the time after the name of the game.
        _ => {
            let name = path.file_stem()?.to_str()?;
            let mut parts = name.rsplitn(3, '-');
            let is_time = |part: Option<&str>| {
                part.is_some_and(|part| {
                    part.len() == 6 && part.bytes().all(|byte| byte.is_ascii_digit())
                })
            };
            let has_time = is_time(parts.next()) && is_time(parts.next());
            let game = parts.next().filter(|_| has_time);
            Some(game.unwrap_or(name).into())
        }
    }
}

/// Where the small picture of the video at `path` is, if there is one.
pub fn cover(folders: &Folders, path: &Path) -> Option<PathBuf> {
    let within = path.strip_prefix(&folders.videos).ok()?;
    Some(folders.covers.join(within).with_extension("png"))
}

/// Deletes the picture or video at `path`, with its folder if nothing else is in that.
pub fn delete(folders: &Folders, path: &Path) -> io::Result<()> {
    std::fs::remove_file(path)?;
    let cover = cover(folders, path);
    if let Some(cover) = &cover {
        // It need not have one.
        let _ = std::fs::remove_file(cover);
    }
    for file in [Some(path), cover.as_deref()].into_iter().flatten() {
        for folder in file.ancestors().skip(1).take(DEPTH) {
            let roots = [&folders.pictures, &folders.videos, &folders.covers];
            // Only an empty one can be removed this way.
            if roots.contains(&&folder.to_path_buf()) || std::fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hub_core::Language;

    use super::*;

    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folders(tag: &str) -> (TempDir, Folders) {
        let root = std::env::temp_dir().join(format!("hub-gallery-{tag}-{}", std::process::id()));
        let folders = Folders {
            pictures: root.join("Pictures"),
            videos: root.join("Videos"),
            covers: root.join("covers"),
        };
        (TempDir(root), folders)
    }

    /// Writes an empty file that is `age` seconds old.
    fn write(path: PathBuf, age: u64) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = std::fs::File::create(&path).unwrap();
        let at = SystemTime::now() - Duration::from_secs(age);
        file.set_modified(at).unwrap();
        path
    }

    #[test]
    fn everything_is_listed_the_newest_first() {
        let (_root, folders) = folders("list");
        write(folders.pictures.join("Games/Zelda/1.png"), 30);
        write(folders.videos.join("Games/Zelda/2.mkv"), 10);
        write(folders.pictures.join("Credenza/3.png"), 20);
        write(
            folders
                .pictures
                .join("Games/Metroid-Fusion-251226-140500.png"),
            40,
        );
        // Neither what is not finished nor what is something else.
        write(folders.videos.join("Games/Zelda/4.mkv.part"), 0);
        write(folders.pictures.join("Games/Zelda/notes.txt"), 0);
        write(folders.covers.join("Games/Zelda/2.png"), 0);
        let found = list(&folders, TimeStyle::default(), Language::English.texts());
        let titles: Vec<_> = found.iter().map(|one| one.title.as_str()).collect();
        assert_eq!(titles, ["Zelda", "Credenza", "Zelda", "Metroid-Fusion"]);
        assert!(found[0].is_video && !found[1].is_video);
        assert_eq!(
            found[0].cover,
            Some(folders.covers.join("Games/Zelda/2.png"))
        );
        assert_eq!(found[1].cover.as_ref(), Some(&found[1].path));
    }

    #[test]
    fn deleting_leaves_no_empty_folders_and_nothing_else_alone() {
        let (_root, folders) = folders("delete");
        let video = write(folders.videos.join("Games/Zelda/1.mkv"), 0);
        let cover = write(folders.covers.join("Games/Zelda/1.png"), 0);
        let one = write(folders.pictures.join("Games/Zelda/1.png"), 0);
        let other = write(folders.pictures.join("Games/Zelda/2.png"), 0);
        delete(&folders, &video).unwrap();
        assert!(!video.exists() && !cover.exists());
        assert!(!folders.videos.join("Games").exists() && folders.videos.exists());
        delete(&folders, &one).unwrap();
        assert!(!one.exists() && other.exists());
        assert!(delete(&folders, &one).is_err());
    }
}
