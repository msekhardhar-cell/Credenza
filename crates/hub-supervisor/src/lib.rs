//! `hub-supervisor` — external players, from their start to their end (ADR-0015, ADR-0035).
//!
//! A [`PlayerSupervisor`] starts a player on a thread of its own, which follows it until the
//! last process of it is gone and reports that. Players are not tied to Hub: they go on when
//! it ends.

#![forbid(unsafe_code)]

#[cfg(unix)]
mod group;
mod pipe;
#[cfg(not(unix))]
mod plain;
mod scripts;
#[cfg(target_os = "linux")]
mod systemd;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
#[cfg(unix)]
use std::time::Duration;

use hub_traits::{LaunchError, LaunchPlan, Report, Reporter, Running, Supervisor};

#[cfg(unix)]
use group as processes;
#[cfg(target_os = "linux")]
use pipe::Talk;
#[cfg(not(unix))]
use plain as processes;

/// How long a player gets to exit when it is asked to: it may have a game to save.
#[cfg(unix)]
const GRACE: Duration = Duration::from_secs(10);

/// Through what players are started.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Backend {
    /// The user's systemd, or else processes of Hub where there is none.
    #[default]
    Best,
    /// Processes of Hub.
    Processes,
}

impl Backend {
    /// The one called `name`, for whoever tries things out.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "best" => Some(Self::Best),
            "processes" => Some(Self::Processes),
            _ => None,
        }
    }
}

/// What the units of players begin with, for the user's systemd.
const UNIT: &str = "app-hub-player-";

/// Whether this Hub is in the sandbox of a Flatpak, where the programs and most folders of the
/// system are not to be seen, or others are in their place.
pub fn is_in_flatpak() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// Whether `process` is this Hub, or belongs to something that a Hub started.
pub fn is_of_hub(process: u32) -> bool {
    let unit = std::fs::read_to_string(format!("/proc/{process}/cgroup"));
    if unit.is_ok_and(|unit| unit.contains(UNIT)) {
        return true;
    }
    // Without the user's systemd they come from this very process.
    let parent = |process: &u32| {
        let about = std::fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
        // The name before it can have anything in it.
        let (_, about) = about.rsplit_once(')')?;
        about.split_whitespace().nth(1)?.parse().ok()
    };
    std::iter::successors(Some(process), parent).any(|one| one == std::process::id())
}

/// How a player is started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    /// By the user's systemd, or else as processes of Hub.
    Best,
    /// By the user's systemd, which is outside of the sandbox that Hub is in. There is no other
    /// way to a program there.
    Outside,
    /// As processes of Hub, with it in its sandbox if there is one.
    Processes,
}

impl Way {
    /// The one for a program that is `of_system` or else comes with Hub (ADR-0072).
    fn of(backend: Backend, in_flatpak: bool, of_system: bool) -> Self {
        match (in_flatpak, of_system, backend) {
            (true, true, _) => Self::Outside,
            // Systemd would look for it on the system, where it is not.
            (true, false, _) | (false, _, Backend::Processes) => Self::Processes,
            (false, _, Backend::Best) => Self::Best,
        }
    }
}

/// Starts players as processes of this machine.
pub struct PlayerSupervisor {
    backend: Backend,
    in_flatpak: bool,
}

impl Default for PlayerSupervisor {
    fn default() -> Self {
        Self::new(Backend::default())
    }
}

impl PlayerSupervisor {
    /// One that uses `backend`.
    pub fn new(backend: Backend) -> Self {
        Self {
            backend,
            in_flatpak: is_in_flatpak(),
        }
    }
}

/// What the thread that follows a player is told.
enum Event {
    /// To stop it.
    Stop,
    /// To hold it where it is, or to let it go on.
    Hold(bool),
    /// To say this line to it.
    Say(String),
    /// That it wrote this line.
    Said(String),
    /// That it will write no more.
    Silent,
    /// That something about it may have changed.
    #[cfg(target_os = "linux")]
    Changed,
}

/// Asks the thread that follows a player to do something about it.
struct Handle(Sender<Event>);

impl Running for Handle {
    fn stop(&self) {
        // Nobody listens once the player is gone, and that is what is wanted.
        let _ = self.0.send(Event::Stop);
    }

    fn hold(&self, held: bool) {
        let _ = self.0.send(Event::Hold(held));
    }

    fn say(&self, line: String) {
        let _ = self.0.send(Event::Say(line));
    }
}

impl Supervisor for PlayerSupervisor {
    fn start(&self, plan: &LaunchPlan, report: Reporter) -> Box<dyn Running> {
        let (sender, events) = channel();
        let way = Way::of(self.backend, self.in_flatpak, plan.is_of_system());
        let (plan, own) = (plan.clone(), sender.clone());
        follow(report, move |report| {
            run(&plan, way, (&events, &own), report);
        });
        Box::new(Handle(sender))
    }

    #[cfg(target_os = "linux")]
    fn attach(&self, ticket: &str, report: Reporter) -> Option<Box<dyn Running>> {
        let (sender, events) = channel();
        let own = sender.clone();
        if let Some(player) = systemd::Unit::find(ticket) {
            follow(report, move |report| {
                player.run((&events, &own), Talk::default(), report);
            });
        } else {
            let player = group::Orphan::find(ticket)?;
            follow(report, move |report| player.run(&events, report));
        }
        Some(Box::new(Handle(sender)))
    }

    /// Not possible here yet.
    #[cfg(not(target_os = "linux"))]
    fn attach(&self, _: &str, _: Reporter) -> Option<Box<dyn Running>> {
        None
    }
}

/// Does `work` on a thread of its own, and reports why if there can be none.
fn follow(report: Reporter, work: impl FnOnce(&Reporter) + Send + 'static) {
    let (sender, receiver) = channel::<Reporter>();
    let thread = std::thread::Builder::new().name("player".into());
    let spawned = thread.spawn(move || {
        if let Ok(report) = receiver.recv() {
            work(&report);
        }
    });
    match spawned {
        Ok(_) => {
            let _ = sender.send(report);
        }
        Err(error) => report(Report::Failed(LaunchError::Spawn(error.to_string()))),
    }
}

/// Starts what `plan` says and follows it to its end. The sender is another one for `events`.
fn run(
    plan: &LaunchPlan,
    way: Way,
    (events, sender): (&Receiver<Event>, &Sender<Event>),
    report: &Reporter,
) {
    let program = match prepare(plan, way) {
        Ok(program) => program,
        Err(error) => return report(Report::Failed(error)),
    };
    #[cfg(target_os = "linux")]
    if way != Way::Processes {
        match systemd::run(&program, plan, way, (events, sender), report) {
            Ok(()) => return,
            Err(error) if way == Way::Outside => {
                return report(Report::Failed(LaunchError::Spawn(error.to_string())));
            }
            Err(error) => {
                // Tests are of systemd, and must not pass by way of the other backend.
                #[cfg(test)]
                panic!("not started through systemd: {error}");
                #[cfg(not(test))]
                tracing::warn!(%error, "not started through systemd");
            }
        }
    }
    processes::run(&program, plan, (events, sender), report);
}

/// Finds the program of `plan`, and creates the folders and writes the files it needs.
fn prepare(plan: &LaunchPlan, way: Way) -> Result<PathBuf, LaunchError> {
    let program = match way {
        // Only systemd can tell: links lead somewhere else in here.
        Way::Outside => Some(plan.program().into()),
        Way::Best | Way::Processes => processes::find(plan.program()),
    };
    let program = program.ok_or_else(|| LaunchError::NotFound(plan.program().into()))?;
    for path in plan.folders() {
        std::fs::create_dir_all(path).map_err(|error| {
            LaunchError::Spawn(format!("cannot create {}: {error}", path.display()))
        })?;
    }
    for (path, contents) in plan.files() {
        // Some are settings that the user has in other programs: there is all of it or none.
        let mut new = path.clone().into_os_string();
        new.push(".new");
        let written = std::fs::write(&new, contents).and_then(|()| std::fs::rename(&new, path));
        written.map_err(|error| {
            LaunchError::Spawn(format!("cannot write {}: {error}", path.display()))
        })?;
    }
    Ok(program)
}

#[cfg(all(test, unix))]
mod tests;
