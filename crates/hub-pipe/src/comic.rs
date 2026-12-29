//! What Hub asks the `comic-reader` for, and what that says.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What Hub asks the reader for.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Asked {
    /// Something of Hub is over the window, or not any more. Gamepads are not for the reader until
    /// then, which hears them all the same.
    Aside { on: bool },
    /// Whether the pages have only a part of the window, with what the reader has around them
    /// (ADR-0090).
    Decorated { on: bool },
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Said {
    /// So far a comic was read.
    Progress(Progress),
}

/// How far a comic was read.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Progress {
    /// The comic. Not always the one the reader was started with: it goes on to the next.
    pub path: PathBuf,
    /// The page that was showing, counted from 1.
    pub page: u32,
    /// How many there are.
    pub pages: u32,
    /// Whether the last one was seen.
    pub finished: bool,
    /// When that was, in seconds since the Unix epoch.
    pub time: i64,
}
