//! The [`HttpClient`] port over `ureq`.

use std::io::Read;
use std::time::Duration;

use hub_traits::{HttpClient, HttpError, HttpResponse};
use ureq::{Agent, Error};

/// Names the program and nothing about whoever runs it.
const USER_AGENT: &str = "credenza/0.1";

/// How long a download may stand still.
const STALLED: Duration = Duration::from_secs(30);

/// HTTPS requests with bounded time and size.
#[derive(Clone)]
pub struct DesktopHttp(Agent);

impl DesktopHttp {
    /// Builds the client. Nothing is sent until the first request.
    pub fn new() -> Self {
        Self::with(true)
    }

    /// Builds one that also makes requests without encryption: only for what has a checksum that
    /// is known already.
    pub fn for_known_files() -> Self {
        Self::with(false)
    }

    fn with(https_only: bool) -> Self {
        let config = Agent::config_builder()
            .user_agent(USER_AGENT)
            .https_only(https_only)
            // A status is part of the answer; the caller decides what it means.
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(60)))
            .build();
        Self(config.into())
    }

    /// Opens the file at `url` to be read, of which there are at most `max_bytes`. It may take
    /// as long as it does, but not stand still.
    pub fn open(&self, url: &str, max_bytes: u64) -> Result<impl Read + use<>, HttpError> {
        let request = self.0.get(url).config();
        let request = request.timeout_global(None).timeout_per_read(Some(STALLED));
        let response = request.build().call().map_err(describe)?;
        let status = response.status();
        if !status.is_success() {
            return Err(HttpError::Network(format!("the server said {status}")));
        }
        let body = response.into_body().into_with_config();
        Ok(body.limit(max_bytes).reader())
    }
}

impl HttpClient for DesktopHttp {
    fn get(&self, url: &str, max_bytes: u64) -> Result<HttpResponse, HttpError> {
        let mut response = self.0.get(url).call().map_err(describe)?;
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok()?.trim().parse().ok())
            .map(Duration::from_secs);
        let status = response.status().as_u16();
        let body = response.body_mut().with_config().limit(max_bytes);
        Ok(HttpResponse {
            status,
            retry_after,
            body: body.read_to_vec().map_err(describe)?,
        })
    }
}

/// Describes an error without the URL, which some variants quote and which can
/// hold an API key.
fn describe(error: Error) -> HttpError {
    HttpError::Network(match error {
        Error::BodyExceedsLimit(_) => return HttpError::TooLarge,
        Error::HostNotFound => "host not found".into(),
        Error::Timeout(_) => "timed out".into(),
        Error::Io(error) => error.to_string(),
        Error::Tls(_) | Error::Rustls(_) => "no secure connection could be made".into(),
        Error::RequireHttpsOnly(_) => "refused an insecure connection".into(),
        _ => "the request failed".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insecure_urls_are_refused_without_being_quoted() {
        let error = DesktopHttp::new().get("http://localhost/?api_key=SECRET", 1);
        let error = error.unwrap_err().to_string();
        assert!(error.contains("insecure"), "{error}");
        assert!(!error.contains("SECRET"));
    }
}
