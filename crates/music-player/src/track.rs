//! What there is to play: a file, and what is known about it.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use serde::{Deserialize, Serialize};

use crate::lyrics::Lyrics;

/// How the names of music files end. The same as Hub scans.
const EXTENSIONS: [&str; 12] = [
    "mp3", "flac", "ogg", "oga", "opus", "m4a", "aac", "wav", "aiff", "aif", "ape", "wv",
];
/// How the names of files with lyrics end.
const LYRICS: &str = "lrc";
/// The largest file that is read for lyrics. Beyond that it has none.
const MOST_LYRICS: u64 = 1 << 20;
/// Lists with a file on each line.
const PLAYLISTS: [&str; 2] = ["m3u", "m3u8"];
/// What the picture of an album beside its tracks is called.
const COVERS: [&str; 4] = ["cover", "folder", "front", "album"];
const PICTURES: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

/// A track. Without a title, the file is asked for the texts.
#[derive(Clone, PartialEq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case", default)]
pub struct Track {
    pub path: PathBuf,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub artist: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub album: String,
    /// A picture to show in place of the one in the file or beside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<PathBuf>,
    /// How loud it is, in percent of the others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<u32>,
    /// Whether it is left out when shuffling.
    #[serde(skip_serializing_if = "is_false")]
    pub unshuffled: bool,
    /// Whether it goes on where it was left, as for a long recording.
    #[serde(skip_serializing_if = "is_false")]
    pub resume: bool,
    /// Whether the next one follows without a gap, and what ReplayGain it goes by, where that
    /// is not up to the settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gapless: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_gain: Option<ReplayGain>,
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde passes it so")]
fn is_false(value: &bool) -> bool {
    !value
}

/// Which loudness that the files name is evened out.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum ReplayGain {
    Off,
    /// That of each track.
    Track,
    /// That of the album, so its quiet tracks stay quiet.
    #[default]
    Album,
}

impl ReplayGain {
    pub const ALL: [Self; 3] = [Self::Off, Self::Track, Self::Album];
}

impl From<hub_pipe::music::ReplayGain> for ReplayGain {
    fn from(gain: hub_pipe::music::ReplayGain) -> Self {
        match gain {
            hub_pipe::music::ReplayGain::Off => Self::Off,
            hub_pipe::music::ReplayGain::Track => Self::Track,
            hub_pipe::music::ReplayGain::Album => Self::Album,
        }
    }
}

impl From<hub_pipe::music::Track> for Track {
    fn from(track: hub_pipe::music::Track) -> Self {
        // All of it by name, so that nothing new is forgotten.
        let hub_pipe::music::Track {
            path,
            title,
            artist,
            album,
            cover,
            volume,
            unshuffled,
            resume,
            gapless,
            replay_gain,
        } = track;
        Self {
            path,
            title,
            artist,
            album,
            cover,
            volume: volume.map(Into::into),
            unshuffled,
            resume,
            gapless,
            replay_gain: replay_gain.map(Into::into),
        }
    }
}

impl Track {
    pub fn of(path: PathBuf) -> Self {
        Self {
            path,
            ..Self::default()
        }
    }

    /// What to call it: its title, or else the name of its file.
    pub fn name(&self) -> String {
        if self.title.is_empty() {
            let name = self.path.file_stem().unwrap_or(self.path.as_os_str());
            return name.to_string_lossy().into_owned();
        }
        self.title.clone()
    }

    /// Whether nothing is known but where it is.
    pub fn is_unknown(&self) -> bool {
        self.title.is_empty()
    }

    /// How long it is, if the file says so.
    pub fn length(&self) -> Option<Duration> {
        let options = ParseOptions::new().read_cover_art(false).read_tags(false);
        let file = Probe::open(&self.path).and_then(|probe| probe.options(options).read());
        let length = file.ok()?.properties().duration();
        (!length.is_zero()).then_some(length)
    }

    /// Fills in from the tags what is not known.
    pub fn read_tags(&mut self) {
        let options = ParseOptions::new()
            .read_cover_art(false)
            .read_properties(false);
        let probe = Probe::open(&self.path).and_then(|probe| probe.options(options).read());
        let file = match probe {
            Ok(file) => file,
            Err(error) => {
                tracing::debug!(path = %self.path.display(), %error, "no tags");
                return;
            }
        };
        let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
            return;
        };
        let fill = |text: &mut String, found: Option<std::borrow::Cow<'_, str>>| {
            if text.is_empty() {
                *text = found.unwrap_or_default().trim().to_string();
            }
        };
        fill(&mut self.title, tag.title());
        fill(&mut self.artist, tag.artist());
        fill(&mut self.album, tag.album());
    }

    /// The file with its picture, if that is not in the track itself.
    pub fn picture_file(&self) -> Option<PathBuf> {
        let named = self.cover.clone().filter(|path| path.is_file());
        named.or_else(|| beside(&self.path))
    }

    /// The bytes of its picture: the one that was named, one beside it, or one in it.
    pub fn picture(&self) -> Option<Vec<u8>> {
        let named = self.cover.iter().cloned();
        for path in named.chain(beside(&self.path)) {
            match std::fs::read(&path) {
                Ok(bytes) => return Some(bytes),
                Err(error) => tracing::debug!(path = %path.display(), %error, "no picture"),
            }
        }
        let options = ParseOptions::new().read_properties(false);
        let file = Probe::open(&self.path).ok()?.options(options).read().ok()?;
        let mut pictures = file.tags().iter().flat_map(|tag| tag.pictures());
        let front =
            |picture: &&lofty::picture::Picture| picture.pic_type() == PictureType::CoverFront;
        let first = pictures.clone().next();
        let picture = pictures.find(front).or(first)?;
        Some(picture.data().to_vec())
    }

    /// Its lyrics: those in a file beside it, or in its tags. Of the latter, those with times
    /// are better.
    pub fn lyrics(&self) -> Option<Lyrics> {
        let beside = sung(&self.path).filter(|path| {
            let size = path.metadata().map(|data| data.len());
            size.is_ok_and(|size| size <= MOST_LYRICS)
        });
        let beside = beside.and_then(|path| {
            let bytes = std::fs::read(&path);
            let bytes = bytes.inspect_err(|error| {
                tracing::warn!(path = %path.display(), %error, "cannot read lyrics");
            });
            Lyrics::of_file(&bytes.ok()?)
        });
        beside.or_else(|| {
            let options = ParseOptions::new()
                .read_cover_art(false)
                .read_properties(false);
            let file = Probe::open(&self.path).ok()?.options(options).read().ok()?;
            let texts = file.tags().iter().flat_map(|tag| {
                let keys = [ItemKey::Lyrics, ItemKey::UnsyncLyrics].into_iter();
                keys.flat_map(|key| tag.get_strings(key))
            });
            let mut found: Vec<_> = texts.filter_map(Lyrics::parse).collect();
            found.sort_by_key(|lyrics| !lyrics.is_timed());
            found.into_iter().next()
        })
    }
}

/// The file with the lyrics of `track`, if there is one: called the same, but for its end.
fn sung(track: &Path) -> Option<PathBuf> {
    let usual = track.with_extension(LYRICS);
    if usual.is_file() {
        return Some(usual);
    }
    let files = std::fs::read_dir(track.parent()?).ok()?;
    let mut paths = files.flatten().map(|file| file.path());
    paths.find(|path| path.file_stem() == track.file_stem() && extension(path) == LYRICS)
}

/// The picture in the folder of `track`.
fn beside(track: &Path) -> Option<PathBuf> {
    let files = std::fs::read_dir(track.parent()?).ok()?;
    let names = files.flatten().map(|file| file.path());
    let mut found: Vec<_> = names
        .filter(|path| PICTURES.contains(&&*extension(path)))
        .filter_map(|path| {
            let stem = path.file_stem()?.to_string_lossy().to_lowercase();
            let rank = COVERS.iter().position(|name| *name == stem)?;
            Some((rank, path))
        })
        .collect();
    found.sort();
    found.into_iter().next().map(|(_, path)| path)
}

fn extension(path: &Path) -> String {
    let extension = path.extension().unwrap_or(OsStr::new(""));
    extension.to_string_lossy().to_lowercase()
}

/// The tracks that `path` stands for: a file, a folder with everything in it, or a list.
pub fn tracks_of(path: &Path) -> Result<Vec<Track>> {
    // A path that another folder changes nothing about, as another player may get it.
    let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
    if path.is_dir() {
        let mut tracks = Vec::new();
        walk(&path, &mut tracks);
        return Ok(tracks);
    }
    let kind = extension(&path);
    if PLAYLISTS.contains(&&*kind) {
        return read_playlist(&path);
    }
    if !path.is_file() {
        bail!("there is no file {}", path.display());
    }
    Ok(vec![Track::of(path)])
}

/// Adds the tracks in `dir` and in the folders in it, by name.
fn walk(dir: &Path, tracks: &mut Vec<Track>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(path = %dir.display(), %error, "cannot read a folder");
            return;
        }
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        // Not through links, which could lead in circles.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk(&path, tracks);
        } else if EXTENSIONS.contains(&&*extension(&path)) {
            tracks.push(Track::of(path));
        }
    }
}

fn read_playlist(path: &Path) -> Result<Vec<Track>> {
    let bytes = std::fs::read(path);
    let bytes = bytes.with_context(|| format!("cannot read {}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let folder = path.parent().unwrap_or(Path::new(""));
    let lines = text.trim_start_matches('\u{feff}').lines().map(str::trim);
    let files = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    // Streams are no files.
    let files = files.filter(|line| !line.contains("://"));
    Ok(files.map(|file| Track::of(folder.join(file))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn names(tracks: &[Track]) -> Vec<String> {
        tracks.iter().map(Track::name).collect()
    }

    #[test]
    fn a_folder_stands_for_the_music_in_it() {
        let dir = TempDir::new("folder");
        for file in ["b/2.FLAC", "b/1.mp3", "a.opus", "cover.jpg", "notes.txt"] {
            dir.write(file, "");
        }
        let tracks = tracks_of(dir.path()).unwrap();
        assert_eq!(names(&tracks), ["a", "1", "2"]);
        assert_eq!(beside(&tracks[0].path), Some(dir.path().join("cover.jpg")));
        assert_eq!(beside(&tracks[1].path), None);
        assert!(tracks_of(&dir.path().join("gone.mp3")).is_err());
    }

    #[test]
    fn lists_name_files() {
        let dir = TempDir::new("lists");
        dir.write(
            "a.m3u8",
            "\u{feff}#EXTM3U\n#EXTINF:1,A\nb/1.mp3\r\n\n/c/2.mp3\nhttp://x/y\n",
        );
        let tracks = tracks_of(&dir.path().join("a.m3u8")).unwrap();
        let paths: Vec<_> = tracks.iter().map(|track| &*track.path).collect();
        assert_eq!(paths, [&*dir.path().join("b/1.mp3"), Path::new("/c/2.mp3")]);
    }

    #[test]
    fn a_track_is_kept_as_hub_says_it() {
        let said = hub_pipe::music::Track {
            path: "/m/1.mp3".into(),
            title: "Bí ẩn".into(),
            artist: "A".into(),
            album: "B".into(),
            cover: Some("/c/1.jpg".into()),
            volume: Some(80),
            unshuffled: true,
            resume: true,
            gapless: Some(false),
            replay_gain: Some(hub_pipe::music::ReplayGain::Off),
        };
        let (mut json, track) = (serde_json::to_value(&said).unwrap(), Track::from(said));
        assert_eq!(serde_json::to_value(&track).unwrap(), json);
        assert_eq!(serde_json::from_value::<Track>(json.take()).unwrap(), track);
    }

    #[test]
    fn lyrics_are_beside_a_track_or_in_it() {
        use crate::testing::tone;
        use lofty::config::WriteOptions;
        use lofty::tag::{Tag, TagExt, TagType};

        let dir = TempDir::new("lyrics");
        let track = Track::of(dir.write("1.wav", tone(0, 100)));
        assert_eq!(track.lyrics(), None);
        let mut tag = Tag::new(TagType::Id3v2);
        tag.insert_text(ItemKey::UnsyncLyrics, "[00:01.00]Ở trong".into());
        tag.save_to_path(&track.path, WriteOptions::default())
            .unwrap();
        let found = |track: &Track| {
            let lyrics = track.lyrics().unwrap();
            let lines: Vec<_> = lyrics.lines().map(String::from).collect();
            (lyrics.is_timed(), lines.join("|"))
        };
        assert_eq!(found(&track), (true, "Ở trong".into()));
        dir.write("1.LRC", "bên cạnh");
        assert_eq!(found(&track), (false, "bên cạnh".into()));
        // Nothing in the file is no reason to have none.
        dir.write("1.LRC", "[ti:1]");
        assert_eq!(found(&track), (true, "Ở trong".into()));
    }
}
