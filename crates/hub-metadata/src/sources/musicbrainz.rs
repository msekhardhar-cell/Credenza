//! Albums from MusicBrainz, with covers from the Cover Art Archive.

use std::time::Duration;

use hub_core::{Candidate, Metadata, Rating, Service};
use serde::Deserialize;

use super::{Found, Source, candidate};
use crate::client::{Client, LookupError};
use crate::matching::{encode, same, year};
use crate::subject::Subject;

/// MusicBrainz blocks clients exceeding one request per second.
const INTERVAL: Duration = Duration::from_millis(1_100);

/// How many genres to show.
const MAX_GENRES: usize = 3;

pub struct MusicBrainz;

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Results {
    release_groups: Vec<ReleaseGroup>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct ReleaseGroup {
    id: String,
    title: String,
    first_release_date: Option<String>,
    primary_type: Option<String>,
    #[serde(default)]
    artist_credit: Vec<Credit>,
}

#[derive(Deserialize)]
struct Credit {
    name: String,
    /// What joins it to the next artist, such as ` & `.
    #[serde(default)]
    joinphrase: String,
}

/// An album by itself, with what users have added to it.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Album {
    first_release_date: Option<String>,
    #[serde(default)]
    genres: Vec<Genre>,
    #[serde(default)]
    rating: Average,
}

/// From 0 to 5.
#[derive(Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
struct Average {
    value: Option<f64>,
    #[serde(default)]
    votes_count: u32,
}

#[derive(Deserialize)]
struct Genre {
    name: String,
    #[serde(default)]
    count: i32,
}

impl Source for MusicBrainz {
    fn service(&self) -> Service {
        Service::MusicBrainz
    }

    fn credit(&self) -> &'static str {
        "MusicBrainz, Cover Art Archive"
    }

    fn look_up(
        &mut self,
        subject: &Subject,
        entry: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Option<Found>, LookupError> {
        let Subject::Album { artist, title } = subject else {
            return Ok(None);
        };
        let id = if let Some(id) = entry {
            id.to_string()
        } else {
            let quoted = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
            let query = format!(
                "releasegroup:\"{}\" AND artist:\"{}\"",
                quoted(title),
                quoted(artist)
            );
            // Best first. An album outranks the single named after it.
            let found = search(&query, 10, client)?
                .into_iter()
                .filter(|group| same(&group.title, title) && group.is_by(artist))
                .min_by_key(|group| group.primary_type.as_deref() != Some("Album"));
            let Some(group) = found else { return Ok(None) };
            group.id
        };
        let url = format!(
            "https://musicbrainz.org/ws/2/release-group/{}?fmt=json&inc=genres+ratings",
            encode(&id)
        );
        let Some(album) = client.json::<Album>(&url, INTERVAL)? else {
            return Ok(None);
        };
        let Album {
            mut genres,
            rating,
            first_release_date,
        } = album;
        let votes = Some(rating.votes_count);
        let rating = rating
            .value
            .and_then(|value| Rating::new(value, 5.0, votes, Some("MusicBrainz")));
        // Listeners vote on genres; the long tail is noise.
        genres.sort_by_key(|genre| std::cmp::Reverse(genre.count));
        let names: Vec<_> = genres
            .iter()
            .take(MAX_GENRES)
            .map(|genre| capitalize(&genre.name))
            .collect();
        Ok(Some(Found {
            metadata: Metadata {
                year: first_release_date.as_deref().and_then(year),
                series_rating: rating,
                genre: (!names.is_empty()).then(|| names.join(", ")),
                ..Metadata::default()
            },
            cover: Some(format!(
                "https://coverartarchive.org/release-group/{}/front-500",
                encode(&id)
            )),
            ..Found::default()
        }))
    }

    fn candidates(
        &mut self,
        name: &str,
        _: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Vec<Candidate>, LookupError> {
        // Only the words, as most signs mean something in a query.
        let words = name.split(|c: char| !c.is_alphanumeric());
        let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
        let albums = search(&words.join(" "), 25, client)?.into_iter();
        let albums = albums.map(|album| {
            let year = album.first_release_date.as_deref().and_then(year);
            let artist = Some(album.artist()).filter(|artist| !artist.is_empty());
            let year = year.map(|year| year.to_string());
            let about = [artist, year, album.primary_type];
            candidate(album.id, album.title, about)
        });
        Ok(albums.collect())
    }
}

/// Genres are listed in lowercase.
fn capitalize(name: &str) -> String {
    let mut chars = name.chars();
    let first = chars.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(chars).collect()
}

/// The albums `query` finds, in Lucene's syntax.
fn search(
    query: &str,
    limit: usize,
    client: &mut Client<'_>,
) -> Result<Vec<ReleaseGroup>, LookupError> {
    let url = format!(
        "https://musicbrainz.org/ws/2/release-group?fmt=json&limit={limit}&query={}",
        encode(query)
    );
    let results = client.json::<Results>(&url, INTERVAL)?;
    Ok(results.map_or(Vec::new(), |results| results.release_groups))
}

impl ReleaseGroup {
    /// Everyone it is by.
    fn artist(&self) -> String {
        let credits = self.artist_credit.iter();
        credits
            .map(|credit| format!("{}{}", credit.name, credit.joinphrase))
            .collect()
    }

    fn is_by(&self, artist: &str) -> bool {
        let first = self.artist_credit.first();
        same(&self.artist(), artist) || first.is_some_and(|credit| same(&credit.name, artist))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeHttp, client};

    #[test]
    fn the_album_of_the_right_artist_is_chosen() {
        let url = "https://musicbrainz.org/ws/2/release-group?fmt=json&limit=10&query=releasegroup%3A%22Discovery%22%20AND%20artist%3A%22Daft%20Punk%22";
        let body = br#"{"release-groups":[
            {"id":"tribute","title":"Discovery","artist-credit":[{"name":"Someone"}]},
            {"id":"single","title":"Discovery","primary-type":"Single","artist-credit":[{"name":"Daft Punk"}]},
            {"id":"live","title":"Discovery Live","primary-type":"Album","artist-credit":[{"name":"Daft Punk"}]},
            {"id":"right","title":"Discovery","primary-type":"Album","first-release-date":"2001-02-26",
             "artist-credit":[{"name":"Daft Punk"}]}]}"#;
        let genres = br#"{"first-release-date":"2001-02-26","genres":[{"name":"club","count":1},{"name":"hip hop","count":2},
            {"name":"electro","count":4},{"name":"disco","count":3}],
            "rating":{"value":4.25,"votes-count":44}}"#;
        let genres_url =
            "https://musicbrainz.org/ws/2/release-group/right?fmt=json&inc=genres+ratings";
        let http = FakeHttp::new(&[(url, body), (genres_url, genres)]);
        let subject = Subject::Album {
            artist: "Daft Punk".into(),
            title: "Discovery".into(),
        };
        let found = MusicBrainz
            .look_up(&subject, None, &mut client(&http))
            .unwrap()
            .unwrap();
        assert_eq!(found.metadata.year, Some(2001));
        let rating = Rating::new(4.25, 5.0, Some(44), Some("MusicBrainz"));
        assert_eq!(found.metadata.series_rating, rating);
        let genre = found.metadata.genre.as_deref();
        assert_eq!(genre, Some("Electro, Disco, Hip hop"));
        assert!(found.cover.unwrap().contains("/right/"));
        let other = Subject::Album {
            artist: "?".into(),
            title: "?".into(),
        };
        let chosen = MusicBrainz.look_up(&other, Some("right"), &mut client(&http));
        assert_eq!(chosen.unwrap().unwrap().metadata.year, Some(2001));
    }

    #[test]
    fn albums_are_offered_with_their_artist() {
        let url =
            "https://musicbrainz.org/ws/2/release-group?fmt=json&limit=25&query=AC%20DC%20Live";
        let body = br#"{"release-groups":[{"id":"x","title":"Live","primary-type":"Album",
            "first-release-date":"1992-10-27","artist-credit":[{"name":"AC/DC"}]}]}"#;
        let http = FakeHttp::new(&[(url, body)]);
        let offered = MusicBrainz.candidates("AC/DC: Live!", None, &mut client(&http));
        assert_eq!(offered.unwrap()[0].about, "AC/DC · 1992 · Album");
    }
}
