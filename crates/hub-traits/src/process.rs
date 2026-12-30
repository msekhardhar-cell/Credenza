//! The supervisor port: hand off to an external player and keep track of it.
//!
//! This is the heart of the launcher model (ADR-0012). A library item resolves
//! to a [`LaunchPlan`] — a program and its arguments — and the platform is asked to
//! [`start`](Supervisor::start) it. A player is more than one process: it is over when
//! everything it started is (ADR-0015). Meanwhile Hub's window goes on behind it, so
//! nothing here blocks, and what happens is reported.
//!
//! Building the plan is pure domain logic and lives off the adapter, in `hub-players`:
//! it resolves a ROM + system to a RetroArch [`LaunchPlan`], and does the same for
//! what the other players play. Starting the process is the job of `hub-supervisor`, behind this port.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use thiserror::Error;

/// A fully resolved external-player invocation: the program to run and its
/// arguments, in order.
///
/// Both the program path and the arguments are `OsString`, because content
/// paths (ROMs, videos) are not guaranteed to be valid UTF-8 on every target.
/// Players are driven through flags, files those name, and variables. Only a program that
/// looks for its own files where it is started needs a [folder](Self::working_folder) for that.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LaunchPlan {
    program: PathBuf,
    args: Vec<OsString>,
    folders: Vec<PathBuf>,
    files: Vec<(PathBuf, String)>,
    env: Vec<(String, String)>,
    scripts: Scripts,
    of_system: bool,
    pipe: Option<String>,
    ends_with: Option<String>,
    working_folder: Option<PathBuf>,
}

/// What else a [`LaunchPlan`] runs, each a command for the shell with the same environment.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Scripts {
    /// Runs to its end before the program starts. If it fails, that does not start at all.
    pub before: Option<String>,
    /// Runs once the program has started.
    pub started: Option<String>,
    /// Runs when everything the program started is over, also if Hub is not there any more. The
    /// player ends with it.
    pub ended: Option<String>,
}

impl LaunchPlan {
    /// A plan that runs `program` with no arguments.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            folders: Vec::new(),
            files: Vec::new(),
            env: Vec::new(),
            scripts: Scripts::default(),
            of_system: false,
            pipe: None,
            ends_with: None,
            working_folder: None,
        }
    }

    /// Says that the program is one the user has on the system, and none that comes with Hub or
    /// that Hub installed. In a sandbox these are not in the same place (ADR-0072). It has to be
    /// named by its whole path.
    #[must_use]
    pub fn of_system(mut self) -> Self {
        self.of_system = true;
        self
    }

    /// Whether the program is one of the [system](Self::of_system).
    pub fn is_of_system(&self) -> bool {
        self.of_system
    }

    /// Says that the program speaks with Hub in lines, over its standard input and output. The line
    /// `quit` asks it to end.
    #[must_use]
    pub fn piped(mut self, quit: impl Into<String>) -> Self {
        self.pipe = Some(quit.into());
        self
    }

    /// The line that asks the program to end, if it is one that [listens](Self::piped).
    pub fn pipe(&self) -> Option<&str> {
        self.pipe.as_deref()
    }

    /// Has the program end as soon as this `unit` of systemd does, if systemd starts it.
    #[must_use]
    pub fn ends_with(mut self, unit: impl Into<String>) -> Self {
        self.ends_with = Some(unit.into());
        self
    }

    /// The unit of systemd that the program [ends with](Self::ends_with).
    pub fn last_unit(&self) -> Option<&str> {
        self.ends_with.as_deref()
    }

    /// Starts the program, and the scripts around it, in the folder at `path` rather than in that
    /// of Hub.
    #[must_use]
    pub fn in_folder(mut self, path: impl Into<PathBuf>) -> Self {
        self.working_folder = Some(path.into());
        self
    }

    /// The folder to start in, if it is not that of Hub.
    pub fn working_folder(&self) -> Option<&Path> {
        self.working_folder.as_deref()
    }

    /// Appends one argument, returning the plan for chaining.
    #[must_use]
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Appends several arguments in order, returning the plan for chaining.
    #[must_use]
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Has `program` started instead, which starts this one: with `args`, and after them the
    /// program of this plan with its own. All else stays as it is.
    #[must_use]
    pub fn started_by<I, S>(mut self, program: impl Into<PathBuf>, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        let own = std::mem::replace(&mut self.program, program.into());
        let args = args.into_iter().map(Into::into);
        let args = args.chain([own.into_os_string()]);
        self.args = args.chain(std::mem::take(&mut self.args)).collect();
        self
    }

    /// Has the folder at `path` created before the start, with those it is in, unless it is
    /// there. For a program that would use another one instead.
    #[must_use]
    pub fn folder(mut self, path: impl Into<PathBuf>) -> Self {
        self.folders.push(path.into());
        self
    }

    /// Has `contents` written to the file at `path` before the start, in place of
    /// what was there. For settings the program takes from a file only.
    #[must_use]
    pub fn file(mut self, path: impl Into<PathBuf>, contents: impl Into<String>) -> Self {
        self.files.push((path.into(), contents.into()));
        self
    }

    /// Sets a variable of the environment, over that of Hub, which the program gets
    /// otherwise.
    #[must_use]
    pub fn env(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }

    /// Has `scripts` run around the program.
    #[must_use]
    pub fn scripts(mut self, scripts: Scripts) -> Self {
        self.scripts = scripts;
        self
    }

    /// What runs around the program.
    pub fn own_scripts(&self) -> &Scripts {
        &self.scripts
    }

    /// The variables that are other than for Hub.
    pub fn env_slice(&self) -> &[(String, String)] {
        &self.env
    }

    /// The folders to create before the start, and before the files.
    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }

    /// The files to write before the start.
    pub fn files(&self) -> &[(PathBuf, String)] {
        &self.files
    }

    /// The program to run.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The arguments, in order.
    pub fn args_slice(&self) -> &[OsString] {
        &self.args
    }
}

/// How a player came to its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ended {
    /// It exited with this code, by itself or because the user left it.
    Exited(i32),
    /// This signal ended it, which Hub had not sent.
    Crashed(i32),
    /// Hub stopped it.
    Stopped,
    /// It is gone, and nothing says how.
    Unknown,
}

/// What a [`Supervisor`] has to say about a player: first that it runs and later how it
/// ended, or only that it could not be started. Between or before these comes what the player
/// says itself, but nothing after its end.
#[derive(Debug)]
pub enum Report {
    /// It runs.
    Running {
        /// The unit of systemd that it is, if systemd started it.
        unit: Option<String>,
    },
    /// It wrote this line, if its plan is a [piped](LaunchPlan::piped) one.
    Said(String),
    /// It is over, with everything it had started.
    Ended(Ended),
    /// It never ran.
    Failed(LaunchError),
}

/// Whom to tell. Called on another thread than the one that started the player.
pub type Reporter = Box<dyn Fn(Report) + Send>;

/// Why a launch could not happen — the process never ran.
///
/// Distinct from an [`Ended`], so the UI can tell "RetroArch is not
/// installed" apart from "the game crashed". The messages are platform-neutral
/// strings so this port carries no OS-specific error type across the boundary.
#[derive(Debug, Error)]
pub enum LaunchError {
    /// The program could not be found (e.g. RetroArch or mpv is not installed,
    /// or the path is wrong).
    #[error("external player not found: {}", .0.display())]
    NotFound(PathBuf),

    /// The program exists but could not be spawned or waited on. The string is
    /// a human-readable description of the underlying platform error.
    #[error("failed to launch external player: {0}")]
    Spawn(String),

    /// The [`Scripts::before`] of the plan failed, so the program was not started.
    #[error("the script before the start failed")]
    Script,
}

/// Starts external players and keeps track of them (ADR-0015).
pub trait Supervisor {
    /// Writes the `plan`'s files and starts its program. Returns at once; `report` is told
    /// what comes of it.
    ///
    /// Letting go of input and audio before, and taking them back after, is up to the caller.
    fn start(&self, plan: &LaunchPlan, report: Reporter) -> Box<dyn Running>;
}

/// A player that was started. It goes on when this is dropped.
pub trait Running {
    /// Asks it to exit, over its input if it listens there, with everything it has started, and
    /// ends what has not after a while.
    /// Returns at once; the [`Report`] of its end follows.
    fn stop(&self);

    /// Holds it where it is, with everything it has started, or lets it go on. Held, it neither
    /// draws nor plays nor takes input. Returns at once.
    fn hold(&self, held: bool);

    /// Says this `line` to it, if its plan is a [piped](LaunchPlan::piped) one: once it runs, and
    /// after what was said before. Returns at once.
    fn say(&self, line: String);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_builder_preserves_program_and_argument_order() {
        let plan = LaunchPlan::new("/usr/bin/mpv")
            .arg("--fullscreen")
            .args(["--save-position-on-quit", "/videos/movie.mkv"]);

        assert_eq!(plan.program(), Path::new("/usr/bin/mpv"));
        assert_eq!(
            plan.args_slice(),
            &[
                OsString::from("--fullscreen"),
                OsString::from("--save-position-on-quit"),
                OsString::from("/videos/movie.mkv"),
            ]
        );
    }
}
