//! The console that Hub was started on, where there is no desktop (ADR-0097). What is written there
//! meanwhile would all be seen once Hub has ended, so it goes to the journal.

use std::io::{self, IsTerminal};
use std::os::fd::OwnedFd;

/// While this is here, the journal has what is written to the console: the log, and what libraries say.
pub struct Quiet {
    output: OwnedFd,
    error: OwnedFd,
}

impl Quiet {
    /// Begins with it. Nothing changes for what does not lead to a console.
    pub fn begin() -> io::Result<Option<Self>> {
        let (output, error) = (io::stdout(), io::stderr());
        if !output.is_terminal() || !error.is_terminal() {
            return Ok(None);
        }
        let journal = journal::open()?;
        let before = Self {
            output: rustix::io::dup(&output)?,
            error: rustix::io::dup(&error)?,
        };
        rustix::stdio::dup2_stdout(&journal)?;
        rustix::stdio::dup2_stderr(&journal)?;
        Ok(Some(before))
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        // There is nobody to be told if this fails.
        let _ = rustix::stdio::dup2_stdout(&self.output);
        let _ = rustix::stdio::dup2_stderr(&self.error);
    }
}

mod journal {
    use std::io::{self, Write};
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;

    /// Where it takes lines.
    const SOCKET: &str = "/run/systemd/journal/stdout";
    /// What it wants to know first, a line for each: the name to find the log by, no unit, that all is
    /// information (6) with no other level in front of a line, and not to pass it on to the syslog, the
    /// kernel or a console. As `sd_journal_stream_fd` does it.
    const ABOUT: &str = "credenza\n\n6\n0\n0\n0\n0\n";

    /// Whatever is written to this is in the journal, line by line.
    pub fn open() -> io::Result<UnixStream> {
        let mut stream = UnixStream::connect(SOCKET)?;
        stream.shutdown(Shutdown::Read)?;
        stream.write_all(ABOUT.as_bytes())?;
        Ok(stream)
    }
}
