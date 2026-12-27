//! Pictures and videos of the screen that the user made (ADR-0064).

use std::path::PathBuf;

/// One of them. Its file is all there is: nothing about it is stored.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Capture {
    pub path: PathBuf,
    pub is_video: bool,
    /// What it shows.
    pub title: String,
    /// The day and the time it was made, as they are shown.
    pub day: String,
    pub time: String,
    /// The picture itself, or one of the video if there is any.
    pub cover: Option<PathBuf>,
}
