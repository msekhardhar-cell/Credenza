//! The `comic-reader` — what to start for a comic, and how far it was read (ADR-0014, ADR-0036).
//!
//! Its command line is described in `wiki/Comics.md`, and what it says in `crates/hub-pipe/README.md`.

mod launch;
mod reader;
mod said;

pub use hub_pipe::comic::Progress;
pub use reader::ComicReader;
pub use said::{reached, read};

/// The line that tells the reader that something of Hub is over its window, or not any more.
pub fn aside(on: bool) -> Option<String> {
    hub_pipe::line(&hub_pipe::comic::Asked::Aside { on })
}

/// The line that has the pages in a part of the window, with something around them, or not.
pub fn decorated(on: bool) -> Option<String> {
    hub_pipe::line(&hub_pipe::comic::Asked::Decorated { on })
}

/// The file name of the reader, without what the platform adds to it.
pub const PROGRAM: &str = "comic-reader";

#[cfg(test)]
mod tests {
    #[test]
    fn the_reader_is_told_to_wait() {
        let line = r#"{"jsonrpc":"2.0","method":"aside","params":{"on":true}}"#;
        assert_eq!(super::aside(true).as_deref(), Some(line));
    }
}
