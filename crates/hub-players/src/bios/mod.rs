//! The BIOS files that consoles need (ADR-0048): which are there, which are among the user's files
//! under any name, and which their makers let anyone download.
//!
//! What is known by checksum is in `known.txt`. Nothing here is copied or downloaded: that is up
//! to the adapter.

use std::cell::OnceCell;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use hub_core::{Lack, System};

use crate::checksum;
use crate::release::{Download, Releases};

/// The files there are, a line for each.
const KNOWN: &str = include_str!("known.txt");
/// How the names of files end that can be one.
const EXTENSIONS: [&str; 6] = ["bin", "rom", "pce", "zip", "qcow2", "pup"];
/// How deep files are looked for in a folder. A link can lead back to where it is.
const DEEPEST: usize = 8;
/// How much is read of a file to see what is in it.
const LOOKED_AT: u64 = 16 << 20;

/// What a console needs of BIOS files.
#[derive(Clone, Copy)]
pub(crate) struct Console {
    system: System,
    /// Whether its games do not start without. Others only run better with it.
    is_needed: bool,
    /// It takes one file for each of these.
    parts: &'static [Part],
}

/// One of the files that a console takes. Often one of several does.
#[derive(Clone, Copy)]
struct Part {
    /// What they are for in `known.txt`.
    name: &'static str,
    /// The folder where the emulator takes any, if there is one.
    folder: Option<&'static str>,
    /// Those that only do for games from some regions, by their places. Of the others, any does.
    regions: &'static [(&'static str, &'static [&'static str])],
    /// What is in one that is not known by its checksum.
    holds: &'static [&'static [u8]],
    /// Where one is that may be passed on.
    source: Option<Source>,
    /// How the emulator has to be given it, if it does not read it where it is.
    given: Option<Given>,
}

/// Where a file can be downloaded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// It is the file of the newest of these.
    Newest(Releases),
    /// It is always the same.
    Fixed {
        /// Where it is. This may be without encryption, as the checksum is known.
        url: &'static str,
        /// Its SHA-256 checksum.
        sha256: &'static str,
        /// Its size in bytes.
        size: u64,
        /// The file that is meant, if this is an archive.
        inside: Option<&'static str>,
    },
}

/// How an emulator is given a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Given {
    /// What it is started with, before the file. It ends by itself then, without a window.
    pub arguments: &'static [&'static str],
    /// A file it has among its own once it was given that.
    pub has: &'static str,
}

/// Where a file goes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Destination {
    /// To this path.
    Path(PathBuf),
    /// To the emulator.
    Emulator(Given),
}

/// A file of the user's that is needed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    /// The file.
    pub file: PathBuf,
    /// Where it goes.
    pub to: Destination,
}

const fn part(name: &'static str) -> Part {
    Part {
        name,
        folder: None,
        regions: &[],
        holds: &[],
        source: None,
        given: None,
    }
}

const fn needed(system: System, parts: &'static [Part]) -> Console {
    Console {
        system,
        is_needed: true,
        parts,
    }
}

const fn better(console: Console) -> Console {
    Console {
        is_needed: false,
        ..console
    }
}

pub(crate) const PLAYSTATION: Console = needed(System::PlayStation, &[part("playstation")]);

pub(crate) const PLAYSTATION_2: Console = needed(
    System::PlayStation2,
    &[Part {
        folder: Some("pcsx2/bios"),
        source: Some(Source::Newest(Releases {
            repository: "TamaribaEmu/OpenPS2BIOS",
            file: ("OpenPS2BIOS-", ".bin"),
        })),
        ..part("playstation-2")
    }],
);

/// What the free one for the PlayStation 2 is called there. It gives way to any other.
const STAND_IN: &str = "OpenPS2BIOS.bin";

pub(crate) const PLAYSTATION_3: Console = needed(
    System::PlayStation3,
    &[Part {
        holds: &[b"SCEUF"],
        // Version 4.93, which Sony offers to anyone. Its certificate is not one that is trusted.
        source: Some(Source::Fixed {
            url: "http://dus01.ps3.update.playstation.net/update/ps3/image/us/\
                  2026_0318_a2b60b6ac1d2e49e230144345616927c/PS3UPDAT.PUP",
            sha256: "158471fd834f8ea8036136b6aab43cd86c7ba73d79ca30e0af3c0fe0001cf365",
            size: 206_197_916,
            inside: None,
        }),
        given: Some(Given {
            arguments: &["--headless", "--installfw"],
            has: "config/rpcs3/dev_flash/vsh/module/vsh.self",
        }),
        ..part("playstation-3")
    }],
);

pub(crate) const XBOX: Console = needed(
    System::Xbox,
    &[
        part("xbox-boot"),
        part("xbox-flash"),
        Part {
            holds: &[b"QFI\xfb"],
            // An empty disk, by the makers of xemu.
            source: Some(Source::Fixed {
                url: "https://github.com/xemu-project/xemu-hdd-image/releases/download/1.0/\
                      xbox_hdd.qcow2.zip",
                sha256: "d9f5a4c1224ff24cf9066067bda70cc8b9c874ea22b9c542eb2edbfc4621bb39",
                size: 68_552,
                inside: Some("xbox_hdd.qcow2"),
            }),
            ..part("xbox-disk")
        },
    ],
);

/// Where games run that were made for European televisions, as the names of files say it.
const EUROPE: &[&str] = &[
    "Europe",
    "Australia",
    "France",
    "Germany",
    "Italy",
    "Spain",
    "Sweden",
];

/// Cores take the one for the region of the disc, and none in place of it.
const SEGA_CD: Part = Part {
    regions: &[
        ("bios_CD_U.bin", &["USA"]),
        ("bios_CD_E.bin", EUROPE),
        ("bios_CD_J.bin", &["Japan"]),
    ],
    ..part("sega-cd")
};
const SATURN: Part = Part {
    regions: &[
        ("mpr-17933.bin", &["USA"]),
        ("mpr-17933.bin", EUROPE),
        ("sega_101.bin", &["Japan"]),
    ],
    ..part("saturn")
};

/// What the cores need that come with Hub. Those of the other consoles do as well without.
pub(crate) const OF_CORES: &[Console] = &[
    needed(System::ColecoVision, &[part("colecovision")]),
    needed(
        System::Intellivision,
        &[part("intellivision-exec"), part("intellivision-grom")],
    ),
    needed(System::FamicomDisk, &[part("famicom-disk")]),
    needed(System::SegaCd, &[SEGA_CD]),
    needed(System::Saturn, &[SATURN]),
    better(needed(System::Dreamcast, &[part("dreamcast")])),
    needed(System::PcEngineCd, &[part("pc-engine-cd")]),
    needed(
        System::NeoGeo,
        &[Part {
            holds: &[b"000-lo.lo", b"sfix.sfix", b"sm1.sm1"],
            ..part("neo-geo")
        }],
    ),
    needed(System::ThreeDo, &[part("3do")]),
    better(PLAYSTATION),
    PLAYSTATION_2,
];

/// A line of `known.txt`.
#[derive(Clone, Copy, Debug)]
struct Row {
    size: Option<u64>,
    sha1: Option<&'static str>,
    place: &'static str,
}

impl Part {
    fn rows(&self) -> impl Iterator<Item = Row> + use<> {
        let name = self.name;
        let lines = KNOWN.lines().filter(|line| !line.starts_with('#'));
        lines.filter_map(move |line| {
            let mut words = line.splitn(4, ' ');
            if words.next()? != name {
                return None;
            }
            Some(Row {
                size: words.next()?.parse().ok(),
                sha1: words.next().filter(|sha1| *sha1 != "-"),
                place: words.next()?,
            })
        })
    }

    /// The places of those for games from this `region`, which can be several. There are none if
    /// any does, or if nobody knows.
    fn places_for(&self, region: Option<&str>) -> Vec<&'static str> {
        let from: Vec<_> = region.into_iter().flat_map(|all| all.split(", ")).collect();
        let is_known = |one: &&str| {
            self.regions
                .iter()
                .any(|(_, regions)| regions.contains(one))
        };
        if !from.iter().all(is_known) {
            return Vec::new();
        }
        let regions = self.regions.iter();
        let regions = regions.filter(|(_, regions)| from.iter().any(|one| regions.contains(one)));
        regions.map(|(place, _)| *place).collect()
    }

    /// The files in its folder that can be one.
    fn in_folder(&self, bios: &Path) -> Vec<PathBuf> {
        let folder = self.folder.map(|folder| bios.join(folder));
        let files = folder.and_then(|folder| fs::read_dir(folder).ok());
        let files = files.into_iter().flatten().flatten();
        let files = files.map(|file| file.path());
        files
            .filter(|file| self.rows().any(|row| row.is_as_large_as(file)))
            .collect()
    }
}

impl Row {
    /// Whether the file at `path` has its size, or is there with something in it if that can be
    /// any.
    fn is_as_large_as(&self, path: &Path) -> bool {
        let file = path.metadata().ok().filter(fs::Metadata::is_file);
        let size = file.map(|file| file.len());
        size.is_some_and(|size| self.size.map_or(size > 0, |own| own == size))
    }
}

/// A file that was come across.
struct Candidate<'a> {
    path: &'a Path,
    size: u64,
    /// Its SHA-1 checksum, once somebody asked.
    sha1: OnceCell<Option<String>>,
}

impl Candidate<'_> {
    /// Whether it is what is in `row` of `part`: by its checksum, or else by its name.
    fn is(&self, part: &Part, row: &Row) -> bool {
        let is_named = || {
            let name = Path::new(row.place).file_name();
            let names = name.zip(self.path.file_name());
            names.is_some_and(|(name, own)| own.eq_ignore_ascii_case(name))
        };
        match row.size {
            Some(size) if size != self.size => false,
            Some(_) => {
                let own = || self.sha1.get_or_init(|| checksum::sha1(self.path).ok());
                is_named() || row.sha1.is_some_and(|sha1| own().as_deref() == Some(sha1))
            }
            None => is_named() && self.holds(part.holds),
        }
    }

    fn holds(&self, all: &[&[u8]]) -> bool {
        let mut start = Vec::new();
        let file = File::open(self.path);
        let read = file.and_then(|file| file.take(LOOKED_AT).read_to_end(&mut start));
        let has = |what: &&[u8]| start.windows(what.len()).any(|there| there == *what);
        read.is_ok() && all.iter().all(has)
    }
}

/// What an emulator needs of BIOS files, and where these are.
#[derive(Clone)]
pub struct Needs {
    consoles: Vec<Console>,
    /// The folder for BIOS files.
    bios: PathBuf,
    /// That of the emulator.
    own: PathBuf,
}

impl Needs {
    pub(crate) fn new(consoles: &'static [Console], bios: &Path, own: PathBuf) -> Self {
        Self {
            consoles: consoles.into(),
            bios: bios.into(),
            own,
        }
    }

    /// Only what is for these `systems`.
    pub fn only_for(mut self, systems: &[System]) -> Self {
        self.consoles
            .retain(|console| systems.contains(&console.system));
        self
    }

    /// What does not start of games for these consoles, each from a region if that is known, as
    /// something is not there.
    pub fn lacking<'a>(
        &self,
        games: impl IntoIterator<Item = (System, Option<&'a str>)>,
    ) -> Vec<Lack> {
        let lacks = games.into_iter().filter_map(|(system, region)| {
            let mut consoles = self.consoles.iter();
            let console = consoles.find(|console| console.system == system && console.is_needed)?;
            if console.parts.iter().any(|part| !self.has(part)) {
                return Some(Lack::new(system, None));
            }
            let mut parts = console.parts.iter();
            let lacks = parts.any(|part| !self.has_for(part, region));
            lacks.then(|| Lack::new(system, region))
        });
        let mut lacks: Vec<_> = lacks.collect();
        lacks.sort_by(|a, b| {
            let by = |lack: &Lack| (lack.system.label(), lack.region.clone());
            by(a).cmp(&by(b))
        });
        lacks.dedup();
        lacks
    }

    fn parts(&self) -> impl Iterator<Item = &'static Part> {
        self.consoles.iter().flat_map(|console| console.parts)
    }

    fn has(&self, part: &Part) -> bool {
        if let Some(given) = part.given {
            return self.own.join(given.has).is_file();
        }
        let is_there = |row: Row| row.is_as_large_as(&self.bios.join(row.place));
        part.rows().any(is_there) || !part.in_folder(&self.bios).is_empty()
    }

    /// Whether there is one for games from this `region`.
    fn has_for(&self, part: &Part, region: Option<&str>) -> bool {
        let places = part.places_for(region);
        let mut rows = part.rows().filter(|row| places.contains(&row.place));
        places.is_empty() || rows.any(|row| row.is_as_large_as(&self.bios.join(row.place)))
    }

    /// Whether there is one of the user's in the folder that it takes any from.
    fn has_original(&self, part: &Part) -> bool {
        let files = part.in_folder(&self.bios);
        files.iter().any(|file| !file.ends_with(STAND_IN))
    }

    /// Looks in `folders`, and in the one for BIOS files, for what is not there yet. This can
    /// take a while.
    pub fn find(&self, folders: &[PathBuf], is_cancelled: &dyn Fn() -> bool) -> Vec<Found> {
        let mut wanted = Vec::new();
        for part in self.parts() {
            // One is enough for these.
            if match (part.given, part.folder) {
                (Some(_), _) => self.has(part),
                (None, Some(_)) => self.has_original(part),
                (None, None) => false,
            } {
                continue;
            }
            for row in part.rows() {
                if part.given.is_some() || !row.is_as_large_as(&self.bios.join(row.place)) {
                    wanted.push((part, row, None));
                }
            }
        }
        for folder in folders.iter().chain([&self.bios]) {
            if wanted.is_empty() || is_cancelled() {
                break;
            }
            visit(folder, DEEPEST, is_cancelled, &mut |path, size| {
                let sha1 = OnceCell::new();
                let candidate = Candidate { path, size, sha1 };
                for (part, row, found) in &mut wanted {
                    if found.is_none() && candidate.is(part, row) {
                        *found = Some(path.to_path_buf());
                    }
                }
            });
        }
        let mut all: Vec<Found> = Vec::new();
        let mut last = None;
        for (part, row, found) in wanted {
            let Some(file) = found else { continue };
            // The best comes first.
            let is_enough = part.given.is_some() || part.folder.is_some();
            if is_enough && last == Some(part.name) {
                continue;
            }
            last = Some(part.name);
            let to = match part.given {
                Some(given) => Destination::Emulator(given),
                None => Destination::Path(self.bios.join(row.place)),
            };
            // There can be several rows for a place.
            if !all.iter().any(|other| other.to == to) {
                all.push(Found { file, to });
            }
        }
        all
    }

    /// What can be downloaded of what is not there, or may be there in an older version.
    pub fn downloads(&self) -> Vec<(Source, Destination)> {
        let parts = self.parts().filter_map(|part| {
            let source = part.source?;
            let is_wanted = match source {
                Source::Newest(_) => !self.has_original(part),
                Source::Fixed { .. } => !self.has(part),
            };
            let to = match (part.given, part.folder) {
                (Some(given), _) => Destination::Emulator(given),
                (None, Some(folder)) => Destination::Path(self.bios.join(folder).join(STAND_IN)),
                (None, None) => Destination::Path(self.bios.join(part.rows().next()?.place)),
            };
            is_wanted.then_some((source, to))
        });
        parts.collect()
    }

    /// Has what Hub downloaded give way to what the user has. Emulators would take either.
    pub fn prefer_originals(&self) {
        for part in self.parts() {
            let Some(folder) = part.folder.filter(|_| self.has_original(part)) else {
                continue;
            };
            match fs::remove_file(self.bios.join(folder).join(STAND_IN)) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    tracing::warn!(%error, "cannot remove a BIOS file that is not needed");
                }
                _ => {}
            }
        }
    }
}

impl Source {
    /// What to download if it is always the same.
    pub fn fixed(self) -> Option<Download> {
        let Source::Fixed {
            url, sha256, size, ..
        } = self
        else {
            return None;
        };
        Some(Download {
            version: String::new(),
            url: url.into(),
            sha256: sha256.into(),
            size,
        })
    }
}

/// Has `look` see each file in `folder` that can be a BIOS file, with its size, and those in the
/// folders in it.
fn visit(
    folder: &Path,
    deepest: usize,
    is_cancelled: &dyn Fn() -> bool,
    look: &mut dyn FnMut(&Path, u64),
) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    // The same is found each time.
    paths.sort();
    for path in paths {
        if is_cancelled() {
            return;
        }
        let extension = path.extension().and_then(|extension| extension.to_str());
        let mut extensions = EXTENSIONS.iter();
        let can_be = extension
            .is_some_and(|own| extensions.any(|extension| own.eq_ignore_ascii_case(extension)));
        // Links are followed: collections are often elsewhere.
        match path.metadata() {
            Ok(there) if there.is_dir() && deepest > 0 => {
                visit(&path, deepest - 1, is_cancelled, look);
            }
            Ok(there) if there.is_file() && can_be => look(&path, there.len()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
