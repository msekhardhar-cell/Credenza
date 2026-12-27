//! The standard input and output of a player that speaks to Hub (ADR-0075).
//!
//! Here these are lines and nothing more: what they say is up to others.

use std::io::{self, BufRead, BufReader, PipeReader, PipeWriter, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use hub_traits::{LaunchPlan, Report, Reporter};

use crate::Event;

/// How long a player gets to end once it was asked over its input.
pub(crate) const QUIT_WITHIN: Duration = Duration::from_secs(3);

/// How long to wait for the last lines once a player is over. They are there already, unless
/// something that is not followed has the output, too.
const REST_WITHIN: Duration = Duration::from_secs(1);

/// What the player gets as its standard input and output.
pub(crate) struct Ends {
    pub input: PipeReader,
    pub output: PipeWriter,
}

/// Hub's side of it. There is one for every player, but most have no pipe.
#[derive(Default)]
pub(crate) struct Talk {
    /// Where to say something, until the player was asked to end.
    lines: Option<Sender<String>>,
    /// What asks it to.
    quit: String,
    /// Whether there can be more to hear.
    hears: bool,
}

/// Makes the pipe that `plan` asks for, if it does. What the player says comes as `events`.
pub(crate) fn open(plan: &LaunchPlan, events: &Sender<Event>) -> io::Result<(Talk, Option<Ends>)> {
    let Some(quit) = plan.pipe() else {
        return Ok((Talk::default(), None));
    };
    let (input, to_player) = io::pipe()?;
    let (from_player, output) = io::pipe()?;
    let events = events.clone();
    let listen = move || {
        for line in BufReader::new(from_player).split(b'\n') {
            let Ok(line) = line else { break };
            let line = String::from_utf8_lossy(&line).into_owned();
            if events.send(Event::Said(line)).is_err() {
                return;
            }
        }
        let _ = events.send(Event::Silent);
    };
    let thread = std::thread::Builder::new().name("player-says".into());
    thread.spawn(listen)?;
    let (lines, waiting) = channel();
    let thread = std::thread::Builder::new().name("to-player".into());
    // A player that hangs reads nothing, and is to be stopped nevertheless.
    thread.spawn(move || write(to_player, &waiting))?;
    let talk = Talk {
        lines: Some(lines),
        quit: quit.into(),
        hears: true,
    };
    Ok((talk, Some(Ends { input, output })))
}

/// Says all `lines` to the player.
fn write(mut to_player: PipeWriter, lines: &Receiver<String>) {
    for line in lines {
        if let Err(error) = to_player.write_all(format!("{line}\n").as_bytes()) {
            tracing::info!(%error, "the player does not listen");
            return;
        }
    }
}

impl Talk {
    /// Says a `line` to the player, if it listens.
    pub(crate) fn say(&self, line: String) {
        let lines = self.lines.as_ref();
        if lines.is_none_or(|lines| lines.send(line).is_err()) {
            tracing::debug!("nobody listens");
        }
    }

    /// Asks the player to end. Returns whether it may do so: not without a pipe, if it does not
    /// listen, or if it was asked already.
    pub(crate) fn quit(&mut self) -> bool {
        // Nothing is said after that.
        let lines = self.lines.take();
        lines.is_some_and(|lines| lines.send(std::mem::take(&mut self.quit)).is_ok())
    }

    /// Takes in that there is nothing more to hear.
    pub(crate) fn silent(&mut self) {
        self.hears = false;
    }

    /// Reports what the player said last. To be called when it is over, before that is reported.
    pub(crate) fn finish(&mut self, events: &Receiver<Event>, report: &Reporter) {
        let until = Instant::now() + REST_WITHIN;
        while self.hears {
            match events.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Event::Said(line)) => report(Report::Said(line)),
                Ok(Event::Silent) => self.silent(),
                Ok(_) => {}
                Err(_) => {
                    tracing::warn!("the output of the player is still open");
                    return;
                }
            }
        }
    }
}
