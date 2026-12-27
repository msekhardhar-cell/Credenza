//! Ratings of games from RAWG, with the user's own API key.

use std::time::Duration;

use hub_core::{Candidate, Metadata, Rating, Service};
use serde::Deserialize;

use super::{Found, Source, candidate};
use crate::client::{Client, LookupError};
use crate::matching::{encode, query, same, unambiguous, year};
use crate::subject::Subject;

/// RAWG names no limit but 20,000 requests a month; this is only to be polite.
const INTERVAL: Duration = Duration::from_millis(250);

pub struct Rawg {
    key: String,
}

#[derive(Deserialize)]
struct Results {
    results: Vec<Game>,
}

#[derive(Deserialize)]
struct Game {
    id: u32,
    name: String,
    released: Option<String>,
    /// From 0 to 5.
    #[serde(default)]
    rating: f64,
    #[serde(default)]
    ratings_count: u32,
}

impl Rawg {
    pub fn new(key: String) -> Self {
        Self { key }
    }

    fn search(&self, title: &str, client: &mut Client<'_>) -> Result<Vec<Game>, LookupError> {
        let url = format!(
            "https://api.rawg.io/api/games?key={}&page_size=20&search={}",
            encode(&self.key),
            query(title)
        );
        let results = client.json::<Results>(&url, INTERVAL)?;
        Ok(results.map_or(Vec::new(), |results| results.results))
    }
}

impl Source for Rawg {
    fn service(&self) -> Service {
        Service::Rawg
    }

    fn look_up(
        &mut self,
        subject: &Subject,
        entry: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Option<Found>, LookupError> {
        let Subject::GameRating {
            title,
            year: wanted,
        } = subject
        else {
            return Ok(None);
        };
        let game = if let Some(id) = entry {
            let key = encode(&self.key);
            let url = format!("https://api.rawg.io/api/games/{}?key={key}", encode(id));
            client.json::<Game>(&url, INTERVAL)?
        } else {
            let games = self.search(title, client)?.into_iter();
            let games = games.filter(|game| same(&game.name, title)).collect();
            unambiguous(games, *wanted, |game| year(game.released.as_deref()?))
        };
        // The source of a rating is always shown with it, which is the credit RAWG
        // asks for.
        let rating = game.and_then(|game| {
            Rating::new(game.rating, 5.0, Some(game.ratings_count), Some("rawg.io"))
        });
        Ok(rating.map(|rating| Found {
            metadata: Metadata {
                rating: Some(rating),
                ..Metadata::default()
            },
            ..Found::default()
        }))
    }

    fn candidates(
        &mut self,
        name: &str,
        _: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Vec<Candidate>, LookupError> {
        let games = self.search(name, client)?.into_iter();
        let games = games.map(|game| {
            let year = game.released.as_deref().and_then(year);
            candidate(game.id, game.name, [year.map(|year| year.to_string())])
        });
        Ok(games.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeHttp, client};
    use hub_core::Language;

    // Not a recorded response: no key was available to get one with.
    const URL: &str = "https://api.rawg.io/api/games?key=k&page_size=20&search=Doom";

    #[test]
    fn the_year_tells_a_game_from_its_remake() {
        let body = br#"{"count":4,"results":[
            {"id":1,"name":"DOOM","released":"2016-05-13","rating":4.38,"ratings_count":3500},
            {"id":2,"name":"Doom","released":"1993-12-10","rating":4.2,"ratings_count":900},
            {"id":3,"name":"Doom","released":null,"rating":0.0,"ratings_count":0},
            {"id":4,"name":"Doom II","released":"1994-09-30","rating":4.1,"ratings_count":400}]}"#;
        let one = "https://api.rawg.io/api/games/4?key=k";
        let sequel = br#"{"id":4,"name":"Doom II","rating":4.1,"ratings_count":400}"#;
        let http = FakeHttp::new(&[(URL, body), (one, sequel)]);
        let find_entry = |year, entry| {
            let title = "Doom".into();
            let subject = Subject::GameRating { title, year };
            let mut client = client(&http);
            let found = Rawg::new("k".into()).look_up(&subject, entry, &mut client);
            let rating = found.unwrap().and_then(|found| found.metadata.rating);
            rating.map(|rating| rating.label(Language::English.texts()))
        };
        let find = |year| find_entry(year, None);
        let classic = find(Some(1993));
        assert_eq!(classic.as_deref(), Some("★ 8.4/10 · 900 ratings · rawg.io"));
        assert!(find(Some(2016)).unwrap().contains("3,500"));
        assert_eq!(find(None), None, "several, and nothing to choose by");
        assert_eq!(find(Some(2005)), None);
        assert!(find_entry(None, Some("4")).unwrap().contains("400"));
        let offered = Rawg::new("k".into()).candidates("Doom", None, &mut client(&http));
        assert_eq!(offered.unwrap()[1].about, "1993");
    }
}
