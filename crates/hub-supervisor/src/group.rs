//! Players as a group of processes: what works on every Unix.
//!
//! A player and everything it starts are in one group, unless a process leaves it on
//! purpose, as a daemon does. Such a process is not followed.

use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use hub_traits::{Ended, LaunchError, LaunchPlan, Report, Reporter};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process_group, test_kill_process_group};

use crate::pipe::{self, QUIT_WITHIN, Talk};
use crate::{Event, GRACE, scripts};

/// How often to look whether it is over: the system does not tell when a group is empty.
const CHECK_EVERY: Duration = Duration::from_millis(100);

/// The file to run for `program`, which is looked for as a shell would.
pub(crate) fn find(program: &Path) -> Option<PathBuf> {
    let is_program = |path: &PathBuf| {
        let metadata = path.metadata();
        metadata.is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
    };
    if program.components().count() > 1 {
        let program = std::path::absolute(program).ok()?;
        return Some(program).filter(is_program);
    }
    let path = std::env::var_os("PATH")?;
    let mut places = std::env::split_paths(&path).map(|dir| dir.join(program));
    let found = places.find(is_program)?;
    std::path::absolute(found).ok()
}

/// Runs `program` as `plan` says until it and everything it has started is over.
pub(crate) fn run(
    program: &Path,
    plan: &LaunchPlan,
    (events, sender): (&Receiver<Event>, &Sender<Event>),
    report: &Reporter,
) {
    // The one after the end is also for what the one before has begun.
    if let Err(error) = scripts::before(plan) {
        scripts::ended(plan);
        return report(Report::Failed(error));
    }
    let mut command = Command::new(program);
    command
        .args(plan.args_slice())
        .envs(plan.env_slice().iter().cloned())
        .stdin(Stdio::null())
        .process_group(0);
    if let Some(folder) = plan.working_folder() {
        command.current_dir(folder);
    }
    let spawned = pipe::open(plan, sender).and_then(|(talk, ends)| {
        if let Some(ends) = ends {
            command.stdin(ends.input).stdout(ends.output);
        }
        Ok((command.spawn()?, talk))
    });
    // It has the ends of the player, which are to be closed with that.
    drop(command);
    let (mut child, mut talk) = match spawned {
        Ok(started) => started,
        Err(error) => {
            scripts::ended(plan);
            return report(Report::Failed(LaunchError::Spawn(error.to_string())));
        }
    };
    let group = Pid::from_child(&child);
    tracing::info!(group = group.as_raw_nonzero(), "player started");
    report(Report::Running {
        ticket: ticket(group),
    });
    scripts::started(plan);
    let first = || first_ended(&mut child);
    let ended = follow(group, (events, &mut talk), report, first);
    talk.finish(events, report);
    scripts::ended(plan);
    report(Report::Ended(ended));
}

/// What tells tickets of this kind from others.
#[cfg(target_os = "linux")]
const KIND: &str = "processes";

/// What the player that began `group` can be found by: a number alone would soon be that of
/// something else.
#[cfg(target_os = "linux")]
fn ticket(group: Pid) -> String {
    let pid = group.as_raw_nonzero();
    match (boot(), started(group)) {
        (Some(boot), Some(started)) => format!("{KIND} {boot} {pid} {started}"),
        // It is over already.
        _ => String::new(),
    }
}

/// Only Linux says when a process was started.
#[cfg(not(target_os = "linux"))]
fn ticket(_: Pid) -> String {
    String::new()
}

/// What tells this run of the system from others.
#[cfg(target_os = "linux")]
fn boot() -> Option<String> {
    let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(id.trim().into())
}

/// When a process was started, in ticks since the system was, or `None` if it is over.
#[cfg(target_os = "linux")]
fn started(process: Pid) -> Option<u64> {
    let stat = std::fs::read(format!("/proc/{}/stat", process.as_raw_nonzero())).ok()?;
    started_in(&String::from_utf8_lossy(&stat))
}

/// The same from what `/proc` has about it.
#[cfg(target_os = "linux")]
fn started_in(stat: &str) -> Option<u64> {
    // The name comes before, in parentheses, with anything in it.
    let (_, fields) = stat.rsplit_once(')')?;
    let mut fields = fields.split_whitespace();
    let state = fields.next()?;
    if state == "Z" {
        return None;
    }
    fields.nth(18)?.parse().ok()
}

/// A player of a Hub that is gone.
#[cfg(target_os = "linux")]
pub(crate) struct Orphan {
    group: Pid,
    started: u64,
    ticket: String,
}

#[cfg(target_os = "linux")]
impl Orphan {
    /// The one with this ticket, if it still runs.
    pub(crate) fn find(ticket: &str) -> Option<Self> {
        let mut parts = ticket.split(' ');
        if parts.next() != Some(KIND) || parts.next() != boot().as_deref() {
            return None;
        }
        let orphan = Self {
            group: Pid::from_raw(parts.next()?.parse().ok()?)?,
            started: parts.next()?.parse().ok()?,
            ticket: ticket.into(),
        };
        orphan.runs().then_some(orphan)
    }

    fn runs(&self) -> bool {
        started(self.group) == Some(self.started)
    }

    /// Follows it until everything it has started is over.
    pub(crate) fn run(&self, events: &Receiver<Event>, report: &Reporter) {
        report(Report::Running {
            ticket: self.ticket.clone(),
        });
        // Only its parent is told how it ended.
        let first = || (!self.runs()).then_some(Ended::Unknown);
        report(Report::Ended(follow(
            self.group,
            (events, &mut Talk::default()),
            report,
            first,
        )));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_process_can_have_any_name() {
        let stat = |state| {
            format!("7 (a) R (b c) {state} 1 7 7 0 -1 4 0 0 0 0 0 0 0 0 20 0 1 0 98765 1 2")
        };
        assert_eq!(started_in(&stat("S")), Some(98765));
        assert_eq!(started_in(&stat("Z")), None);
        assert_eq!(started_in(""), None);
    }
}

/// How the first process of a player ended, if it has.
fn first_ended(child: &mut Child) -> Option<Ended> {
    match child.try_wait() {
        Ok(status) => status.map(|status| match (status.code(), status.signal()) {
            (Some(code), _) => Ended::Exited(code),
            (None, Some(signal)) => Ended::Crashed(signal),
            (None, None) => Ended::Unknown,
        }),
        Err(error) => {
            tracing::error!(%error, "cannot follow the player");
            Some(Ended::Unknown)
        }
    }
}

/// Waits until `group` is empty, and stops it when `events` say so. `first` says how the
/// process that began it ended, once it has.
fn follow(
    group: Pid,
    (events, talk): (&Receiver<Event>, &mut Talk),
    report: &Reporter,
    mut first: impl FnMut() -> Option<Ended>,
) -> Ended {
    let mut first_ended = None;
    // When it was asked over its input, and when by a signal.
    let mut asked: Option<Instant> = None;
    let mut stopped: Option<Instant> = None;
    loop {
        // Before asking for the group, which it is in until it was waited for.
        first_ended = first_ended.or_else(&mut first);
        if let Some(ended) = first_ended
            && test_kill_process_group(group) == Err(Errno::SRCH)
        {
            return stopped.or(asked).map_or(ended, |_| Ended::Stopped);
        }
        if asked.is_some_and(|since| since.elapsed() >= QUIT_WITHIN) && stopped.is_none() {
            stopped = Some(Instant::now());
            signal(group, Signal::TERM);
        }
        if stopped.is_some_and(|since| since.elapsed() >= GRACE) {
            signal(group, Signal::KILL);
        }
        match events.recv_timeout(CHECK_EVERY) {
            Ok(Event::Said(line)) => report(Report::Said(line)),
            Ok(Event::Say(line)) => talk.say(line),
            Ok(Event::Silent) => talk.silent(),
            Ok(Event::Hold(held)) => {
                signal(group, if held { Signal::STOP } else { Signal::CONT });
            }
            Ok(Event::Stop) if asked.or(stopped).is_some() => {}
            Ok(Event::Stop) if talk.quit() => asked = Some(Instant::now()),
            Ok(Event::Stop) => {
                stopped = Some(Instant::now());
                signal(group, Signal::TERM);
                // One that is held would not hear it.
                signal(group, Signal::CONT);
            }
            #[cfg(target_os = "linux")]
            Ok(Event::Changed) => {}
            Err(RecvTimeoutError::Timeout) => {}
            // Nobody can stop it any more, which is up to them.
            Err(RecvTimeoutError::Disconnected) => std::thread::sleep(CHECK_EVERY),
        }
    }
}

fn signal(group: Pid, signal: Signal) {
    match kill_process_group(group, signal) {
        // Gone meanwhile.
        Ok(()) | Err(Errno::SRCH) => {}
        Err(error) => tracing::error!(%error, ?signal, "cannot stop the player"),
    }
}
