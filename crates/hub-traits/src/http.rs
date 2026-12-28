//! Fetching over the network.

use std::io::Read;
use std::time::Duration;

use thiserror::Error;

/// Why no response could be obtained.
///
/// Deliberately says nothing about the URL, which can hold an API key.
#[derive(Clone, PartialEq, Eq, Debug, Error)]
pub enum HttpError {
    /// The body is larger than the caller accepts.
    #[error("the response is too large")]
    TooLarge,
    /// The server could not be reached, or the exchange broke down.
    #[error("network error: {0}")]
    Network(String),
}

/// A response, whatever its status.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HttpResponse {
    /// The status code.
    pub status: u16,
    /// How long the server asked to be left alone.
    pub retry_after: Option<Duration>,
    /// The body, decompressed.
    pub body: Vec<u8>,
}

/// An HTTP client. Requests block, so they belong on a background thread.
pub trait HttpClient: Send + Sync {
    /// Gets `url`, following redirects, accepting at most `max_bytes` of body.
    /// An error status is a response, not an `Err`.
    fn get(&self, url: &str, max_bytes: u64) -> Result<HttpResponse, HttpError>;
}

/// Downloads large files that whoever asks can check. Reading blocks, so it belongs on a
/// background thread.
pub trait Downloads: Send + Sync {
    /// Opens the file at `url` to be read, of which there are at most `max_bytes`. It may take as
    /// long as it does, but not stand still. An error status is an `Err` here.
    ///
    /// Unlike [`HttpClient`], this may go without encryption where `url` does: whoever asks has to
    /// know the checksum of the file.
    fn open(&self, url: &str, max_bytes: u64) -> Result<Box<dyn Read>, HttpError>;
}
