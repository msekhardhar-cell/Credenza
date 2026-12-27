//! Movies from TMDB, with the user's own API key.

use std::collections::HashMap;
use std::time::Duration;

use hub_core::{Candidate, Metadata, Rating, Service};
use serde::Deserialize;

use super::{Found, Source, candidate};
use crate::client::{Client, LookupError};
use crate::matching::{encode, query, same, unambiguous, year};
use crate::subject::Subject;

const INTERVAL: Duration = Duration::from_millis(100);
const API: &str = "https://api.themoviedb.org/3";
const IMAGES: &str = "https://image.tmdb.org/t/p";

pub struct Tmdb {
    key: String,
    /// Genre names by id, once fetched.
    genres: Option<HashMap<u32, String>>,
}

#[derive(Deserialize)]
struct Results {
    results: Vec<Movie>,
}

#[derive(Deserialize)]
struct Movie {
    id: u32,
    title: String,
    #[serde(default)]
    original_title: String,
    #[serde(default)]
    release_date: String,
    #[serde(default)]
    overview: String,
    poster_path: Option<String>,
    backdrop_path: Option<String>,
    #[serde(default)]
    genre_ids: Vec<u32>,
    /// The same with names, in place of the numbers, for a movie by itself.
    #[serde(default)]
    genres: Vec<Genre>,
    /// From 0 to 10.
    #[serde(default)]
    vote_average: f64,
    #[serde(default)]
    vote_count: u32,
}

#[derive(Deserialize)]
struct Genres {
    genres: Vec<Genre>,
}

#[derive(Deserialize)]
struct Genre {
    id: u32,
    name: String,
}

impl Tmdb {
    pub fn new(key: String) -> Self {
        Self { key, genres: None }
    }

    fn search(&self, title: &str, client: &mut Client<'_>) -> Result<Vec<Movie>, LookupError> {
        let url = format!(
            "{API}/search/movie?api_key={}&query={}",
            encode(&self.key),
            query(title)
        );
        let results = client.json::<Results>(&url, INTERVAL)?;
        Ok(results.map_or(Vec::new(), |results| results.results))
    }

    fn genre_names(
        &mut self,
        ids: &[u32],
        client: &mut Client<'_>,
    ) -> Result<Option<String>, LookupError> {
        if ids.is_empty() {
            return Ok(None);
        }
        if self.genres.is_none() {
            let url = format!("{API}/genre/movie/list?api_key={}", encode(&self.key));
            let list = client.json::<Genres>(&url, INTERVAL)?;
            let genres = list.map(|list| list.genres).unwrap_or_default();
            self.genres = Some(genres.into_iter().map(|g| (g.id, g.name)).collect());
        }
        let known = self.genres.iter().flatten().collect::<HashMap<_, _>>();
        let names: Vec<_> = ids
            .iter()
            .filter_map(|id| known.get(id).map(|name| name.as_str()))
            .collect();
        Ok((!names.is_empty()).then(|| names.join(", ")))
    }
}

impl Source for Tmdb {
    fn service(&self) -> Service {
        Service::Tmdb
    }

    /// The notice TMDB's terms require, word for word.
    fn credit(&self) -> &'static str {
        "TMDB. This program uses TMDB and the TMDB APIs but is not endorsed, \
         certified, or otherwise approved by TMDB."
    }

    fn look_up(
        &mut self,
        subject: &Subject,
        entry: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Option<Found>, LookupError> {
        let Subject::Movie {
            title,
            year: wanted,
        } = subject
        else {
            return Ok(None);
        };
        let movie = if let Some(id) = entry {
            let key = encode(&self.key);
            let url = format!("{API}/movie/{}?api_key={key}", encode(id));
            client.json::<Movie>(&url, INTERVAL)?
        } else {
            let movies = self.search(title, client)?.into_iter();
            let movies = movies
                .filter(|movie| same(&movie.title, title) || same(&movie.original_title, title))
                .collect();
            unambiguous(movies, *wanted, |movie| year(&movie.release_date))
        };
        let Some(movie) = movie else { return Ok(None) };
        let genre = if movie.genres.is_empty() {
            self.genre_names(&movie.genre_ids, client)?
        } else {
            let names: Vec<_> = movie.genres.into_iter().map(|genre| genre.name).collect();
            Some(names.join(", "))
        };
        Ok(Some(Found {
            metadata: Metadata {
                year: year(&movie.release_date),
                rating: Rating::new(
                    movie.vote_average,
                    10.0,
                    Some(movie.vote_count),
                    Some("TMDB"),
                ),
                genre,
                description: (!movie.overview.is_empty()).then_some(movie.overview),
                ..Metadata::default()
            },
            cover: movie.poster_path.map(|path| format!("{IMAGES}/w500{path}")),
            background: movie
                .backdrop_path
                .map(|path| format!("{IMAGES}/w1280{path}")),
            episodes: Vec::new(),
        }))
    }

    fn candidates(
        &mut self,
        name: &str,
        _: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Vec<Candidate>, LookupError> {
        let movies = self.search(name, client)?.into_iter();
        let movies = movies.map(|movie| {
            let original = Some(movie.original_title);
            let original = original.filter(|title| !title.is_empty() && *title != movie.title);
            let year = year(&movie.release_date).map(|year| year.to_string());
            candidate(movie.id, movie.title, [year, original])
        });
        Ok(movies.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeHttp, client};

    // Written from TMDB's documentation: no key was available to record real
    // responses with.
    const SEARCH: &str = "https://api.themoviedb.org/3/search/movie?api_key=k&query=Heat";
    const GENRES: &str = "https://api.themoviedb.org/3/genre/movie/list?api_key=k";

    fn find(year: Option<u32>, body: &str) -> Option<Found> {
        let genres = br#"{"genres":[{"id":80,"name":"Crime"},{"id":18,"name":"Drama"}]}"#;
        let http = FakeHttp::new(&[(SEARCH, body.as_bytes()), (GENRES, genres)]);
        let subject = Subject::Movie {
            title: "Heat".into(),
            year,
        };
        Tmdb::new("k".into())
            .look_up(&subject, None, &mut client(&http))
            .unwrap()
    }

    #[test]
    fn the_user_can_tell_which_movie_it_is() {
        let search = br#"{"results":[{"id":7,"title":"Heat","original_title":"Hitze","release_date":"1995-12-15"}]}"#;
        let one = br#"{"id":7,"title":"Heat","release_date":"1995-12-15","genres":[{"id":80,"name":"Crime"}]}"#;
        let url = "https://api.themoviedb.org/3/movie/7?api_key=k";
        let http = FakeHttp::new(&[(SEARCH, search), (url, one)]);
        let mut tmdb = Tmdb::new("k".into());
        let offered = tmdb.candidates("Heat", None, &mut client(&http)).unwrap();
        assert_eq!(offered[0].about, "1995 · Hitze");
        let subject = Subject::Movie {
            title: "?".into(),
            year: Some(1),
        };
        let found = tmdb.look_up(&subject, Some("7"), &mut client(&http));
        let genre = found.unwrap().unwrap().metadata.genre;
        assert_eq!(genre.as_deref(), Some("Crime"));
    }

    #[test]
    fn the_year_picks_between_movies_of_one_title() {
        let body = r#"{"results":[
            {"id":1,"title":"Heat","release_date":"1986-11-14","poster_path":null},
            {"id":2,"title":"Heat","release_date":"1995-12-15","overview":"Robbers.","poster_path":"/p.jpg",
             "backdrop_path":"/b.jpg","genre_ids":[80,18],"vote_average":7.932,"vote_count":7512},
            {"id":3,"title":"The Heat","release_date":"2013-06-27"}]}"#;
        let found = find(Some(1995), body).unwrap();
        assert_eq!(found.metadata.year, Some(1995));
        assert_eq!(found.metadata.genre.as_deref(), Some("Crime, Drama"));
        let rating = Rating::new(7.9, 10.0, Some(7512), Some("TMDB"));
        assert_eq!(found.metadata.rating, rating);
        let unrated = find(Some(1986), body).unwrap();
        assert_eq!(unrated.metadata.rating, None);
        assert_eq!(
            found.cover.as_deref(),
            Some("https://image.tmdb.org/t/p/w500/p.jpg")
        );
        assert_eq!(find(None, body), None, "three candidates and no year");
        assert_eq!(find(Some(1970), body), None);
    }
}
