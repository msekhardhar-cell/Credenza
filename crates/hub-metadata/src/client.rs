//! Requests, kept to what a service tolerates.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use hub_traits::{HttpClient, HttpError, StorageError};
use serde::de::DeserializeOwned;
use thiserror::Error;

/// The most an API response may weigh. The largest are game databases of some
/// eight megabytes.
const MAX_JSON_BYTES: u64 = 32 * 1024 * 1024;
/// The most an image may weigh.
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
/// The interval between image downloads, which services limit less than queries.
const IMAGE_INTERVAL: Duration = Duration::from_millis(100);
/// How often to try again when told to slow down or cut off, and for how long to
/// wait first.
const RETRIES: u32 = 3;
const FIRST_BACKOFF: Duration = Duration::from_secs(5);
const MAX_BACKOFF: Duration = Duration::from_secs(120);

/// Why a lookup yielded no answer, which is not the same as "nothing found".
#[derive(Debug, Error)]
pub enum LookupError {
    /// Only this lookup failed.
    #[error("{0}")]
    Skip(String),
    /// Further ones would fail as well.
    #[error("{0}")]
    Stop(String),
}

impl From<StorageError> for LookupError {
    /// Nothing can be kept, and fetching over and over what cannot be
    /// kept is no way to treat a free service.
    fn from(error: StorageError) -> Self {
        LookupError::Stop(format!("cannot keep the answers: {error}"))
    }
}

/// When each host was asked last. Whoever asks the same hosts must share it, as a service
/// counts all requests.
#[derive(Default)]
pub struct Pace(Mutex<HashMap<String, Instant>>);

impl Pace {
    /// Takes the next turn at `host`, `interval` after the last one. Returns how long to
    /// wait for it.
    fn next(&self, host: &str, interval: Duration) -> Duration {
        let now = Instant::now();
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let turn = last.get(host).map_or(now, |last| now.max(*last + interval));
        last.insert(host.into(), turn);
        turn - now
    }

    /// Counts the last turn as taken only in `delay`.
    fn hold(&self, host: &str, delay: Duration) {
        let until = Instant::now() + delay;
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let last = last.entry(host.into()).or_insert(until);
        *last = until.max(*last);
    }
}

/// The way to the services.
#[derive(Clone)]
pub struct Network<'a> {
    /// The network.
    pub http: &'a dyn HttpClient,
    /// When the services were asked last.
    pub pace: Arc<Pace>,
    /// Waits. Injected so that tests need not.
    pub pause: &'a (dyn Fn(Duration) + Sync),
    /// Whether to stop asking, because the results are no longer wanted.
    pub cancelled: &'a (dyn Fn() -> bool + Sync),
}

/// An HTTP client that paces requests per host and backs off when asked to.
/// No error it returns contains a URL, since that can hold an API key.
pub struct Client<'a>(Network<'a>);

impl<'a> Client<'a> {
    pub fn new(network: &Network<'a>) -> Self {
        Self(network.clone())
    }

    /// Gets and parses JSON, at least `interval` after the last request to the
    /// same host. `None` when the service has no such thing.
    pub fn json<T: DeserializeOwned>(
        &mut self,
        url: &str,
        interval: Duration,
    ) -> Result<Option<T>, LookupError> {
        let Some(body) = self.get(url, interval, MAX_JSON_BYTES)? else {
            return Ok(None);
        };
        serde_json::from_slice(&body)
            .map(Some)
            .map_err(|error| LookupError::Skip(format!("unexpected response: {error}")))
    }

    /// Gets an image. `None` when there is none, or it is not a JPEG or PNG.
    pub fn image(&mut self, url: &str) -> Result<Option<Vec<u8>>, LookupError> {
        let body = self.file(url)?;
        Ok(body.filter(|bytes| image_extension(bytes).is_some()))
    }

    /// Gets a data file, which may be larger than an image.
    pub fn data(&mut self, url: &str) -> Result<Option<Vec<u8>>, LookupError> {
        self.get(url, IMAGE_INTERVAL, MAX_JSON_BYTES)
    }

    /// Gets a file as it is.
    pub fn file(&mut self, url: &str) -> Result<Option<Vec<u8>>, LookupError> {
        self.get(url, IMAGE_INTERVAL, MAX_IMAGE_BYTES)
    }

    fn get(
        &mut self,
        url: &str,
        interval: Duration,
        max_bytes: u64,
    ) -> Result<Option<Vec<u8>>, LookupError> {
        let host = url.split('/').nth(2).unwrap_or_default();
        let pace = &self.0.pace;
        for attempt in 0..=RETRIES {
            let wait = pace.next(host, interval);
            if !wait.is_zero() {
                (self.0.pause)(wait);
            }
            if (self.0.cancelled)() {
                return Err(LookupError::Stop("no longer wanted".into()));
            }
            let response = self.0.http.get(url, max_bytes);
            // It may have taken longer than the interval.
            pace.hold(host, Duration::ZERO);
            let response = match response {
                Ok(response) => response,
                Err(error @ HttpError::TooLarge) => {
                    return Err(LookupError::Skip(format!("{host}: {error}")));
                }
                // Connections do break; only a lasting failure means offline.
                Err(_) if attempt < RETRIES => {
                    pace.hold(host, FIRST_BACKOFF * 2_u32.pow(attempt));
                    continue;
                }
                Err(error) => return Err(LookupError::Stop(format!("{host}: {error}"))),
            };
            match response.status {
                200 => return Ok(Some(response.body)),
                404 => return Ok(None),
                401 | 403 => {
                    let status = response.status;
                    return Err(LookupError::Stop(format!(
                        "{host} refused access (HTTP {status}): too many requests, or a wrong API key"
                    )));
                }
                429 | 500..=599 if attempt < RETRIES => {
                    let backoff = FIRST_BACKOFF * 2_u32.pow(attempt);
                    let backoff = response.retry_after.unwrap_or(backoff);
                    pace.hold(host, backoff.min(MAX_BACKOFF));
                }
                status @ (429 | 500..=599) => {
                    return Err(LookupError::Stop(format!(
                        "{host} is unavailable (HTTP {status})"
                    )));
                }
                status => return Err(LookupError::Skip(format!("{host}: HTTP {status}"))),
            }
        }
        Err(LookupError::Stop(format!("{host} is unavailable")))
    }
}

/// The extension for an image, by its content; `None` if Hub cannot show it.
pub fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use hub_traits::HttpResponse;

    use super::*;
    use crate::testing::{FakeHttp, client, network};

    const URL: &str = "https://host/path?api_key=SECRET";
    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn requests_are_spaced_and_throttling_is_respected() {
        let http = FakeHttp::with_statuses(URL, &[503, 429, 200]);
        let pauses = Mutex::new(Vec::new());
        let pause = |duration| pauses.lock().unwrap().push(duration);
        let network = Network {
            pause: &pause,
            ..network(&http)
        };
        let mut client = Client::new(&network);

        assert!(client.get(URL, SECOND, 10).unwrap().is_some());
        let pauses = pauses.into_inner().unwrap();
        // Before each of the two retries, the regular interval as well.
        let least = [FIRST_BACKOFF, FIRST_BACKOFF * 2];
        assert_eq!(pauses.len(), least.len());
        for (pause, least) in pauses.iter().zip(least) {
            assert!(*pause > least && *pause <= least + SECOND * 2, "{pauses:?}");
        }
    }

    #[test]
    fn clients_wait_for_each_other_and_stop_when_told() {
        let http = FakeHttp::new(&[(URL, b"")]);
        let pauses = Mutex::new(Vec::new());
        let pause = |duration| pauses.lock().unwrap().push(duration);
        let network = Network {
            pause: &pause,
            ..network(&http)
        };
        Client::new(&network).get(URL, SECOND, 10).unwrap();
        Client::new(&network).get(URL, SECOND, 10).unwrap();
        assert_eq!(pauses.lock().unwrap().len(), 1);

        let stopped = Network {
            cancelled: &|| true,
            ..network
        };
        assert!(Client::new(&stopped).get(URL, SECOND, 10).is_err());
        assert_eq!(http.requests().len(), 2);
    }

    #[test]
    fn errors_stop_or_skip_and_never_show_the_key() {
        for (statuses, stops) in [(&[401][..], true), (&[503; 4], true), (&[400], false)] {
            let http = FakeHttp::with_statuses(URL, statuses);
            let error = client(&http).get(URL, SECOND, 10).unwrap_err();
            assert_eq!(matches!(error, LookupError::Stop(_)), stops, "{statuses:?}");
            assert!(!format!("{error} {error:?}").contains("SECRET"));
        }
        let http = FakeHttp::with_statuses(URL, &[404]);
        assert!(client(&http).get(URL, SECOND, 10).unwrap().is_none());
    }

    #[test]
    fn a_broken_connection_is_retried_before_giving_up() {
        /// Fails the given number of times, then answers.
        struct Flaky(Mutex<u32>);
        impl HttpClient for Flaky {
            fn get(&self, _: &str, _: u64) -> Result<HttpResponse, HttpError> {
                let mut left = self.0.lock().unwrap();
                if *left > 0 {
                    *left -= 1;
                    return Err(HttpError::Network("cut off".into()));
                }
                Ok(HttpResponse {
                    status: 200,
                    retry_after: None,
                    body: Vec::new(),
                })
            }
        }
        let get = |failures| {
            let http = Flaky(Mutex::new(failures));
            client(&http).get(URL, SECOND, 10)
        };
        assert!(get(3).unwrap().is_some());
        assert!(matches!(get(4), Err(LookupError::Stop(_))));
    }

    #[test]
    fn only_displayable_images_count() {
        let http = FakeHttp::new(&[("https://a/x.png", b"<html>")]);
        assert_eq!(client(&http).image("https://a/x.png").unwrap(), None);
    }
}
