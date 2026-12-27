//! Where one can begin: the user's home, the folders that whoever started this has named, the
//! drives, and the whole system.

use std::path::{Path, PathBuf};

use directories::BaseDirs;

use crate::folder::{Entry, Kind};
use crate::names::{compare, name_of};
use crate::texts;

/// Where systems put drives, and how many folders are above each.
const DRIVES: [(&str, usize); 3] = [("/run/media", 2), ("/media", 1), ("/mnt", 1)];

/// All places there are now, among them the folders `named`. This can wait for a drive.
pub fn all(named: &[PathBuf]) -> Vec<Entry> {
    let home = BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf());
    let home = home.map(|home| Entry::place(texts::HOME.into(), home, Kind::Home));
    let named = named.iter().filter(|path| path.is_dir());
    let named = named.map(|path| Entry::place(name_of(path), path.clone(), Kind::Folder));
    let drives = DRIVES
        .iter()
        .flat_map(|(at, depth)| below(Path::new(at), *depth));
    let drives = drives.map(|path| Entry::place(name_of(&path), path, Kind::Drive));
    // Within a Flatpak that is not the system.
    let system = (!Path::new("/.flatpak-info").exists())
        .then(|| Entry::place(texts::SYSTEM.into(), "/".into(), Kind::Drive));
    let mut places: Vec<Entry> = Vec::new();
    for place in home.into_iter().chain(named).chain(drives).chain(system) {
        if places.iter().all(|other| other.path != place.path) {
            places.push(place);
        }
    }
    places
}

/// The folders this `depth` below the one at `path`, by name. Those that others may not look
/// into are left out with what is in them.
fn below(path: &Path, depth: usize) -> Vec<PathBuf> {
    if depth == 0 {
        return vec![path.into()];
    }
    let entries = std::fs::read_dir(path).into_iter().flatten().flatten();
    let folders = entries
        .map(|entry| entry.path())
        .filter(|path| path.is_dir());
    let mut folders: Vec<_> = folders.collect();
    folders.sort_by(|a, b| compare(&name_of(a), &name_of(b)));
    folders
        .iter()
        .flat_map(|path| below(path, depth - 1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_place_is_there_once() {
        let dir = TempDir::new("places").with(&[("Games/a", ""), ("file", "")]);
        let games = dir.path().join("Games");
        let home = BaseDirs::new().unwrap().home_dir().to_path_buf();
        let missing = [dir.path().join("none"), dir.path().join("file")];
        let named = [&[games.clone(), games.clone(), home.clone()], &missing[..]].concat();
        let places = all(&named);
        assert_eq!(places[0].path, home);
        assert_eq!((&*places[1].name, &places[1].path), ("Games", &games));
        let count = |path: &Path| places.iter().filter(|place| place.path == path).count();
        assert_eq!((count(&games), count(&home)), (1, 1));
        assert!(missing.iter().all(|path| count(path) == 0));
    }

    #[test]
    fn drives_are_below_the_folder_of_the_user() {
        let dir =
            TempDir::new("drives").with(&[("me/USB 10/a", ""), ("me/USB 2/a", ""), ("x", "")]);
        let names: Vec<_> = below(dir.path(), 2)
            .iter()
            .map(|path| name_of(path))
            .collect();
        assert_eq!(names, ["USB 2", "USB 10"]);
        assert!(below(Path::new("/nowhere"), 1).is_empty());
    }
}
