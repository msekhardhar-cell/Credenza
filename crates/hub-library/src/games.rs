//! Scanning ROM directories.
//!
//! A ROM's console comes from the nearest folder named after one (`snes/`,
//! `Sony - PlayStation/`), or else from an extension only one console uses.
//! Its metadata comes from the folder's EmulationStation `gamelist.xml`, then
//! a RetroArch `.lpl` playlist, then its No-Intro/Redump file name. The file
//! name convention is parsed; the DAT files' checksums are not consulted.
//! Artwork comes from the gamelist, then RetroArch's thumbnail directory. The folder named after
//! a console says what there is to say about that. Games for the PC are only those the user added
//! (ADR-0079).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use hub_core::{Group, ItemDetails, LibraryItem, Metadata, Rating, System, thumbnail_name};
use hub_traits::FileSystem;
use serde::Deserialize;

use crate::about::{About, Folder};
use crate::art::is_image;
use crate::names::{leading_year, split_tags};
use crate::walk::{extension, file_name, stem, walk};
use crate::xml::records;

/// Scans `roots` for ROMs, using and adding to them the games listed by the
/// RetroArch playlists in the `playlists` directories, and artwork from its
/// `thumbnails` directories. What folders say about consoles goes to `about`.
pub fn scan(
    fs: &dyn FileSystem,
    roots: &[PathBuf],
    playlists: &[PathBuf],
    thumbnails: &[PathBuf],
    about: &mut About,
) -> Vec<LibraryItem> {
    let mut listed = read_playlists(fs, playlists);
    let mut items = Vec::new();
    let mut skipped: BTreeMap<PathBuf, usize> = BTreeMap::new();

    for root in roots {
        walk(fs, root, &|_| true, &mut |dir, files| {
            let folder = folder_system(dir, root);
            if let Some(system) = System::from_name(&file_name(dir))
                && let Some(folder) = Folder::read(fs, dir, files)
            {
                about.add(Group::System(system.label().into()), &folder.said);
            }
            let gamelist = read_gamelist(fs, dir, files);
            let parts = disc_parts(fs, dir, files);
            for path in files {
                let extension = extension(path);
                let system = match folder {
                    Some(system) if system.accepts(&extension) => system,
                    _ => match System::from_extension(&extension) {
                        Some(system) => system,
                        None => {
                            if folder.is_none() && !is_companion(path) {
                                *skipped.entry(top_folder(dir, root)).or_default() += 1;
                            }
                            continue;
                        }
                    },
                };
                let listing = listed.remove(path);
                if parts.contains(path) || stem(path).eq_ignore_ascii_case("readme") {
                    continue;
                }
                let entry = gamelist.get(path);
                if entry.is_some_and(|entry| entry.hidden) {
                    continue;
                }
                let listed_as = listing.map(|listing| listing.label);
                let art = find_thumbnails(fs, thumbnails, system, path, listed_as.as_deref());
                let label = entry.and_then(|entry| entry.name.clone()).or(listed_as);
                let mut item = game(path, system, label);
                if let Some(entry) = entry {
                    item = item.with(&entry.metadata);
                }
                items.push(item.with(&art));
            }
        });
    }
    for (folder, files) in skipped {
        tracing::warn!(
            folder = %folder.display(),
            files,
            "skipped files: this folder is not named after a known console"
        );
    }

    // Games only a playlist knows about, from outside the scanned roots.
    for (path, Listing { label, system }) in listed {
        if fs.exists(&archive_path(&path)) {
            let art = find_thumbnails(fs, thumbnails, system, &path, Some(&label));
            items.push(game(&path, system, Some(label)).with(&art));
        } else {
            tracing::debug!(path = %path.display(), "playlist entry has no file");
        }
    }
    items
}

/// The games for the PC that are these `programs`, but for those that are gone.
pub fn for_pc(fs: &dyn FileSystem, programs: &[PathBuf]) -> Vec<LibraryItem> {
    let there = programs.iter().filter(|program| {
        let is_there = fs.exists(program);
        if !is_there {
            tracing::warn!(program = %program.display(), "a game for the PC is gone");
        }
        is_there
    });
    there
        .map(|program| game(program, System::Pc, None))
        .collect()
}

/// The folder directly inside `root` that `dir` is in, or `root` itself.
fn top_folder(dir: &Path, root: &Path) -> PathBuf {
    let below = dir.strip_prefix(root).unwrap_or(Path::new(""));
    below
        .components()
        .next()
        .map_or_else(|| root.into(), |first| root.join(first))
}

/// Whether a file is something expected beside ROMs rather than one: artwork,
/// videos, saves, notes and frontend data.
fn is_companion(path: &Path) -> bool {
    const COMPANIONS: [&str; 20] = [
        "txt", "md", "nfo", "pdf", "xml", "dat", "json", "cfg", "ini", "db", "gif", "webp", "svg",
        "mp4", "mkv", "mp3", "srm", "sav", "state", "bak",
    ];
    is_image(path)
        || file_name(path).starts_with('.')
        || COMPANIONS.contains(&extension(path).as_str())
}

/// Builds an item, named by the file when it has no `label`.
fn game(path: &Path, system: System, label: Option<String>) -> LibraryItem {
    let name = stem(path);
    let (parsed, region) = parse_name(&name);
    let details = ItemDetails::Game {
        system: system.label().into(),
        region,
    };
    // Playlists generated from file names carry the raw name as the label.
    let title = match label {
        Some(label) if label != name => label,
        _ => parsed,
    };
    LibraryItem::new(title, path, None, details)
}

/// The artwork RetroArch has downloaded for a game, which it files under the
/// game's playlist label.
fn find_thumbnails(
    fs: &dyn FileSystem,
    dirs: &[PathBuf],
    system: System,
    path: &Path,
    label: Option<&str>,
) -> Metadata {
    let own = stem(path);
    let names: Vec<_> = label
        .into_iter()
        .chain([own.as_str()])
        .map(thumbnail_name)
        .collect();
    let find = |kind: &str| {
        let folders = dirs.iter().flat_map(|dir| {
            let databases = system.databases().iter();
            databases.map(move |database| dir.join(database).join(kind))
        });
        folders
            .flat_map(|folder| names.iter().map(move |name| folder.join(name)))
            .find(|file| fs.exists(file))
    };
    Metadata {
        cover: find("Named_Boxarts"),
        background: find("Named_Snaps"),
        ..Metadata::default()
    }
}

/// The system named by `dir` or its nearest ancestor, up to and including
/// `root`.
fn folder_system(dir: &Path, root: &Path) -> Option<System> {
    dir.ancestors()
        .take_while(|ancestor| ancestor.starts_with(root))
        .find_map(|ancestor| System::from_name(&file_name(ancestor)))
}

/// Splits a No-Intro/Redump name into a display title and region:
/// `Legend of Zelda, The - A Link to the Past (USA) (Rev 1)` gives `The Legend
/// of Zelda - A Link to the Past` and `USA`.
fn parse_name(name: &str) -> (String, Option<String>) {
    const REGIONS: [&str; 16] = [
        "World",
        "USA",
        "Europe",
        "Japan",
        "Asia",
        "Australia",
        "Brazil",
        "Canada",
        "China",
        "France",
        "Germany",
        "Italy",
        "Korea",
        "Spain",
        "Sweden",
        "Taiwan",
    ];
    let (title, tags) = split_tags(name);
    let region = tags
        .iter()
        .find(|tag| tag.split(", ").all(|part| REGIONS.contains(&part)))
        .map(|tag| (*tag).to_string());

    let (main, subtitle) = match title.split_once(" - ") {
        Some((main, subtitle)) => (main, Some(subtitle)),
        None => (title, None),
    };
    let mut title = match main.rsplit_once(", ") {
        Some((rest, article @ ("The" | "A" | "An"))) => format!("{article} {rest}"),
        _ => main.to_string(),
    };
    if let Some(subtitle) = subtitle {
        title = format!("{title} - {subtitle}");
    }
    // Discs of one game would otherwise be indistinguishable.
    if let Some(disc) = tags.iter().find(|tag| tag.starts_with("Disc ")) {
        title = format!("{title} ({disc})");
    }
    (title, region)
}

/// The files in `dir` that belong to another entry: tracks named by a `.cue`
/// and discs named by an `.m3u`.
fn disc_parts(fs: &dyn FileSystem, dir: &Path, files: &[PathBuf]) -> HashSet<PathBuf> {
    let mut parts = HashSet::new();
    for path in files {
        let extension = extension(path);
        if extension != "cue" && extension != "m3u" {
            continue;
        }
        let Ok(contents) = fs.read(path) else {
            tracing::warn!(path = %path.display(), "cannot read disc index");
            continue;
        };
        for line in String::from_utf8_lossy(&contents).lines() {
            let line = line.trim_start_matches('\u{feff}').trim();
            let name = if extension == "m3u" {
                (!line.is_empty() && !line.starts_with('#')).then_some(line)
            } else {
                // FILE "Game (Track 1).bin" BINARY
                line.strip_prefix("FILE ").and_then(|rest| {
                    match rest.trim_start().strip_prefix('"') {
                        Some(quoted) => quoted.split('"').next(),
                        None => rest.split_whitespace().next(),
                    }
                })
            };
            parts.extend(name.map(|name| dir.join(name)));
        }
    }
    parts
}

/// What an EmulationStation `gamelist.xml` says about one file.
struct GamelistEntry {
    name: Option<String>,
    metadata: Metadata,
    hidden: bool,
}

/// Reads the `gamelist.xml` among `files`, if there is one. Its paths are
/// relative to `dir`.
fn read_gamelist(
    fs: &dyn FileSystem,
    dir: &Path,
    files: &[PathBuf],
) -> HashMap<PathBuf, GamelistEntry> {
    let Some(path) = files.iter().find(|f| file_name(f) == "gamelist.xml") else {
        return HashMap::new();
    };
    let xml = match fs.read(path) {
        Ok(xml) => xml,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "cannot read gamelist");
            return HashMap::new();
        }
    };
    let entries: HashMap<_, _> = records(&xml, &["game"])
        .into_iter()
        .filter_map(|(_, mut record)| {
            let resolve = |path: String| dir.join(path.trim_start_matches("./"));
            let path = resolve(record.remove("path")?);
            // Gamelists routinely name images that were never downloaded.
            let mut image = |key: &str| {
                let image = resolve(record.remove(key)?);
                (is_image(&image) && fs.exists(&image)).then_some(image)
            };
            let (cover, background) = (image("image"), image("fanart"));
            let entry = GamelistEntry {
                name: record.remove("name"),
                metadata: Metadata {
                    year: record.get("releasedate").and_then(|d| leading_year(d)),
                    genre: record.remove("genre"),
                    description: record.remove("desc"),
                    // From 0 to 1.
                    rating: record
                        .get("rating")
                        .and_then(|rating| Rating::new(rating.parse().ok()?, 1.0, None, None)),
                    cover,
                    background,
                    developer: record.remove("developer"),
                    publisher: record.remove("publisher"),
                    // `1-4`, or just `4`.
                    players: record
                        .get("players")
                        .and_then(|players| players.rsplit('-').next()?.trim().parse().ok()),
                    ..Metadata::default()
                },
                hidden: record.get("hidden").is_some_and(|h| h == "true"),
            };
            Some((path, entry))
        })
        .collect();
    if entries.is_empty() {
        tracing::warn!(path = %path.display(), "gamelist has no readable entries");
    }
    entries
}

/// A game as a RetroArch playlist lists it.
struct Listing {
    label: String,
    system: System,
}

/// Reads every `.lpl` in `dirs`, keyed by content path. Entries for a console
/// Hub does not know are left out. Ordered, so the scan is deterministic.
fn read_playlists(fs: &dyn FileSystem, dirs: &[PathBuf]) -> BTreeMap<PathBuf, Listing> {
    /// The fields of the playlist format that matter here.
    #[derive(Deserialize)]
    struct Playlist {
        items: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        path: String,
        #[serde(default)]
        label: String,
        #[serde(default)]
        db_name: String,
    }

    let mut listings = BTreeMap::new();
    for dir in dirs {
        walk(fs, dir, &|_| false, &mut |_, files| {
            for path in files.iter().filter(|f| extension(f) == "lpl") {
                let playlist: Playlist = match fs
                    .read(path)
                    .map_err(|e| e.to_string())
                    .and_then(|json| serde_json::from_slice(&json).map_err(|e| e.to_string()))
                {
                    Ok(playlist) => playlist,
                    Err(error) => {
                        tracing::warn!(path = %path.display(), %error, "skipping playlist");
                        continue;
                    }
                };
                for entry in playlist.items {
                    // The database name is `<System>.lpl`; a playlist such as
                    // the history can mix systems, so it outranks the file name.
                    let database = entry.db_name.trim_end_matches(".lpl");
                    let system =
                        System::from_name(database).or_else(|| System::from_name(&stem(path)));
                    let Some(system) = system else { continue };
                    let content = PathBuf::from(entry.path);
                    let label = if entry.label.is_empty() {
                        stem(&content)
                    } else {
                        entry.label
                    };
                    listings.insert(content, Listing { label, system });
                }
            }
        });
    }
    listings
}

/// The file on disk behind a playlist path. RetroArch writes content inside an
/// archive as `games.zip#game.sfc`.
fn archive_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    [".zip#", ".7z#"]
        .iter()
        .find_map(|marker| {
            let at = text.find(marker)?;
            Some(PathBuf::from(&text[..at + marker.len() - 1]))
        })
        .unwrap_or_else(|| path.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::MemoryFs;
    use hub_core::Language;

    fn scan_all(fs: &MemoryFs) -> Vec<LibraryItem> {
        scan(
            fs,
            &["/roms".into()],
            &["/playlists".into()],
            &["/thumbs".into()],
            &mut About::default(),
        )
    }

    fn summary(fs: &MemoryFs) -> Vec<String> {
        let describe =
            |i: LibraryItem| format!("{} | {}", i.title, i.subtitle(Language::English.texts()));
        scan_all(fs).into_iter().map(describe).collect()
    }

    #[test]
    fn games_for_the_pc_are_those_that_were_added() {
        let fs = MemoryFs::empty_files(&["/games/ninja/ninja", "/games/ninja/setup", "/b/Halo.sh"]);
        let programs = ["/games/ninja/ninja", "/gone", "/b/Halo.sh"].map(PathBuf::from);
        let games = for_pc(&fs, &programs);
        let titles: Vec<_> = games.iter().map(|game| &*game.title).collect();
        assert_eq!(titles, ["ninja", "Halo"]);
        let ItemDetails::Game { system, .. } = &games[0].details else {
            panic!("expected a game");
        };
        assert_eq!(system, "PC");
        assert!(scan(&fs, &["/games".into()], &[], &[], &mut About::default()).is_empty());
    }

    #[test]
    fn system_comes_from_folder_then_extension() {
        let fs = MemoryFs::empty_files(&[
            "/roms/Metroid.nes",
            "/roms/notes.txt",
            "/roms/mystery.zip",
            "/roms/snes/RPG/Chrono Trigger (USA).zip",
            "/roms/snes/cover.png",
            "/roms/genesis/Sonic (World).md",
            "/roms/genesis/README.md",
        ]);
        assert_eq!(
            summary(&fs),
            [
                "Metroid | NES",
                "Sonic | Genesis / Mega Drive · World",
                "Chrono Trigger | Super Nintendo · USA",
            ]
        );
    }

    #[test]
    fn skipped_files_are_reported_by_top_folder() {
        let root = Path::new("/roms");
        assert_eq!(
            top_folder(Path::new("/roms/3ds/rpg"), root),
            root.join("3ds")
        );
        assert_eq!(top_folder(root, root), root);
        assert!(!is_companion(Path::new("/roms/3ds/a.3ds")));
        assert!(is_companion(Path::new("/roms/3ds/a.SRM")));
    }

    #[test]
    fn a_root_can_itself_be_a_system_folder() {
        let fs = MemoryFs::empty_files(&["/x/snes/a.zip"]);
        assert_eq!(
            scan(&fs, &["/x/snes".into()], &[], &[], &mut About::default()).len(),
            1
        );
    }

    #[test]
    fn no_intro_names_are_parsed() {
        for (name, title, region) in [
            (
                "Legend of Zelda, The - A Link to the Past (USA) (Rev 1)",
                "The Legend of Zelda - A Link to the Past",
                Some("USA"),
            ),
            ("Tetris (Japan, USA) (En) [!]", "Tetris", Some("Japan, USA")),
            (
                "Final Fantasy VII (Europe) (Disc 2)",
                "Final Fantasy VII (Disc 2)",
                Some("Europe"),
            ),
            ("Homebrew (Beta)", "Homebrew", None),
        ] {
            let expected = (title.to_string(), region.map(Into::into));
            assert_eq!(parse_name(name), expected);
        }
    }

    #[test]
    fn multi_file_discs_appear_once() {
        let fs = MemoryFs::new([
            ("/roms/psx/A.cue", "FILE \"A (Track 1).bin\" BINARY\r\n"),
            ("/roms/psx/A (Track 1).bin", ""),
            (
                "/roms/psx/B.m3u",
                "#comment\nB (Disc 1).chd\nB (Disc 2).chd\n",
            ),
            ("/roms/psx/B (Disc 1).chd", ""),
            ("/roms/psx/B (Disc 2).chd", ""),
            ("/roms/psx/Lone.bin", ""),
        ]);
        assert_eq!(
            summary(&fs),
            ["A | PlayStation", "B | PlayStation", "Lone | PlayStation"]
        );
    }

    #[test]
    fn gamelist_outranks_playlist_outranks_file_name() {
        let gamelist = "<?xml version=\"1.0\"?><gameList>
            <game><path>./a.sfc</path><name>From gamelist</name>
              <releasedate>19950311T000000</releasedate></game>
            <game><path>./secret.sfc</path><hidden>true</hidden></game></gameList>";
        let playlist = r#"{"version": "1.5", "items": [
            {"path": "/roms/snes/a.sfc", "label": "From playlist", "db_name": ""},
            {"path": "/roms/snes/b.sfc", "label": "From playlist", "db_name": ""},
            {"path": "/else/c.zip#c.gba", "label": "Elsewhere",
             "db_name": "Nintendo - Game Boy Advance.lpl"},
            {"path": "/else/gone.sfc", "label": "Gone", "db_name": ""}]}"#;
        let fs = MemoryFs::new([
            ("/roms/snes/gamelist.xml", gamelist),
            ("/roms/snes/a.sfc", ""),
            ("/roms/snes/b.sfc", ""),
            ("/roms/snes/c.sfc", ""),
            ("/roms/snes/secret.sfc", ""),
            ("/else/c.zip", ""),
            (
                "/playlists/Nintendo - Super Nintendo Entertainment System.lpl",
                playlist,
            ),
        ]);
        assert_eq!(
            summary(&fs),
            [
                "From gamelist | Super Nintendo",
                "From playlist | Super Nintendo",
                "c | Super Nintendo",
                "Elsewhere | Game Boy Advance",
            ]
        );
        assert_eq!(scan_all(&fs)[0].metadata.year, Some(1995));
    }

    #[test]
    fn artwork_comes_from_the_gamelist_then_retroarch() {
        let gamelist = "<gameList>
            <game><path>./a.sfc</path><image>./media/a.png</image><desc>Text</desc>
              <genre>RPG</genre><rating>0.85</rating><developer>Square</developer><players>1-2</players></game>
            <game><path>./b.sfc</path><image>./media/missing.png</image></game></gameList>";
        let boxarts = "/thumbs/Nintendo - Super Nintendo Entertainment System/Named_Boxarts";
        let snaps = "/thumbs/Nintendo - Super Nintendo Entertainment System/Named_Snaps";
        let fs = MemoryFs::new([
            ("/roms/snes/gamelist.xml".to_string(), gamelist),
            ("/roms/snes/a.sfc".into(), ""),
            ("/roms/snes/b.sfc".into(), ""),
            ("/roms/snes/media/a.png".into(), ""),
            (format!("{boxarts}/a.png"), ""),
            (format!("{boxarts}/b.png"), ""),
            (format!("{snaps}/a.png"), ""),
        ]);
        let items = scan_all(&fs);
        let (a, b) = (&items[0].metadata, &items[1].metadata);
        assert_eq!(a.cover, Some("/roms/snes/media/a.png".into()));
        assert_eq!(a.background, Some(format!("{snaps}/a.png").into()));
        assert_eq!(a.description.as_deref(), Some("Text"));
        assert_eq!(a.genre.as_deref(), Some("RPG"));
        assert_eq!(a.developer.as_deref(), Some("Square"));
        assert_eq!(a.players, Some(2));
        assert_eq!(a.rating, Rating::new(8.5, 10.0, None, None));
        assert_eq!(b.cover, Some(format!("{boxarts}/b.png").into()));
    }

    #[test]
    fn broken_metadata_falls_back_to_the_file_name() {
        let fs = MemoryFs::new([
            ("/roms/snes/gamelist.xml", "<gameList><game><path>./a"),
            ("/roms/snes/a.sfc", ""),
            ("/playlists/x.lpl", "{ not json"),
        ]);
        assert_eq!(summary(&fs), ["a | Super Nintendo"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_path_is_kept_exactly() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let path = Path::new("/roms/snes").join(OsStr::from_bytes(b"caf\xe9.sfc"));
        let fs = MemoryFs::new([(path.clone(), "")]);
        assert_eq!(scan_all(&fs)[0].source, path);
    }
}
