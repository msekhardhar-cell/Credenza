//! Background music: which there is to be, and how one gives way to another.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::{Duration, Instant};

use crate::decode::{DecodeError, Decoder, is_playable};
use crate::sound::Sound;

/// How long other music has to be wanted before it is played. Passing through a tab is not
/// to be heard.
const SETTLE: Duration = Duration::from_millis(400);
/// How long music takes to fade in or out.
const FADE: Duration = Duration::from_millis(800);
/// How many seconds of music are handed over at once, and how many parts wait for that.
const PART: f32 = 0.25;
const PARTS: usize = 4;
/// How deep in a folder songs are looked for.
const DEPTH: usize = 8;

/// The music that is wanted, and the one that is playing until that has faded.
pub(crate) struct Music {
    wanted: Option<PathBuf>,
    /// Since when it is.
    since: Instant,
    playing: Option<Playing>,
    /// When [`Music::update`] was called last.
    updated: Instant,
}

struct Playing {
    /// A file, or a folder of them.
    source: PathBuf,
    /// `None` when there turned out to be nothing to play.
    songs: Option<Receiver<Sound>>,
    /// How much it has faded in, from 0 to 1.
    level: f32,
}

impl Music {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            wanted: None,
            since: now,
            playing: None,
            updated: now,
        }
    }

    /// Wants the file or folder `source` to be playing, or nothing.
    pub(crate) fn want(&mut self, source: Option<&Path>, now: Instant) {
        if self.wanted.as_deref() != source {
            self.wanted = source.map(PathBuf::from);
            self.since = now;
        }
    }

    /// Fades what is playing, if it `is_heard` yet, and goes on to what is wanted. Returns
    /// whether what was playing is over.
    pub(crate) fn update(&mut self, is_heard: bool, now: Instant) -> bool {
        let passed = now.saturating_duration_since(self.updated);
        self.updated = now;
        let is_settled = now.saturating_duration_since(self.since) >= SETTLE;
        let source = self.playing.as_ref().map(|playing| &playing.source);
        let leaves = is_settled && source != self.wanted.as_ref();
        if let Some(playing) = &mut self.playing {
            let step = passed.as_secs_f32() / FADE.as_secs_f32();
            if leaves {
                playing.level -= step;
            } else if is_heard {
                playing.level += step;
            }
            playing.level = playing.level.clamp(0.0, 1.0);
            if !leaves || (playing.level > 0.0 && is_heard) {
                return false;
            }
        } else if !leaves {
            return false;
        }
        self.playing = self.wanted.clone().map(|source| Playing {
            songs: Some(start(source.clone())),
            source,
            level: 0.0,
        });
        true
    }

    /// How loud it is to be, from 0 to 1.
    pub(crate) fn level(&self) -> f32 {
        self.playing.as_ref().map_or(0.0, |playing| playing.level)
    }

    /// Whether there is more to come.
    pub(crate) fn goes_on(&self) -> bool {
        let playing = self.playing.as_ref();
        playing.is_some_and(|playing| playing.songs.is_some())
    }

    /// The next part, if it is decoded already.
    pub(crate) fn next(&mut self) -> Option<Sound> {
        let playing = self.playing.as_mut()?;
        match playing.songs.as_ref()?.try_recv() {
            Ok(part) => Some(part),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                playing.songs = None;
                None
            }
        }
    }
}

/// Decodes the songs of `source` on a thread, for as long as they are received.
fn start(source: PathBuf) -> Receiver<Sound> {
    let (send, receive) = sync_channel(PARTS);
    let thread = std::thread::Builder::new().name("music".into());
    if let Err(error) = thread.spawn(move || play_all(&source, &send)) {
        tracing::warn!(%error, "cannot play music");
    }
    receive
}

/// Sends the songs of `source` over and over, until no one receives them. Ends if none can
/// be played.
fn play_all(source: &Path, send: &SyncSender<Sound>) {
    let mut songs = Vec::new();
    if source.is_dir() {
        find_songs(source, DEPTH, &mut songs);
    } else {
        songs.push(source.to_path_buf());
    }
    let mut random = Random::new();
    while !songs.is_empty() {
        let last = songs.last().cloned();
        random.shuffle(&mut songs);
        // The last one of a round is not to be the first one of the next.
        if songs.len() > 1 && songs.first() == last.as_ref() {
            songs.rotate_left(1);
        }
        // Without those that cannot be played.
        let mut played = Vec::new();
        for song in songs {
            match play(&song, send) {
                Ok(Played::Unheard) => return,
                Ok(Played::Whole) => played.push(song),
                Err(error) => {
                    tracing::warn!(song = %song.display(), %error, "cannot play a song");
                }
            }
        }
        songs = played;
    }
    tracing::warn!(source = %source.display(), "no music to play");
}

/// What became of a song.
enum Played {
    Whole,
    /// No one wants it any more.
    Unheard,
}

fn play(song: &Path, send: &SyncSender<Sound>) -> Result<Played, DecodeError> {
    let mut decoder = Decoder::open(song)?;
    tracing::debug!(song = %song.display(), "playing");
    let mut any = false;
    let mut part: Option<Sound> = None;
    loop {
        // What came before an error can still be played.
        let next = decoder.next();
        let is_full = part.as_ref().is_some_and(|part| {
            let other = matches!(&next, Ok(Some(next)) if !next.is_like(part));
            other || part.seconds() >= PART || !matches!(next, Ok(Some(_)))
        });
        if is_full && let Some(part) = part.take() {
            any = true;
            if send.send(part).is_err() {
                return Ok(Played::Unheard);
            }
        }
        match (next?, &mut part) {
            (None, _) if any => return Ok(Played::Whole),
            (None, _) => return Err(DecodeError::Nothing),
            (Some(next), Some(part)) => part.samples.extend(next.samples),
            (Some(next), none) => *none = Some(next),
        }
    }
}

/// Adds the songs in `folder` to `songs`, and those in its folders down to `depth`. Links are
/// not followed, as they can lead back.
fn find_songs(folder: &Path, depth: usize, songs: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(folder = %folder.display(), %error, "cannot look for music");
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            if depth > 0 {
                find_songs(&path, depth - 1, songs);
            }
        } else if is_playable(&path) {
            songs.push(path);
        }
    }
}

/// Numbers that are random enough for the order of songs.
struct Random(u64);

impl Random {
    fn new() -> Self {
        // The standard library seeds each of these differently. Never 0, where it would stay.
        Self(RandomState::new().build_hasher().finish() | 1)
    }

    /// A number below `end`.
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % end as u64) as usize
    }

    fn shuffle<T>(&mut self, all: &mut [T]) {
        for end in (2..=all.len()).rev() {
            all.swap(end - 1, self.below(end));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory with files of `names`, which are silence of a length of its own each.
    fn folder(test: &str, names: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hub-music-{}-{test}", std::process::id()));
        for (index, name) in names.iter().enumerate() {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, wav(100 * (index + 1))).unwrap();
        }
        dir
    }

    /// A WAV file with so many samples.
    fn wav(samples: usize) -> Vec<u8> {
        let size = samples as u32 * 2;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + size).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        for word in [1_u16, 1] {
            wav.extend(word.to_le_bytes());
        }
        wav.extend(8_000_u32.to_le_bytes());
        wav.extend(16_000_u32.to_le_bytes());
        for word in [2_u16, 16] {
            wav.extend(word.to_le_bytes());
        }
        wav.extend(b"data");
        wav.extend(size.to_le_bytes());
        wav.resize(wav.len() + size as usize, 0);
        wav
    }

    /// The lengths of the first `count` songs, which tell them apart.
    fn lengths(source: &Path, count: usize) -> Vec<usize> {
        let songs = start(source.into());
        songs.iter().take(count).map(|p| p.samples.len()).collect()
    }

    #[test]
    fn a_folder_is_played_in_rounds_and_a_file_over_and_over() {
        let dir = folder(
            "rounds",
            &["a.wav", "in/b.WAV", "in/c.wav", ".no.wav", "d.txt"],
        );
        std::fs::write(dir.join("broken.mp3"), "not music").unwrap();
        let played = lengths(&dir, 60);
        for round in played.chunks(3) {
            let mut round = round.to_vec();
            round.sort();
            assert_eq!(round, [100, 200, 300]);
        }
        assert!(played.windows(2).all(|two| two[0] != two[1]), "{played:?}");
        assert_eq!(lengths(&dir.join("a.wav"), 3), [100, 100, 100]);
        // Nothing to play is an end, not a loop.
        assert_eq!(lengths(&dir.join("broken.mp3"), 1), []);
        assert_eq!(lengths(&dir.join("gone"), 1), []);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn music_gives_way_only_to_what_is_wanted_for_a_while() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut music = Music::new(start);
        let [a, b] = ["/none/a", "/none/b"].map(Path::new);
        let playing = |music: &Music| music.playing.as_ref().map(|playing| playing.source.clone());

        music.want(Some(a), at(0));
        assert!(!music.update(false, at(300)));
        assert!(music.update(false, at(400)), "it begins");
        assert!(!music.update(false, at(2_000)));
        assert_eq!(music.level(), 0.0, "not before it is heard");
        assert!(!music.update(true, at(2_400)));
        assert_eq!(music.level(), 0.5);
        music.update(true, at(3_000));
        assert_eq!(music.level(), 1.0);

        // Passing by.
        music.want(Some(b), at(3_000));
        music.update(true, at(3_300));
        music.want(Some(a), at(3_300));
        music.update(true, at(4_000));
        assert_eq!((music.level(), playing(&music)), (1.0, Some(a.into())));

        music.want(Some(b), at(4_000));
        music.update(true, at(4_400));
        assert!(!music.update(true, at(4_500)));
        assert!(music.level() < 0.6);
        // Back before it was gone.
        music.want(Some(a), at(4_500));
        assert!(!music.update(true, at(5_400)));
        assert_eq!(playing(&music), Some(a.into()));

        music.want(None, at(5_400));
        assert!(music.update(true, at(7_000)));
        assert_eq!(playing(&music), None);
        assert!(!music.update(false, at(7_100)));
    }
}
