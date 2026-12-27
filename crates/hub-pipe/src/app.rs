//! The side of a program that Hub started.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::Builder;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::message::{self, Common, PROTOCOL, line};

/// How long to wait at the end until everything is said: Hub may hang.
const SAID_WITHIN: Duration = Duration::from_secs(1);

/// What a program hears of Hub.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Heard<T> {
    /// Hub asks for something.
    Asked(T),
    /// The program is to end. Nothing comes after that.
    Quit,
    /// Hub itself is gone. Nothing comes after that, and what is said is lost.
    Gone,
}

/// Speaks to Hub. When this is dropped, it waits a moment until everything is said.
pub struct Pipe {
    /// Nothing once somebody listens.
    input: Option<Input>,
    /// Nothing once there is no more to say.
    lines: Option<Sender<String>>,
    /// Is disconnected once everything is said.
    said: Receiver<()>,
}

impl Pipe {
    /// Takes the standard input and output for speaking to Hub, and says that the program is
    /// ready. From then on, what anything else in the program prints goes to the standard error,
    /// and programs it starts get neither. To be called before there is any other output.
    pub fn open() -> io::Result<Self> {
        let (input, mut output) = take()?;
        let (lines, waiting) = channel::<String>();
        let (saying, said) = channel::<()>();
        // On a thread, as a pipe can be full.
        Builder::new().name("to-hub".into()).spawn(move || {
            let _saying = saying;
            for mut line in waiting {
                line.push('\n');
                // In one piece, as Hub may stop the program at any time.
                if let Err(error) = output.write_all(line.as_bytes()) {
                    tracing::info!(%error, "Hub does not listen any more");
                    return;
                }
            }
        })?;
        let pipe = Self {
            input: Some(input),
            lines: Some(lines),
            said,
        };
        pipe.say(&Common::Ready { protocol: PROTOCOL });
        Ok(pipe)
    }

    /// Has `hear` called on another thread with what Hub says, also with what it has said
    /// already. To be called once the program can do what it is asked for.
    pub fn listen<T: DeserializeOwned>(
        &mut self,
        mut hear: impl FnMut(Heard<T>) + Send + 'static,
    ) -> io::Result<()> {
        let Some(input) = self.input.take() else {
            return Ok(());
        };
        Builder::new().name("hub-says".into()).spawn(move || {
            for line in BufReader::new(input).split(b'\n') {
                let line = match line {
                    Ok(line) => line,
                    Err(error) => {
                        tracing::warn!(%error, "Hub cannot be heard any more");
                        break;
                    }
                };
                match message::hear(&String::from_utf8_lossy(&line)) {
                    Some(Heard::Quit) => return hear(Heard::Quit),
                    Some(heard) => hear(heard),
                    None => {}
                }
            }
            tracing::info!("Hub is gone");
            hear(Heard::Gone);
        })?;
        Ok(())
    }

    /// Says a `message`. Returns at once.
    pub fn say(&self, message: &impl Serialize) {
        if let (Some(lines), Some(line)) = (&self.lines, line(message)) {
            // Nobody listens once Hub is gone.
            let _ = lines.send(line);
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        self.lines = None;
        // Nothing is ever sent, so this is only about the time.
        if self.said.recv_timeout(SAID_WITHIN) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            tracing::warn!("Hub does not listen");
        }
    }
}

type Input = Box<dyn Read + Send>;
type Ends = (Input, Box<dyn Write + Send>);

/// The standard input and output, which nothing else has any more.
#[cfg(unix)]
fn take() -> io::Result<Ends> {
    use std::fs::File;
    use std::os::fd::AsFd;

    // Programs that are started do not get these copies.
    let input = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let output = File::from(io::stdout().as_fd().try_clone_to_owned()?);
    rustix::stdio::dup2_stdin(File::open("/dev/null")?)?;
    rustix::stdio::dup2_stdout(io::stderr())?;
    Ok((Box::new(input), Box::new(output)))
}

/// The standard input and output. Here others can still use them.
#[cfg(not(unix))]
fn take() -> io::Result<Ends> {
    Ok((Box::new(io::stdin()), Box::new(io::stdout())))
}
