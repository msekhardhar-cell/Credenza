//! Talking to a running mpv over its socket (ADR-0015, ADR-0039). Hub only listens: buttons
//! and menus are up to mpv, and stopping it to the supervisor.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use super::Watched;

/// How long mpv has to say the last things once it is gone. They are here already then.
const LAST_WORDS: Duration = Duration::from_millis(500);
/// How many seconds a video goes on before that is worth keeping.
const KEEP_EVERY: u32 = 10;

/// Follows what one mpv plays, for as long as this is here.
pub struct Viewing {
    watched: Receiver<Watched>,
    over: Arc<AtomicBool>,
    sieve: Sieve,
}

impl Viewing {
    /// Follows the mpv that listens at `socket`, or will soon. There is nothing to follow
    /// where mpv has no such sockets.
    pub fn start(socket: &Path) -> Option<Self> {
        let (sender, watched) = channel();
        let over = Arc::new(AtomicBool::new(false));
        let (socket, is_over) = (socket.to_owned(), over.clone());
        let listen = move || listen::listen(&socket, &is_over, &sender);
        let thread = std::thread::Builder::new().name("mpv".into());
        if let Err(error) = thread.spawn(listen) {
            tracing::error!(%error, "cannot follow what mpv plays");
            return None;
        }
        Some(Self {
            watched,
            over,
            sieve: Sieve::default(),
        })
    }

    /// How far videos were watched since the last time, where it is worth keeping.
    pub fn take(&mut self) -> Vec<Watched> {
        let watched = self.watched.try_iter();
        watched.flat_map(|one| self.sieve.take(one)).collect()
    }

    /// The rest, once mpv is gone.
    pub fn finish(mut self) -> Vec<Watched> {
        self.over.store(true, Ordering::Relaxed);
        let until = Instant::now() + LAST_WORDS;
        let mut kept = Vec::new();
        let left = || until.saturating_duration_since(Instant::now());
        while let Ok(one) = self.watched.recv_timeout(left()) {
            kept.extend(self.sieve.take(one));
        }
        kept.extend(self.sieve.rest());
        kept
    }
}

impl Drop for Viewing {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
    }
}

/// Leaves out most of what comes every second.
#[derive(Default)]
struct Sieve {
    /// What was let through last.
    kept: Option<Watched>,
    /// What came after that.
    latest: Option<Watched>,
}

impl Sieve {
    fn take(&mut self, one: Watched) -> Vec<Watched> {
        let is_other = |kept: &Watched| kept.path != one.path;
        let mut through = Vec::new();
        if self.kept.as_ref().is_some_and(is_other) {
            through.extend(self.rest());
        }
        let is_due = self.kept.as_ref().is_none_or(|kept| {
            is_other(kept)
                || kept.finished != one.finished
                || kept.position.abs_diff(one.position) >= KEEP_EVERY
        });
        if is_due {
            self.latest = None;
            self.kept = Some(one.clone());
            through.push(one);
        } else {
            self.latest = Some(one);
        }
        through
    }

    /// What has not been let through, if that is anything new.
    fn rest(&mut self) -> Option<Watched> {
        let latest = self.latest.take()?;
        (self.kept.as_ref() != Some(&latest)).then_some(latest)
    }
}

#[cfg(unix)]
mod listen {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::time::Duration;

    use crate::mpv::{Watch, Watched, observe};

    /// How long to wait for mpv before trying again.
    const RETRY_EVERY: Duration = Duration::from_millis(50);

    /// Tells `sender` what the mpv at `socket` plays, until that is gone or it `is_over`.
    pub fn listen(socket: &Path, is_over: &AtomicBool, sender: &Sender<Watched>) {
        let mut stream = loop {
            // What an earlier mpv left there refuses.
            match UnixStream::connect(socket) {
                Ok(stream) => break stream,
                Err(_) if is_over.load(Ordering::Relaxed) => return,
                Err(_) => std::thread::sleep(RETRY_EVERY),
            }
        };
        if let Err(error) = stream.write_all(observe().as_bytes()) {
            tracing::warn!(%error, "cannot ask mpv what it plays");
            return;
        }
        tracing::debug!("listening to mpv");
        let mut reader = BufReader::new(stream);
        let (mut watch, mut line) = (Watch::default(), Vec::new());
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => return,
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(%error, "mpv is not heard any more");
                    return;
                }
            }
            let watched = watch.take(&String::from_utf8_lossy(&line));
            if let Some(watched) = watched
                && sender.send(watched).is_err()
            {
                return;
            }
        }
    }
}

#[cfg(not(unix))]
mod listen {
    use std::path::Path;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::Sender;

    use crate::mpv::Watched;

    /// mpv listens on a named pipe here, which is not supported yet.
    pub fn listen(_: &Path, _: &AtomicBool, _: &Sender<Watched>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str, position: u32) -> Watched {
        Watched {
            path: path.into(),
            position,
            length: 100,
            finished: position >= 90,
        }
    }

    #[test]
    fn little_of_what_comes_is_kept() {
        let mut sieve = Sieve::default();
        let mut kept = |path: &str, position| {
            let kept = sieve.take(at(path, position)).into_iter();
            kept.map(|one| format!("{}{}", one.path.display(), one.position))
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(kept("a", 0), "a0");
        assert_eq!(kept("a", 9), "");
        assert_eq!(kept("a", 10), "a10");
        assert_eq!(kept("a", 11), "");
        assert_eq!(kept("a", 1), "", "nine back");
        assert_eq!(kept("a", 85), "a85");
        assert_eq!(kept("a", 90), "a90", "it is finished");
        assert_eq!(kept("a", 91), "");
        assert_eq!(kept("b", 0), "a91 b0");
        assert_eq!(kept("c", 0), "c0", "nothing is left of b");
        assert_eq!(kept("c", 5), "");
        assert_eq!(sieve.rest(), Some(at("c", 5)));
        assert_eq!(sieve.rest(), None);
    }

    #[cfg(unix)]
    #[test]
    fn mpv_is_heard_from_when_it_listens_until_it_is_gone() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixListener;

        let socket = std::env::temp_dir().join(format!("hub-mpv-test-{}", std::process::id()));
        let _ = std::fs::remove_file(&socket);
        // One that nobody listens at any more.
        drop(UnixListener::bind(&socket).unwrap());
        let viewing = Viewing::start(&socket).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::remove_file(&socket).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        let (mut stream, _) = listener.accept().unwrap();
        let mut asked = String::new();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        reader.read_line(&mut asked).unwrap();
        assert!(asked.contains("observe_property"));
        for (name, data) in [("path", "\"/a\""), ("duration", "100"), ("time-pos", "7")] {
            let line = format!(r#"{{"event":"property-change","name":"{name}","data":{data}}}"#);
            writeln!(stream, "{line}").unwrap();
        }
        drop((stream, reader));
        assert_eq!(viewing.finish(), [at("/a", 7)]);
        std::fs::remove_file(&socket).unwrap();
    }

    #[test]
    fn an_mpv_that_never_came_is_not_waited_for() {
        let viewing = Viewing::start(Path::new("/nonexistent/socket")).unwrap();
        let begun = Instant::now();
        assert_eq!(viewing.finish(), []);
        assert!(begun.elapsed() < LAST_WORDS);
    }
}
