//! Scanning music directories.
//!
//! Metadata comes from the file's tags — ID3, Vorbis comments or MP4 atoms,
//! read by `lofty` — and, for an untagged file, from the `Artist/Album/NN
//! Title` layout music libraries conventionally use. Covers are the image files
//! kept beside the tracks; one embedded in a track is not extracted. The folder
//! of an album or an artist says what there is to say about that, and the files
//! beside a playlist about it.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use hub_core::{Group, ItemDetails, LibraryItem, Metadata, Playlist};
use hub_traits::FileSystem;
use lofty::config::ParseOptions;
use lofty::file::{FileType, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag};

use crate::about::{About, Folder, agree, beside};
use crate::art::named;
use crate::names::leading_number;
use crate::walk::{extension, file_name, stem, walk};

const EXTENSIONS: [&str; 12] = [
    "mp3", "flac", "ogg", "oga", "opus", "m4a", "aac", "wav", "aiff", "aif", "ape", "wv",
];

const PLAYLISTS: [&str; 2] = ["m3u", "m3u8"];

/// Scans `roots` for music, and for lists of what was found. What files say about artists,
/// albums and those lists goes to `about`.
pub fn scan(
    fs: &dyn FileSystem,
    roots: &[PathBuf],
    about: &mut About,
) -> (Vec<LibraryItem>, Vec<Playlist>) {
    let mut folders = Vec::new();
    let (mut artists, mut albums) = (HashMap::new(), HashMap::new());
    let mut items = Vec::new();
    let mut lists = Vec::new();
    for root in roots {
        walk(fs, root, &|_| true, &mut |dir, files| {
            // An image in the root is not any one album's cover.
            let cover = (dir != root)
                .then(|| named(files, &["cover", "folder", "front", "album"]))
                .flatten();
            let art = Metadata {
                cover,
                ..Metadata::default()
            };
            let tracks = files
                .iter()
                .filter(|path| EXTENSIONS.contains(&extension(path).as_str()));
            for path in tracks {
                let track = track(fs, path, root).with(&art);
                let (artist, album) = groups_of(&track);
                // Down from the folder with the track.
                let above = dir.ancestors().take_while(|above| *above != root);
                for (depth, above) in above.enumerate() {
                    // An album is in one folder, or in one for each disc.
                    let has_album = depth == 0 || (depth == 1 && is_disc(&file_name(dir)));
                    agree(&mut artists, above, artist.clone());
                    agree(&mut albums, above, album.clone().filter(|_| has_album));
                }
                items.push(track);
            }
            if dir != root {
                folders.extend(Folder::read(fs, dir, files));
            }
            let playlists = files
                .iter()
                .filter(|path| PLAYLISTS.contains(&extension(path).as_str()));
            lists.extend(playlists.map(|file| (file.clone(), beside(fs, file, files))));
        });
    }
    for folder in folders {
        let of = |groups: &HashMap<_, Option<Group>>| groups.get(&folder.dir).cloned().flatten();
        if let Some(group) = of(&albums).or_else(|| of(&artists)) {
            about.add(group, &folder.said);
        }
    }
    // Two roots can have the same.
    let mut seen = HashSet::new();
    lists.retain(|(file, _)| seen.insert(file.clone()));
    let tracks: HashMap<_, _> = items.iter().map(|item| (&*item.source, item)).collect();
    let lists = lists.into_iter();
    let playlists = lists.filter_map(|(file, said)| {
        let playlist = playlist(fs, file, &tracks)?;
        about.add(playlist.group(), &said);
        Some(playlist)
    });
    let playlists = playlists.collect();
    (items, playlists)
}

/// The artist that `track` is filed under, and its album.
fn groups_of(track: &LibraryItem) -> (Option<Group>, Option<Group>) {
    let ItemDetails::Music {
        artist,
        album_artist,
        album,
        ..
    } = &track.details
    else {
        return (None, None);
    };
    let artist = album_artist.as_ref().or(artist.as_ref()).cloned();
    let album = album.clone().map(|album| Group::Album {
        artist: artist.clone(),
        album,
    });
    (artist.map(Group::Artist), album)
}

/// Whether a folder with this name has one disc of an album, as `CD1` or `Disc 2`.
fn is_disc(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let number = ["cd", "disc", "disk"]
        .iter()
        .find_map(|disc| name.strip_prefix(disc));
    number.is_some_and(|number| number.trim_start().parse::<u32>().is_ok())
}

/// The playlist in `file`, with those of the `known` tracks that are in it. None if there are
/// none, or if it is only one album, which is there without it: programs that copy a CD write
/// such files.
fn playlist(
    fs: &dyn FileSystem,
    file: PathBuf,
    known: &HashMap<&Path, &LibraryItem>,
) -> Option<Playlist> {
    let bytes = read(fs, &file)
        .inspect_err(
            |error| tracing::warn!(path = %file.display(), error, "cannot read a playlist"),
        )
        .ok()?;
    // Before there was UTF-8, it was mostly this.
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|error| error.into_bytes().into_iter().map(char::from).collect());
    let folder = file.parent().unwrap_or(Path::new(""));
    let lines = text.trim_start_matches('\u{feff}').lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    let found = lines.filter_map(|line| {
        let track = |line: &str| known.get(&*plain(&folder.join(line))).copied();
        // From Windows, perhaps.
        track(line).or_else(|| track(&line.replace('\\', "/")))
    });
    let mut seen = HashSet::new();
    let found: Vec<_> = found.filter(|track| seen.insert(track.id)).collect();
    let album = |track: &LibraryItem| match &track.details {
        ItemDetails::Music { album, .. } => album.clone(),
        _ => None,
    };
    let first = album(found.first()?);
    if first.is_some() && found.iter().all(|track| album(track) == first) {
        return None;
    }
    Some(Playlist {
        name: stem(&file),
        tracks: found.into_iter().map(LibraryItem::kept).collect(),
        file,
    })
}

fn read(fs: &dyn FileSystem, path: &Path) -> Result<Vec<u8>, String> {
    let mut file = fs.open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// `path` without going up and down in it.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            part => plain.push(part),
        }
    }
    plain
}

fn track(fs: &dyn FileSystem, path: &Path, root: &Path) -> LibraryItem {
    let tags = read_tags(fs, path).unwrap_or_else(|error| {
        tracing::warn!(path = %path.display(), error, "cannot read audio tags");
        Tags::default()
    });
    let name = stem(path);
    let (number, title) = match leading_number(&name) {
        Some((number, title)) => (Some(number), title),
        None => (None, name.as_str()),
    };
    let mut details = ItemDetails::Music {
        artist: tags.artist,
        album_artist: tags.album_artist,
        album: tags.album,
        disc: tags.disc,
        track: tags.track.or(number),
    };
    // Only for a file its tags do not place at all: guessing the album of a
    // file that names its artist would mislabel loose tracks.
    if let ItemDetails::Music {
        artist: artist @ None,
        album_artist: None,
        album: album @ None,
        ..
    } = &mut details
    {
        (*artist, *album) = folders(path, root);
    }
    let title = tags.title.unwrap_or_else(|| title.into());
    LibraryItem::new(title, path, tags.year, details).with(&Metadata {
        genre: tags.genre,
        ..Metadata::default()
    })
}

/// The artist and album of a file laid out as `root/…/Artist/Album/file`, or
/// just the artist for `root/Artist/file`.
fn folders(path: &Path, root: &Path) -> (Option<String>, Option<String>) {
    let mut above = path
        .ancestors()
        .skip(1)
        .take_while(|dir| *dir != root && dir.starts_with(root))
        .map(file_name);
    match (above.next(), above.next()) {
        (Some(album), Some(artist)) => (Some(artist), Some(album)),
        (artist, _) => (artist, None),
    }
}

/// The tags Hub browses by.
#[derive(Default)]
struct Tags {
    title: Option<String>,
    artist: Option<String>,
    album_artist: Option<String>,
    album: Option<String>,
    disc: Option<u32>,
    track: Option<u32>,
    year: Option<u32>,
    genre: Option<String>,
}

/// Reads the tags of the file at `path`. A file that simply has none gives
/// empty [`Tags`]; an error means the file could not be read or parsed.
fn read_tags(fs: &dyn FileSystem, path: &Path) -> Result<Tags, String> {
    let file = fs.open(path).map_err(|error| error.to_string())?;
    // Cover art and stream properties are the slow part, and unused here.
    let options = ParseOptions::new()
        .read_cover_art(false)
        .read_properties(false);
    let mut probe = Probe::new(file).options(options);
    if let Some(file_type) = FileType::from_path(path) {
        probe = probe.set_file_type(file_type);
    }
    let file = probe.read().map_err(|error| error.to_string())?;
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return Ok(Tags::default());
    };
    let text = |value: Option<&str>| {
        let value = value?.trim();
        (!value.is_empty()).then(|| value.to_string())
    };
    // A zero means "not set" in formats that store the number as binary.
    let number = |value: Option<u32>| value.filter(|&number| number > 0);
    Ok(Tags {
        title: text(tag.title().as_deref()),
        artist: text(tag.artist().as_deref()),
        album_artist: text(tag.get_string(ItemKey::AlbumArtist)),
        album: text(tag.album().as_deref()),
        disc: number(tag.disk()),
        track: number(tag.track()),
        year: year(tag),
        genre: text(tag.genre().as_deref()),
    })
}

fn year(tag: &Tag) -> Option<u32> {
    let date = tag.date().map(|date| u32::from(date.year));
    date.filter(|&year| year > 0)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use lofty::config::WriteOptions;
    use lofty::tag::{TagExt, TagType};

    use super::*;
    use crate::testing::MemoryFs;
    use hub_core::Language;

    /// A minimal silent WAV carrying the given ID3 text fields.
    fn wav(fields: &[(ItemKey, &str)]) -> Vec<u8> {
        let mut bytes = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        bytes.extend(8000_u32.to_le_bytes());
        bytes.extend(8000_u32.to_le_bytes());
        bytes.extend(b"\x01\0\x08\0data\x08\0\0\0\x80\x80\x80\x80\x80\x80\x80\x80");
        if fields.is_empty() {
            return bytes;
        }
        let mut tag = Tag::new(TagType::Id3v2);
        for (key, value) in fields {
            assert!(tag.insert_text(*key, (*value).into()));
        }
        let mut file = Cursor::new(bytes);
        tag.save_to(&mut file, WriteOptions::default()).unwrap();
        file.into_inner()
    }

    #[test]
    fn tags_are_read() {
        let bytes = wav(&[
            (ItemKey::TrackTitle, "One More Time"),
            (ItemKey::TrackArtist, "Daft Punk feat. Romanthony"),
            (ItemKey::AlbumArtist, "Daft Punk"),
            (ItemKey::AlbumTitle, "Discovery"),
            (ItemKey::TrackNumber, "1"),
            (ItemKey::RecordingDate, "2001-03-12"),
        ]);
        let fs = MemoryFs::new([("/m/x/y/z.wav", bytes)]);
        let item = &scan(&fs, &["/m".into()], &mut About::default()).0[0];
        assert_eq!(item.title, "One More Time");
        assert_eq!(item.metadata.year, Some(2001));
        assert_eq!(
            item.details,
            ItemDetails::Music {
                artist: Some("Daft Punk feat. Romanthony".into()),
                album_artist: Some("Daft Punk".into()),
                album: Some("Discovery".into()),
                disc: None,
                track: Some(1),
            }
        );
    }

    #[test]
    fn untagged_and_broken_files_use_the_folder_layout() {
        let fs = MemoryFs::new([
            ("/m/Queen/Jazz/03 - Bicycle Race.wav", wav(&[])),
            ("/m/Queen/loose.mp3", b"not audio".to_vec()),
            ("/m/top.flac", Vec::new()),
            ("/m/Queen/Jazz/Cover.jpg", Vec::new()),
            ("/m/cover.jpg", Vec::new()),
        ]);
        let items = scan(&fs, &["/m".into()], &mut About::default()).0;
        let describe =
            |i: &LibraryItem| format!("{} | {}", i.title, i.subtitle(Language::English.texts()));
        assert_eq!(
            items.iter().map(describe).collect::<Vec<_>>(),
            ["top | ", "loose | Queen", "Bicycle Race | Queen · Jazz"]
        );
        let covers: Vec<_> = items.iter().map(|i| i.metadata.cover.clone()).collect();
        assert_eq!(covers, [None, None, Some("/m/Queen/Jazz/Cover.jpg".into())]);
        assert!(matches!(
            items[2].details,
            ItemDetails::Music { track: Some(3), .. }
        ));
    }

    #[test]
    fn a_tagged_artist_is_not_given_a_guessed_album() {
        let bytes = wav(&[(ItemKey::TrackArtist, "Björk")]);
        let fs = MemoryFs::new([("/m/Downloads/2024/a.wav", bytes)]);
        assert_eq!(
            scan(&fs, &["/m".into()], &mut About::default()).0[0]
                .subtitle(Language::English.texts()),
            "Björk"
        );
    }

    #[test]
    fn playlists_name_what_is_there() {
        let list = |lines: &str| lines.as_bytes().to_vec();
        let fs = MemoryFs::new([
            ("/m/A/One/1.wav", wav(&[])),
            ("/m/A/One/2.wav", wav(&[])),
            ("/m/A/One/One.m3u", list("1.wav\n2.wav")),
            ("/m/B/Đêm.wav", wav(&[])),
            (
                "/m/lists/Đêm nay.m3u8",
                list(
                    "\u{feff}#EXTM3U\r\n../B/Đêm.wav\r\n#EXTINF:1,x\r\n/m/A/One/2.wav\r\n\r\n\
                     gone.mp3\r\nhttp://radio/x\r\n..\\A\\One\\1.wav\r\n../A/One/2.wav",
                ),
            ),
            ("/m/lists/old.m3u", b"../B/\xe9.wav\n../B/\xea.wav".to_vec()),
            ("/m/B/\u{ea}.wav", wav(&[])),
            ("/m/lists/nothing.m3u", list("gone.mp3")),
        ]);
        let (_, playlists) = scan(
            &fs,
            &["/m".into(), "/m/lists".into()],
            &mut About::default(),
        );
        let describe = |playlist: &Playlist| {
            let tracks = playlist.tracks.iter().map(|track| track.title.as_str());
            let tracks = tracks.collect::<Vec<_>>().join(", ");
            format!("{}: {tracks}", playlist.name)
        };
        let playlists: Vec<_> = playlists.iter().map(describe).collect();
        assert_eq!(playlists, ["old: \u{ea}", "Đêm nay: Đêm, 2, 1"]);
    }

    #[test]
    fn an_album_can_have_a_folder_for_each_disc() {
        assert!(is_disc("CD1") && is_disc("Disc 2") && !is_disc("Discovery") && !is_disc("CD"));
        let live = wav(&[
            (ItemKey::TrackArtist, "Queen"),
            (ItemKey::AlbumTitle, "Live"),
        ]);
        let fs = MemoryFs::new([
            ("/m/Queen/cover.jpg", Vec::new()),
            ("/m/Queen/Live/cover.jpg", Vec::new()),
            ("/m/Queen/Live/CD1/1.wav", live.clone()),
            ("/m/Queen/Live/Disc 2/1.wav", live),
        ]);
        let mut about = About::default();
        scan(&fs, &["/m".into()], &mut about);
        let covers = about.into_groups().into_iter();
        let covers = covers.map(|(group, said)| (group, said.cover.unwrap()));
        let album = Group::Album {
            artist: Some("Queen".into()),
            album: "Live".into(),
        };
        let expected = [
            (
                Group::Artist("Queen".into()),
                PathBuf::from("/m/Queen/cover.jpg"),
            ),
            (album, "/m/Queen/Live/cover.jpg".into()),
        ];
        assert!(covers.eq(expected));
    }
}
