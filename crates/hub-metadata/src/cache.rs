//! What was found before.
//!
//! One kept answer per subject, and one file per image, named by a hash. Losing any of it
//! only costs a new lookup.

use std::path::{Path, PathBuf};

use hub_core::{Metadata, Rating};
use hub_traits::{Answers, FileSystem, KeptAnswer, StorageError};
use serde::{Deserialize, Serialize};

use crate::client::{LookupError, image_extension};

const DAY: u64 = 24 * 60 * 60;
/// How long to trust a result before asking again.
const FOUND_FOR: u64 = 90 * DAY;
/// The same for finding nothing: services gain entries more often than they
/// correct them.
const MISSING_FOR: u64 = 30 * DAY;

/// The cache.
pub struct Cache<'a> {
    answers: &'a dyn Answers,
    fs: &'a (dyn FileSystem + Sync),
    /// Where the images are.
    dir: &'a Path,
    now: u64,
}

/// Identifies the rules results were found by. Raise it when lookups learn to
/// find more, so that what is cached is looked up again.
const VERSION: u32 = 2;

/// What is known about a subject.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Answer {
    /// What applies to every item about the subject.
    pub metadata: Metadata,
    /// The episodes, if the subject is a show.
    pub episodes: Vec<Episode>,
}

/// What is known about one episode.
#[derive(Clone, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub struct Episode {
    pub season: u32,
    pub number: u32,
    pub year: Option<u32>,
    pub description: Option<String>,
    #[serde(default)]
    pub rating: Option<StoredRating>,
}

/// A [`Rating`] in the cache.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct StoredRating {
    percent: u8,
    votes: Option<u32>,
    source: Option<String>,
}

impl From<&Rating> for StoredRating {
    fn from(rating: &Rating) -> Self {
        Self {
            percent: rating.percent(),
            votes: rating.votes,
            source: rating.source.clone(),
        }
    }
}

impl StoredRating {
    /// The rating, unless it was tampered with.
    pub fn rating(&self) -> Option<Rating> {
        let percent = f64::from(self.percent);
        Rating::new(percent, 100.0, self.votes, self.source.as_deref())
    }
}

/// A remembered result.
pub struct Cached {
    /// Whether it is recent enough not to ask again.
    pub fresh: bool,
    /// What was found, or `None` for nothing.
    pub answer: Option<Answer>,
}

/// How an answer is kept.
#[derive(Serialize, Deserialize)]
struct Entry {
    #[serde(default)]
    version: u32,
    found: Option<Found>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Found {
    year: Option<u32>,
    genre: Option<String>,
    description: Option<String>,
    series_description: Option<String>,
    rating: Option<StoredRating>,
    series_rating: Option<StoredRating>,
    developer: Option<String>,
    publisher: Option<String>,
    players: Option<u32>,
    title: Option<String>,
    episodes: Vec<Episode>,
    /// Images are named relative to their directory, so it can be moved.
    cover: Option<PathBuf>,
    background: Option<PathBuf>,
    credit: Option<String>,
}

impl<'a> Cache<'a> {
    pub fn new(
        answers: &'a dyn Answers,
        fs: &'a (dyn FileSystem + Sync),
        dir: &'a Path,
        now: u64,
    ) -> Self {
        Self {
            answers,
            fs,
            dir,
            now,
        }
    }

    /// What is remembered under each of `keys`.
    pub fn get(&self, keys: Vec<String>) -> impl Iterator<Item = Option<Cached>> {
        let kept = self.answers.answers(keys).into_iter();
        kept.map(|kept| self.read(&kept?))
    }

    fn read(&self, kept: &KeptAnswer) -> Option<Cached> {
        let entry: Entry = serde_json::from_str(&kept.text).ok()?;
        let current = entry.version == VERSION;
        let age = self.now.saturating_sub(kept.fetched);
        let Some(found) = entry.found else {
            return Some(Cached {
                fresh: current && age < MISSING_FOR,
                answer: None,
            });
        };
        let rating = |stored: Option<StoredRating>| stored.and_then(|stored| stored.rating());
        let images = [found.cover, found.background];
        let mut complete = true;
        let [cover, background] = images.map(|name| {
            let path = self.dir.join(name?);
            let exists = self.fs.exists(&path);
            complete &= exists;
            exists.then_some(path)
        });
        Some(Cached {
            // Fetch an image again that someone deleted.
            fresh: current && age < FOUND_FOR && complete,
            answer: Some(Answer {
                metadata: Metadata {
                    year: found.year,
                    genre: found.genre,
                    description: found.description,
                    series_description: found.series_description,
                    rating: rating(found.rating),
                    series_rating: rating(found.series_rating),
                    developer: found.developer,
                    publisher: found.publisher,
                    players: found.players,
                    title: found.title,
                    cover,
                    background,
                    credit: found.credit,
                },
                episodes: found.episodes,
            }),
        })
    }

    /// Remembers what was found for `key`. Its images must be in the directory.
    pub fn put(&self, key: &str, answer: Option<&Answer>) -> Result<(), LookupError> {
        let relative = |path: &Option<PathBuf>| {
            let path = path.as_ref()?;
            Some(path.strip_prefix(self.dir).unwrap_or(path).to_path_buf())
        };
        let entry = Entry {
            version: VERSION,
            found: answer.map(|Answer { metadata, episodes }| Found {
                episodes: episodes.clone(),
                series_description: metadata.series_description.clone(),
                rating: metadata.rating.as_ref().map(Into::into),
                series_rating: metadata.series_rating.as_ref().map(Into::into),
                developer: metadata.developer.clone(),
                publisher: metadata.publisher.clone(),
                players: metadata.players,
                title: metadata.title.clone(),
                year: metadata.year,
                genre: metadata.genre.clone(),
                description: metadata.description.clone(),
                cover: relative(&metadata.cover),
                background: relative(&metadata.background),
                credit: metadata.credit.clone(),
            }),
        };
        let text = serde_json::to_string(&entry)
            .map_err(|error| StorageError::Io(format!("encoding an answer: {error}")))?;
        let fetched = self.now;
        self.answers
            .keep_answer(key, KeptAnswer { fetched, text })?;
        Ok(())
    }

    /// The image fetched from `url` before, if it is still here.
    pub fn image(&self, url: &str) -> Option<PathBuf> {
        let candidates = ["png", "jpg"].map(|extension| self.image_path(url, extension));
        candidates.into_iter().find(|path| self.fs.exists(path))
    }

    /// Stores the image fetched from `url` and returns its path.
    pub fn put_image(&self, url: &str, bytes: &[u8]) -> Result<PathBuf, LookupError> {
        let extension = image_extension(bytes).unwrap_or("bin");
        let path = self.image_path(url, extension);
        self.fs.write(&path, bytes)?;
        Ok(path)
    }

    fn image_path(&self, url: &str, extension: &str) -> PathBuf {
        self.dir.join(format!("{:016x}.{extension}", hash(url)))
    }
}

/// FNV-1a: stable across runs and builds, unlike the standard library's hasher.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{MemoryFs, PNG};

    #[test]
    fn entries_expire_and_missing_images_are_noticed() {
        let fs = MemoryFs::default();
        let dir = Path::new("/cache");
        let cache = Cache::new(&fs, &fs, dir, 100 * DAY);
        let cover = cache.put_image("https://x/y", PNG).unwrap();
        let metadata = Metadata {
            cover: Some(cover.clone()),
            rating: Rating::new(4.25, 5.0, Some(44), Some("S")),
            ..Metadata::default()
        };
        let answer = Answer {
            metadata,
            episodes: vec![Episode::default()],
        };
        cache.put("found", Some(&answer)).unwrap();
        cache.put("nothing", None).unwrap();

        let get = |cache: &Cache<'_>, key: &str| cache.get(vec![key.into()]).next().unwrap();
        let cache_on = |day: u64| Cache::new(&fs, &fs, dir, day * DAY);
        let fresh = |key: &str, day: u64| get(&cache_on(day), key).unwrap().fresh;
        assert!(fresh("nothing", 129) && !fresh("nothing", 130));
        assert!(fresh("found", 189) && !fresh("found", 190));
        assert!(get(&cache, "other").is_none());
        assert_eq!(get(&cache, "found").unwrap().answer, Some(answer));

        fs.remove(&cover);
        let cached = get(&cache, "found").unwrap();
        assert!(!cached.fresh);
        assert_eq!(cached.answer.unwrap().metadata.cover, None);

        // Written before lookups learned more: used, but looked up again.
        let old = KeptAnswer {
            fetched: 100 * DAY,
            text: r#"{"found":{"year":1995}}"#.into(),
        };
        fs.keep_answer("old", old).unwrap();
        let cached = get(&cache, "old").unwrap();
        assert!(!cached.fresh);
        assert_eq!(cached.answer.unwrap().metadata.year, Some(1995));
    }
}
