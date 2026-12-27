//! Files that are only there under their name once they are complete.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// What a file that is being written ends in, after its own ending.
const UNFINISHED: &str = "part";

/// Where `file` is until it is complete.
pub(crate) fn unfinished(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".");
    name.push(UNFINISHED);
    name.into()
}

/// Gives `file`, which is complete, its name.
pub(crate) fn finish(file: &Path) -> io::Result<()> {
    std::fs::rename(unfinished(file), file)
}

/// Gives videos in `folder` and those below it their names that were being made when Hub ended
/// badly. They can be played up to that moment. To be called while none is being made.
pub fn recover(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return; // Nothing was ever recorded.
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // A link could lead round in a circle.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            recover(&path);
        } else if path.extension() == Some(OsStr::new(UNFINISHED)) {
            let file = path.with_extension("");
            if file.extension() == Some(OsStr::new("mkv"))
                && !file.exists()
                && let Err(error) = finish(&file)
            {
                tracing::warn!(path = %path.display(), %error, "cannot recover a video");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_videos_that_were_cut_off_are_recovered() {
        let folder = std::env::temp_dir().join(format!("hub-recover-{}", std::process::id()));
        let game = folder.join("Games/Zelda");
        std::fs::create_dir_all(&game).unwrap();
        for name in ["1.mkv.part", "2.png.part", "3.mkv", "3.mkv.part", "4.part"] {
            std::fs::write(game.join(name), name).unwrap();
        }
        recover(&folder);
        let mut names: Vec<_> = std::fs::read_dir(&game)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        let left = ["1.mkv", "2.png.part", "3.mkv", "3.mkv.part", "4.part"];
        assert_eq!(names, left);
        assert_eq!(std::fs::read(game.join("3.mkv")).unwrap(), b"3.mkv");
        std::fs::remove_dir_all(&folder).unwrap();
        recover(&folder);
    }
}
