//! The services, and what each can be asked about.

mod comicvine;
mod libretro;
mod musicbrainz;
mod rawg;
mod tmdb;
mod tvmaze;

use hub_core::{Candidate, Entry, Metadata, Service};

use crate::Settings;
use crate::cache::Episode;
use crate::client::{Client, LookupError};
use crate::subject::Subject;

/// What a service knows about a subject.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Found {
    /// Everything but the images.
    pub metadata: Metadata,
    /// The URL of a cover still to be fetched.
    pub cover: Option<String>,
    /// The URL of a background still to be fetched.
    pub background: Option<String>,
    /// The episodes of a show.
    pub episodes: Vec<Episode>,
}

/// An online service.
pub trait Source: Send {
    /// Which one it is.
    fn service(&self) -> Service;

    /// The credit to show with its data.
    fn credit(&self) -> &'static str {
        self.service().name()
    }

    /// Looks up `subject`, which is the `entry` with this id if one is given; `None` when it
    /// has no certain match.
    fn look_up(
        &mut self,
        subject: &Subject,
        entry: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Option<Found>, LookupError>;

    /// What it has under `name`, the most likely first. For a game, `system` is its
    /// console.
    fn candidates(
        &mut self,
        name: &str,
        system: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Vec<Candidate>, LookupError>;

    /// Fetches an image [`look_up`](Self::look_up) returned.
    fn image(&self, url: &str, client: &mut Client<'_>) -> Result<Option<Vec<u8>>, LookupError> {
        client.image(url)
    }
}

/// An entry with the parts there are of what tells it from others.
fn candidate(
    id: impl ToString,
    title: String,
    about: impl IntoIterator<Item = Option<String>>,
) -> Candidate {
    let about: Vec<_> = about.into_iter().flatten().collect();
    Candidate {
        entry: Entry {
            id: id.to_string(),
            title,
        },
        about: about.join(" · "),
    }
}

/// The services `settings` allow, at most one per type of subject.
pub fn enabled(settings: &Settings) -> Vec<Box<dyn Source>> {
    let key = |key: &Option<String>| key.clone().filter(|key| !key.trim().is_empty());
    let mut sources: Vec<Box<dyn Source>> = vec![
        Box::new(libretro::Libretro::default()),
        Box::new(musicbrainz::MusicBrainz),
        Box::new(tvmaze::TvMaze),
    ];
    if let Some(key) = key(&settings.tmdb_key) {
        sources.push(Box::new(tmdb::Tmdb::new(key)));
    }
    if let Some(key) = key(&settings.comicvine_key) {
        sources.push(Box::new(comicvine::ComicVine::new(key)));
    }
    if let Some(key) = key(&settings.rawg_key) {
        sources.push(Box::new(rawg::Rawg::new(key)));
    }
    sources
}
