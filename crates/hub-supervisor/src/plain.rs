//! Players on systems without groups of processes. Only the process that was started is
//! followed and stopped, not what it starts itself. Not tried on Windows yet.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use hub_traits::{Ended, LaunchError, LaunchPlan, Report, Reporter};

use crate::pipe::{self, QUIT_WITHIN, Talk};
use crate::{Event, scripts};

/// How often to look whether it is over.
const CHECK_EVERY: Duration = Duration::from_millis(100);

/// The system looks for `program` itself.
pub(crate) fn find(program: &Path) -> Option<PathBuf> {
    Some(program.into())
}

/// Runs `program` as `plan` says until it is over.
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
        .stdin(Stdio::null());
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
            return report(Report::Failed(match error.kind() {
                ErrorKind::NotFound => LaunchError::NotFound(program.into()),
                _ => LaunchError::Spawn(error.to_string()),
            }));
        }
    };
    // Nothing here can be found again.
    report(Report::Running {
        ticket: String::new(),
    });
    scripts::started(plan);
    let ended = follow(&mut child, (events, &mut talk), report);
    talk.finish(events, report);
    scripts::ended(plan);
    report(Report::Ended(ended));
}

/// Waits until `child` is over, and stops it when `events` say so.
fn follow(
    child: &mut Child,
    (events, talk): (&Receiver<Event>, &mut Talk),
    report: &Reporter,
) -> Ended {
    // When it was asked over its input.
    let mut asked: Option<Instant> = None;
    let mut stopped = false;
    loop {
        match child.try_wait() {
            Ok(None) => {}
            _ if stopped || asked.is_some() => return Ended::Stopped,
            Ok(Some(status)) => return status.code().map_or(Ended::Unknown, Ended::Exited),
            Err(error) => {
                tracing::error!(%error, "cannot follow the player");
                return Ended::Unknown;
            }
        }
        let kill = match events.recv_timeout(CHECK_EVERY) {
            Ok(Event::Said(line)) => {
                report(Report::Said(line));
                false
            }
            Ok(Event::Say(line)) => {
                talk.say(line);
                false
            }
            Ok(Event::Silent) => {
                talk.silent();
                false
            }
            // Not possible here.
            Ok(Event::Hold(_)) => false,
            Ok(Event::Stop) if asked.is_some() => false,
            Ok(Event::Stop) if talk.quit() => {
                asked = Some(Instant::now());
                false
            }
            Ok(Event::Stop) => true,
            Err(_) => false,
        };
        if !stopped && (kill || asked.is_some_and(|since| since.elapsed() >= QUIT_WITHIN)) {
            stopped = true;
            if let Err(error) = child.kill() {
                tracing::error!(%error, "cannot stop the player");
            }
        }
    }
}
