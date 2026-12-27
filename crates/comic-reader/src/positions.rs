//! Telling Hub how far comics were read (ADR-0075): as pages are turned, and all there is.

use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use hub_pipe::comic::{Progress as Reached, Said};

use crate::store::{Progress, Store};

/// The time, in seconds since the Unix epoch.
pub fn now() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_secs().cast_signed())
}

/// What there is to say about `comic`, which was read so far at a `time`.
pub fn said(comic: &Path, progress: Progress, time: i64) -> Said {
    let number = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
    Said::Progress(Reached {
        path: comic.into(),
        page: number(progress.page),
        pages: number(progress.pages),
        finished: progress.finished,
        time,
    })
}

/// Writes all that is remembered in `store` to `output`, but for what an older reader had
/// remembered without a time.
fn write_all(store: &Store, mut output: impl Write) -> Result<()> {
    for (comic, kept) in store.positions() {
        let Some(time) = kept.time else { continue };
        if let Some(line) = hub_pipe::line(&said(comic.as_ref(), kept.progress, time)) {
            writeln!(output, "{line}").context("nobody listens")?;
        }
    }
    Ok(())
}

/// Writes how far each comic was read to the standard output.
pub fn list() -> Result<()> {
    write_all(&Store::of_user()?, std::io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn what_has_a_time_is_listed() {
        let dir = TempDir::new("listed");
        let old = r#"{"/c/old.cbz": {"page": 2, "pages": 9, "finished": false}}"#;
        std::fs::write(dir.path().join("positions.json"), old).unwrap();
        let store = Store::at(dir.path());
        assert_eq!(store.page(Path::new("/c/old.cbz")), 1);
        let progress = Progress {
            page: 4,
            pages: 4,
            finished: true,
        };
        let comic = Path::new("/c/Một \"1\".cbz");
        store.save_progress(comic, progress, 77).unwrap();
        let mut lines = Vec::new();
        write_all(&store, &mut lines).unwrap();
        let lines = String::from_utf8(lines).unwrap();
        let read: Vec<Said> = lines.lines().filter_map(hub_pipe::read).collect();
        assert_eq!(read, [said(comic, progress, 77)]);
    }
}
