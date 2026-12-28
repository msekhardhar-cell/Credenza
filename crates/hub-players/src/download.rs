//! What is downloaded. Hub knows the files of players beforehand, so what comes is what was tried
//! (ADR-0081).

/// A file to download, which is always the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Download<'a> {
    /// Where it is. This may be without encryption, as the checksum is known.
    pub url: &'a str,
    /// Its SHA-256 checksum, in lowercase hexadecimal digits.
    pub sha256: &'a str,
    /// How large it is, in bytes.
    pub size: u64,
}
