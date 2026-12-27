use super::*;

/// A folder for one test, deleted with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("hub-bios-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    /// A file of this `size` that begins with `start`.
    fn file(&self, path: &str, start: &[u8], size: u64) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, start).unwrap();
        let file = File::options().write(true).open(&path).unwrap();
        file.set_len(size.max(start.len() as u64)).unwrap();
        path
    }

    fn needs(&self, consoles: &'static [Console]) -> Needs {
        Needs::new(consoles, &self.0.join("bios"), self.0.join("own"))
    }

    /// What is found in the folder with games, and where it goes.
    fn found(&self, needs: &Needs) -> Vec<(PathBuf, Destination)> {
        let found = needs.find(&[self.0.join("games")], &|| false);
        found
            .into_iter()
            .map(|found| (found.file, found.to))
            .collect()
    }

    fn place(&self, place: &str) -> Destination {
        Destination::Path(self.0.join("bios").join(place))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_part_has_files() {
    let of_emulators = [PLAYSTATION_3, XBOX];
    for console in OF_CORES.iter().chain(&of_emulators) {
        for part in console.parts {
            let rows: Vec<_> = part.rows().collect();
            assert!(!rows.is_empty(), "{}", part.name);
            for row in rows {
                let is_checksum = |sha1: &str| sha1.len() == 40;
                assert!(row.sha1.is_none_or(is_checksum), "{row:?}");
                assert_eq!(row.size.is_none(), !part.holds.is_empty(), "{row:?}");
                let in_folder = part
                    .folder
                    .is_none_or(|folder| row.place.starts_with(folder));
                assert!(in_folder, "{row:?}");
            }
        }
    }
    let lines = KNOWN.lines().filter(|line| !line.starts_with('#'));
    let parts = OF_CORES.iter().chain(&of_emulators);
    let parts = parts.flat_map(|console| console.parts);
    let rows: usize = parts.map(|part| part.rows().count()).sum();
    assert_eq!(rows, lines.count(), "every line is for something");
}

#[test]
fn a_file_is_known_by_its_checksum_under_any_name() {
    let folder = Folder::new("checksum");
    let abc = folder.file("games/a/thing.BIN", b"abc", 3);
    let candidate = Candidate {
        path: &abc,
        size: 3,
        sha1: OnceCell::new(),
    };
    let row = |size, sha1, place| Row {
        size: Some(size),
        sha1,
        place,
    };
    // Of "abc", as in the standard.
    let right = Some("a9993e364706816aba3e25717850c26c9cd0d89d");
    let part = part("colecovision");
    assert!(candidate.is(&part, &row(3, right, "x/b.bin")));
    assert!(!candidate.is(&part, &row(4, right, "x/b.bin")));
    assert!(!candidate.is(&part, &row(3, Some("a9"), "x/b.bin")));
    // Lists do not have every version.
    assert!(candidate.is(&part, &row(3, Some("a9"), "x/thing.bin")));
}

#[test]
fn what_is_found_goes_where_it_belongs() {
    let folder = Folder::new("found");
    let needs = folder.needs(OF_CORES);
    let all = [
        System::Intellivision,
        System::NeoGeo,
        System::Dreamcast,
        System::Snes,
    ];
    // The Dreamcast does without, and nothing is known to be needed for the SNES.
    let lacking = [System::Intellivision, System::NeoGeo];
    assert_eq!(needs.lacking(all), lacking);
    let only = needs.clone().only_for(&[System::NeoGeo]);
    assert_eq!(only.lacking(all), [System::NeoGeo]);
    assert!(folder.found(&needs).is_empty());

    let exec = folder.file("games/bios/EXEC.BIN", b"", 8192);
    folder.file("games/bios/grom.bin", b"", 100);
    folder.file("games/a/neogeo.zip", b"another", 9);
    let archive = b"PK 000-lo.lo PK sfix.sfix PK sm1.sm1";
    let neo_geo = folder.file("games/neogeo/neogeo.zip", archive, 0);
    assert_eq!(
        folder.found(&needs),
        [
            (exec, folder.place("exec.bin")),
            (neo_geo, folder.place("fbneo/neogeo.zip"))
        ]
    );
    // One that is not whole is as good as none.
    folder.file("bios/exec.bin", b"", 8192);
    folder.file("bios/grom.bin", b"", 100);
    folder.file("bios/fbneo/neogeo.zip", archive, 0);
    assert_eq!(needs.lacking(all), [System::Intellivision]);
    assert!(folder.found(&needs).is_empty());
    folder.file("bios/grom.bin", b"", 2048);
    assert!(needs.lacking(all).is_empty());
}

#[test]
fn a_stand_in_gives_way_to_an_original() {
    let folder = Folder::new("stand-in");
    let needs = folder.needs(const { &[PLAYSTATION_2] });
    let system = [System::PlayStation2];
    let size = 4 << 20;
    let stand_in = folder.place("pcsx2/bios/OpenPS2BIOS.bin");
    let downloads = needs.downloads();
    assert_eq!(downloads.len(), 1);
    assert_eq!(downloads[0].1, stand_in);
    assert_eq!(needs.lacking(system), system);

    let there = folder.file("bios/pcsx2/bios/OpenPS2BIOS.bin", b"", size);
    assert!(needs.lacking(system).is_empty());
    assert_eq!(needs.downloads().len(), 1, "there may be a newer one");
    needs.prefer_originals();
    assert!(there.is_file());

    // One is enough of those the user has, and the best is taken.
    folder.file("games/ps2-0100j-20000117.bin", b"", size);
    let best = folder.file("games/ps2-0230a-20080220.bin", b"", size);
    let place = folder.place("pcsx2/bios/ps2-0230a-20080220.bin");
    assert_eq!(folder.found(&needs), [(best, place)]);

    folder.file("bios/pcsx2/bios/my own.bin", b"", size);
    assert!(folder.found(&needs).is_empty());
    assert!(needs.downloads().is_empty());
    needs.prefer_originals();
    assert!(!there.exists());
    assert!(needs.lacking(system).is_empty());
}

#[test]
fn what_an_emulator_is_given_is_not_copied() {
    let folder = Folder::new("given");
    let needs = folder.needs(const { &[PLAYSTATION_3] });
    let given = PLAYSTATION_3.parts[0].given.unwrap();
    folder.file("games/a/PS3UPDAT.PUP", b"another", 0);
    let firmware = folder.file("games/b/ps3updat.pup", b"SCEUF\0", 0);
    folder.file("games/c/PS3UPDAT.PUP", b"SCEUF\0", 0);
    let to = Destination::Emulator(given);
    assert_eq!(folder.found(&needs), [(firmware, to.clone())]);
    let (source, destination) = needs.downloads()[0].clone();
    assert_eq!(destination, to);
    assert_eq!(source.fixed().unwrap().size, 206_197_916);

    folder.file(&format!("own/{}", given.has), b"x", 0);
    assert!(needs.lacking([System::PlayStation3]).is_empty());
    assert!(folder.found(&needs).is_empty() && needs.downloads().is_empty());
}

#[test]
fn looking_can_be_given_up() {
    let folder = Folder::new("given-up");
    folder.file("games/exec.bin", b"", 8192);
    let needs = folder.needs(OF_CORES);
    assert!(needs.find(&[folder.0.join("games")], &|| true).is_empty());
}
