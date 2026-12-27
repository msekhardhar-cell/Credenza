//! The `comic-reader` — what to start for a comic, and how far it was read (ADR-0014, ADR-0036).
//!
//! Its command line is described in `docs/COMIC_READER.md`, and what it says in `docs/PIPE.md`.

mod launch;
mod reader;
mod said;

pub use hub_pipe::comic::Progress;
pub use reader::ComicReader;
pub use said::{reached, read};

/// The file name of the reader, without what the platform adds to it.
pub const PROGRAM: &str = "comic-reader";
