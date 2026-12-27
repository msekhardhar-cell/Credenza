//! Comic series from Comic Vine, with the user's own API key.

use std::time::Duration;

use hub_core::{Candidate, Metadata, Service};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::{Found, Source, candidate};
use crate::client::{Client, LookupError};
use crate::matching::{encode, only, plain_text, query, same};
use crate::subject::Subject;

/// Comic Vine allows 200 requests per hour.
const INTERVAL: Duration = Duration::from_secs(18);

/// What the ids of volumes begin with in a URL.
const VOLUME: u32 = 4050;
/// The status for something that does not exist.
const NOT_FOUND: i32 = 101;

pub struct ComicVine {
    key: String,
}

#[derive(Deserialize)]
struct Results {
    /// 1 for success; the HTTP status is 200 either way.
    status_code: i32,
    #[serde(default)]
    error: String,
    /// Absent or of another shape on failure, so parsed only on success.
    #[serde(default)]
    results: serde_json::Value,
}

#[derive(Deserialize)]
struct Volume {
    id: u32,
    name: Option<String>,
    start_year: Option<String>,
    deck: Option<String>,
    image: Option<Image>,
    publisher: Option<Publisher>,
}

#[derive(Deserialize)]
struct Publisher {
    name: Option<String>,
}

#[derive(Deserialize)]
struct Image {
    super_url: Option<String>,
}

impl ComicVine {
    pub fn new(key: String) -> Self {
        Self { key }
    }

    /// Asks for what is at `place`, which ends where parameters can follow.
    fn get<T: DeserializeOwned>(
        &self,
        place: &str,
        client: &mut Client<'_>,
    ) -> Result<Option<T>, LookupError> {
        let url = format!(
            "https://comicvine.gamespot.com/api/{place}api_key={}&format=json\
             &field_list=id,name,start_year,deck,image,publisher",
            encode(&self.key),
        );
        let Some(response) = client.json::<Results>(&url, INTERVAL)? else {
            return Ok(None);
        };
        match response.status_code {
            1 => {}
            NOT_FOUND => return Ok(None),
            // An invalid key or an exceeded limit, neither of which will pass.
            _ => {
                let error = response.error;
                return Err(LookupError::Stop(format!("the service answered: {error}")));
            }
        }
        serde_json::from_value(response.results)
            .map(Some)
            .map_err(|error| LookupError::Skip(format!("unexpected response: {error}")))
    }

    fn search(&self, name: &str, client: &mut Client<'_>) -> Result<Vec<Volume>, LookupError> {
        let place = format!("search/?resources=volume&limit=50&query={}&", query(name));
        Ok(self.get(&place, client)?.unwrap_or_default())
    }
}

impl Volume {
    fn found(self) -> Found {
        Found {
            metadata: Metadata {
                series_description: self.deck.as_deref().and_then(plain_text),
                ..Metadata::default()
            },
            cover: self.image.and_then(|image| image.super_url),
            ..Found::default()
        }
    }
}

impl Source for ComicVine {
    fn service(&self) -> Service {
        Service::ComicVine
    }

    fn credit(&self) -> &'static str {
        "Comic Vine (comicvine.gamespot.com)"
    }

    fn look_up(
        &mut self,
        subject: &Subject,
        entry: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Option<Found>, LookupError> {
        let Subject::Series { name, year } = subject else {
            return Ok(None);
        };
        if let Some(id) = entry {
            let place = format!("volume/{VOLUME}-{}/?", encode(id));
            let volume: Option<Volume> = self.get(&place, client)?;
            return Ok(volume.map(Volume::found));
        }
        let mut volumes: Vec<_> = self
            .search(name, client)?
            .into_iter()
            .filter(|volume| volume.name.as_ref().is_some_and(|own| same(own, name)))
            .collect();
        // Series are relaunched under the same name. An issue belongs to the
        // latest run that had started by its year.
        if let Some(year) = *year {
            let started = |volume: &Volume| volume.start_year.as_ref()?.trim().parse::<u32>().ok();
            volumes.retain(|volume| started(volume).is_none_or(|start| start <= year));
            let latest = volumes.iter().filter_map(started).max();
            if latest.is_some() {
                volumes.retain(|volume| started(volume) == latest);
            }
        }
        Ok(only(volumes).map(Volume::found))
    }

    fn candidates(
        &mut self,
        name: &str,
        _: Option<&str>,
        client: &mut Client<'_>,
    ) -> Result<Vec<Candidate>, LookupError> {
        let volumes = self.search(name, client)?.into_iter();
        let volumes = volumes.filter_map(|volume| {
            let publisher = volume.publisher.and_then(|publisher| publisher.name);
            Some(candidate(
                volume.id,
                volume.name?,
                [volume.start_year, publisher],
            ))
        });
        Ok(volumes.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeHttp, client};

    // Not a recorded response: no key was available to get one with.
    const URL: &str = "https://comicvine.gamespot.com/api/search/?resources=volume&limit=50&query=Batman&api_key=k&format=json&field_list=id,name,start_year,deck,image,publisher";

    fn find(year: Option<u32>, body: &str) -> Result<Option<Found>, LookupError> {
        let http = FakeHttp::new(&[(URL, body.as_bytes())]);
        let subject = Subject::Series {
            name: "Batman".into(),
            year,
        };
        ComicVine::new("k".into()).look_up(&subject, None, &mut client(&http))
    }

    #[test]
    fn the_run_an_issue_belongs_to_is_chosen() {
        let body = r#"{"status_code":1,"error":"OK","results":[
            {"id":1,"name":"Batman","start_year":"1940","deck":"Old."},
            {"id":2,"name":"Batman","start_year":"2011","deck":"New.","image":{"super_url":"https://i/b.jpg"}},
            {"id":3,"name":"Batman","start_year":"2016","deck":"Newer."},
            {"id":4,"name":"Batman Beyond","start_year":"2010","deck":"Other."}]}"#;
        let deck = |year| {
            find(year, body)
                .unwrap()
                .and_then(|found| found.metadata.series_description)
        };
        assert_eq!(deck(Some(2012)).as_deref(), Some("New."));
        assert_eq!(deck(Some(1989)).as_deref(), Some("Old."));
        assert_eq!(deck(None), None);
    }

    #[test]
    fn the_user_can_tell_which_run_it_is() {
        let search = r#"{"status_code":1,"results":[{"id":5,"name":"Batman","start_year":"1940","publisher":{"name":"DC Comics"}}]}"#;
        let one = "https://comicvine.gamespot.com/api/volume/4050-5/?api_key=k&format=json&field_list=id,name,start_year,deck,image,publisher";
        let volume = br#"{"status_code":1,"results":{"id":5,"name":"Batman","deck":"Old."}}"#;
        let gone = one.replace("4050-5", "4050-6");
        let missing = br#"{"status_code":101,"error":"Object Not Found","results":[]}"#;
        let http = FakeHttp::new(&[(URL, search.as_bytes()), (one, volume), (&gone, missing)]);
        let mut comics = ComicVine::new("k".into());
        let offered = comics
            .candidates("Batman", None, &mut client(&http))
            .unwrap();
        assert_eq!(offered[0].about, "1940 · DC Comics");
        let subject = Subject::Series {
            name: "?".into(),
            year: None,
        };
        let mut find = |id| {
            comics
                .look_up(&subject, Some(id), &mut client(&http))
                .unwrap()
        };
        let found = find("5").unwrap().metadata.series_description;
        assert_eq!(found.as_deref(), Some("Old."));
        assert_eq!(find("6"), None);
    }

    #[test]
    fn a_rejected_key_stops_the_lookups() {
        let body = r#"{"status_code":100,"error":"Invalid API Key","results":[]}"#;
        assert!(matches!(find(None, body), Err(LookupError::Stop(_))));
    }
}
