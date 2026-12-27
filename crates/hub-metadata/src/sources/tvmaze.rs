//! TV shows from TVmaze.

use std::time::Duration;

use hub_core::{Candidate, Metadata, Rating, Service};
use serde::Deserialize;

use super::{Found, Source, candidate};
use crate::cache::Episode;
use crate::client::{Client, LookupError};
use crate::matching::{encode, plain_text, query, same, split_year, unambiguous, year};
use crate::subject::Subject;

/// TVmaze allows at least 20 requests per 10 seconds.
const INTERVAL: Duration = Duration::from_millis(550);

pub struct TvMaze;

#[derive(Deserialize)]
struct Match {
    show: Show,
}

#[derive(Deserialize)]
struct Show {
    id: u32,
    name: String,
    #[serde(default)]
    genres: Vec<String>,
    premiered: Option<String>,
    summary: Option<String>,
    image: Option<Image>,
    #[serde(default)]
    rating: Average,
    network: Option<Channel>,
    #[serde(rename = "webChannel")]
    web_channel: Option<Channel>,
}

/// From 0 to 10. How many votes that is, TVmaze does not say.
#[derive(Deserialize, Default)]
struct Average {
    average: Option<f64>,
}

impl Average {
    fn rating(&self) -> Option<Rating> {
        Rating::new(self.average?, 10.0, None, Some("TVmaze"))
    }
}

#[derive(Deserialize)]
struct Channel {
    name: String,
}

/// An episode as listed. Some specials have no number.
#[derive(Deserialize)]
struct Listed {
    season: Option<u32>,
    number: Option<u32>,
    airdate: Option<String>,
    summary: Option<String>,
    #[serde(default)]
    rating: Average,
}

#[derive(Deserialize)]
struct Image {
    original: Option<String>,
}

impl Show {
    fn publisher(&self) -> Option<String> {
        let channel = self.network.as_ref().or(self.web_channel.as_ref());
        channel.map(|channel| channel.name.clone())
    }
}

/// The shows called about `title`.
fn search(title: &str, client: &mut Client<'_>) -> Result<Vec<Show>, LookupError> {
    let url = format!("https://api.tvmaze.com/search/shows?q={}", query(title));
    let results: Option<Vec<Match>> = client.json(&url, INTERVAL)?;
    let results = results.unwrap_or_default().into_iter();
    Ok(results.map(|result| result.show).collect())
}

impl Source for TvMaze {
    fn service(&self) -> Service {
        Service::TvMaze
    }

    fn credit(&self) -> &'static str {
        "TVmaze (tvmaze.com)"
    }

    fn look_up(
        &mut self,
        subject: &Subject,
        entry: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Option<Found>, LookupError> {
        let Subject::Show { name } = subject else {
            return Ok(None);
        };
        let show: Option<Show> = if let Some(id) = entry {
            let url = format!("https://api.tvmaze.com/shows/{}", encode(id));
            client.json(&url, INTERVAL)?
        } else {
            let (title, wanted) = split_year(name);
            // Without a year, a remake cannot be told apart from the original.
            let shows = search(title, client)?.into_iter();
            let shows = shows.filter(|show| same(&show.name, title)).collect();
            unambiguous(shows, wanted, |show| year(show.premiered.as_deref()?))
        };
        let Some(show) = show else { return Ok(None) };
        let url = format!(
            "https://api.tvmaze.com/shows/{}/episodes?specials=1",
            show.id
        );
        let listed: Vec<Listed> = client.json(&url, INTERVAL)?.unwrap_or_default();
        let episodes = listed.into_iter().filter_map(|episode| {
            Some(Episode {
                season: episode.season?,
                number: episode.number?,
                year: episode.airdate.as_deref().and_then(year),
                description: episode.summary.as_deref().and_then(plain_text),
                rating: episode.rating.rating().as_ref().map(Into::into),
            })
        });
        Ok(Some(Found {
            metadata: Metadata {
                genre: (!show.genres.is_empty()).then(|| show.genres.join(", ")),
                series_rating: show.rating.rating(),
                series_description: show.summary.as_deref().and_then(plain_text),
                publisher: show.publisher(),
                ..Metadata::default()
            },
            cover: show.image.and_then(|image| image.original),
            background: None,
            episodes: episodes.collect(),
        }))
    }

    fn candidates(
        &mut self,
        name: &str,
        _: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Vec<Candidate>, LookupError> {
        let shows = search(split_year(name).0, client)?.into_iter();
        let shows = shows.map(|show| {
            let year = show.premiered.as_deref().and_then(year);
            let about = [year.map(|year| year.to_string()), show.publisher()];
            candidate(show.id, show.name, about)
        });
        Ok(shows.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeHttp, client};

    #[test]
    fn ambiguous_and_similar_shows_are_left_alone() {
        let http = FakeHttp::new(&[
            (
                "https://api.tvmaze.com/search/shows?q=Office",
                br#"[{"show":{"id":1,"name":"The Office","premiered":"2005-03-24","genres":["Comedy"]}},
                    {"show":{"id":1,"name":"The Office","premiered":"2001-07-09"}}]"#,
            ),
            (
                "https://api.tvmaze.com/search/shows?q=Lost",
                br#"[{"show":{"id":1,"name":"Lost Girl"}},{"show":{"id":1,"name":"Lost","summary":null}}]"#,
            ),
        ]);
        let mut client = client(&http);
        let mut find = |name: &str| {
            let subject = Subject::Show { name: name.into() };
            TvMaze.look_up(&subject, None, &mut client).unwrap()
        };
        assert_eq!(find("Office"), None);
        let us = find("Office (2005)").unwrap();
        assert_eq!(us.metadata.genre.as_deref(), Some("Comedy"));
        assert_eq!(find("Office (1990)"), None);
        assert_eq!(find("Lost"), Some(Found::default()));
    }

    #[test]
    fn the_user_can_tell_which_show_it_is() {
        let http = FakeHttp::new(&[
            (
                "https://api.tvmaze.com/search/shows?q=Office",
                br#"[{"show":{"id":526,"name":"The Office","premiered":"2005-03-24","network":{"name":"NBC"}}},
                    {"show":{"id":9,"name":"Office Watch","webChannel":{"name":"V LIVE"}}}]"#,
            ),
            (
                "https://api.tvmaze.com/shows/9",
                br#"{"id":9,"name":"Office Watch","genres":["Comedy"]}"#,
            ),
        ]);
        let mut client = client(&http);
        let candidates = TvMaze
            .candidates("Office (1990)", None, &mut client)
            .unwrap();
        let about: Vec<_> = candidates.iter().map(|one| one.about.as_str()).collect();
        assert_eq!(about, ["2005 · NBC", "V LIVE"]);
        let subject = Subject::Show {
            name: "Another".into(),
        };
        let id = Some(candidates[1].entry.id.as_str());
        let found = TvMaze.look_up(&subject, id, &mut client).unwrap().unwrap();
        assert_eq!(found.metadata.genre.as_deref(), Some("Comedy"));
        assert_eq!(
            TvMaze.look_up(&subject, Some("7"), &mut client).unwrap(),
            None
        );
    }
}
