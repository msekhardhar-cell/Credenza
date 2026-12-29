//! Installing emulators, each in the version that this Hub knows (ADR-0041, ADR-0081), and getting
//! them the BIOS files they lack (ADR-0048).
//!
//! All that takes time is done by a thread for each (ADR-0082): it downloads one, checks it and
//! unpacks it in a folder of its own. Only then does it take the place of the one there is, and
//! not while something is being played. Whoever asked looks now and then what
//! [changed](Installer::changes); what is stored and shown is up to them.
//!
//! The steps are there for what installs something else, such as `hub-browser`. [`Codec`] is what
//! mpv lacks on a machine that is made of what may be handed out.

#![forbid(unsafe_code)]

mod codec;
mod gate;
mod supplies;
mod work;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use anyhow::Result;
use hub_core::{Emulator, System};
use hub_players::bios::Needs;
use hub_players::emulator::{self, Build, Emulators, REPLACEABLE};
use hub_traits::Downloads;

pub use codec::Codec;
pub use gate::Gate;
pub use hub_players::download::Download;
pub use hub_players::emulator::{PROGRAM, STARTED};
use work::Task;
pub use work::{Progress, delete, discard, download, move_if_there, put_in_place, unpack};

/// The folder, beside those of the emulators, for what is not in its place yet or not any more.
const WORK: &str = "installing";
/// How often a thread that waits looks whether it still has to.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// What came of installing an emulator.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// This version is in its place.
    Installed(String),
    /// There was nothing to install.
    UpToDate,
    /// Why nothing changed.
    Failed(String),
}

/// How installing one ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct End {
    /// What came of it.
    pub outcome: Outcome,
    /// Whether something could not be downloaded, which can be there another time.
    pub broke_off: bool,
}

/// Something about the emulator with this `id`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    /// Which it is.
    pub id: String,
    /// How it ended, or nothing if it got on.
    pub end: Option<End>,
}

/// What installs emulators.
pub struct Installer {
    /// Where the emulators are.
    folder: PathBuf,
    emulators: Emulators,
    downloads: Arc<dyn Downloads>,
    gate: Arc<Gate>,
    running: RefCell<BTreeMap<String, Install>>,
    /// How many there were.
    count: Cell<u32>,
}

/// One that runs on a thread. Dropping this stops it.
struct Install {
    progress: Arc<Progress>,
    /// The percent that are shown.
    shown: u8,
    end: Receiver<End>,
}

impl Drop for Install {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

impl Installer {
    /// One for `emulators`, which are in `folder`. Nothing is installed yet.
    pub fn new(folder: PathBuf, emulators: Emulators, downloads: Arc<dyn Downloads>) -> Self {
        // What was going on when Hub ended.
        discard(folder.join(WORK));
        Self {
            folder,
            emulators,
            downloads,
            gate: Arc::default(),
            running: RefCell::default(),
            count: Cell::default(),
        }
    }

    /// How far installing the one with this id is, in percent, if that goes on.
    pub fn progress(&self, id: &str) -> Option<u8> {
        self.running.borrow().get(id).map(|install| install.shown)
    }

    /// Whether anything goes on.
    pub fn is_busy(&self) -> bool {
        !self.running.borrow().is_empty()
    }

    /// Installs the version that Hub knows of the one with this id, in place of the one that is
    /// `there`, and gets it the BIOS files it lacks, which can be in `folders`.
    pub fn update(&self, id: &str, there: Option<&Emulator>, folders: Vec<PathBuf>) {
        let there = there.filter(|emulator| emulator.program.is_file());
        let there = there.and_then(|emulator| emulator.version.as_deref());
        // There is none of the RetroArch that comes with Hub, which is as new as that.
        let build = emulator::build(id).filter(|build| there != Some(build.version));
        self.start(id, build, self.emulators.needs(id), folders);
    }

    /// Installs the one with this id unless it is `there`, and gets it the BIOS files it lacks,
    /// which can be in `folders`.
    pub fn complete(&self, id: &str, there: Option<&Emulator>, folders: Vec<PathBuf>) {
        if there.is_some_and(|emulator| emulator.program.is_file()) {
            self.start(id, None, self.emulators.needs(id), folders);
        } else {
            self.update(id, None, folders);
        }
    }

    /// Only gets it the BIOS files it lacks for these `systems`.
    pub fn supply(&self, id: &str, systems: &[System], folders: Vec<PathBuf>) {
        let needs = self.emulators.needs(id).only_for(systems);
        self.start(id, None, needs, folders);
    }

    fn start(&self, id: &str, build: Option<Build>, needs: Needs, folders: Vec<PathBuf>) {
        if self.running.borrow().contains_key(id) {
            return;
        }
        let task = Task {
            id: id.into(),
            emulators: self.emulators.clone(),
            downloads: self.downloads.clone(),
            gate: self.gate.clone(),
            build,
            needs,
            folders,
        };
        let work = self.new_work(id);
        let progress = Arc::new(Progress::default());
        let (sender, end) = channel();
        let thread = {
            let (sender, progress) = (sender.clone(), progress.clone());
            move || {
                // Nobody hears it if it was given up.
                let _ = sender.send(task.run(&work, &progress));
            }
        };
        let thread = std::thread::Builder::new()
            .name("install".into())
            .spawn(thread);
        match thread {
            Ok(_) => tracing::info!(id, "updating an emulator"),
            Err(error) => {
                let outcome = Outcome::Failed(error.to_string());
                let _ = sender.send(End {
                    outcome,
                    broke_off: true,
                });
            }
        }
        let install = Install {
            progress,
            shown: 0,
            end,
        };
        self.running.borrow_mut().insert(id.into(), install);
    }

    /// What changed since the last time. To be asked for as long as it is
    /// [busy](Self::is_busy).
    pub fn changes(&self) -> Vec<Change> {
        let mut changes = Vec::new();
        self.running.borrow_mut().retain(|id, install| {
            let end = match install.end.try_recv() {
                Ok(end) => Some(end),
                Err(TryRecvError::Disconnected) => Some(End {
                    outcome: Outcome::Failed("it was given up".into()),
                    broke_off: false,
                }),
                Err(TryRecvError::Empty) => None,
            };
            let goes_on = end.is_none();
            let percent = install.progress.percent();
            if !goes_on || percent != install.shown {
                install.shown = percent;
                changes.push(Change {
                    id: id.clone(),
                    end,
                });
            }
            goes_on
        });
        changes
    }

    /// Leaves every program where it is until [`resume`](Self::resume), as one may be running.
    /// If one is just being replaced, this waits for that.
    pub fn pause(&self) {
        self.gate.set_closed(true);
    }

    /// Goes on replacing programs.
    pub fn resume(&self) {
        self.gate.set_closed(false);
    }

    /// Stops everything, as Hub ends. No program is left half replaced.
    pub fn close(&self) {
        self.running.borrow_mut().clear();
        self.pause();
    }

    /// Deletes the one with this id, and what it saved if that is wanted. What is installed of it
    /// just now is not any more.
    pub fn remove(&self, id: &str, with_saves: bool) -> Result<()> {
        // This stops it, and then it does not get past here any more.
        self.running.borrow_mut().remove(id);
        let _place = self.gate.enter();
        let own = self.folder.join(id);
        let work = self.new_work(id);
        fs::create_dir_all(&work)?;
        let moved = if with_saves {
            move_if_there(&own, &work.join(id))
        } else {
            let mut folders = REPLACEABLE.iter();
            folders.try_for_each(|folder| move_if_there(&own.join(folder), &work.join(folder)))
        };
        discard(work);
        tracing::info!(id, with_saves, "removed an emulator");
        moved
    }

    /// A folder to work in for the one with this id, which does not exist yet.
    fn new_work(&self, id: &str) -> PathBuf {
        let count = self.count.get() + 1;
        self.count.set(count);
        self.folder.join(WORK).join(format!("{id}-{count}"))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;
    use std::time::Instant;

    use hub_players::emulator::{PROGRAM, STARTED};

    use crate::work::tests::{Always, Folder, build_of, script};

    use super::*;

    fn installer(folder: &Path, contents: &str) -> Installer {
        let emulators = Emulators::new(folder, folder.join("bios"));
        Installer::new(folder.into(), emulators, Arc::new(Always(contents.into())))
    }

    /// Installs `contents` as xemu.
    fn start(installer: &Installer, contents: &str) {
        let needs = installer.emulators.needs("xemu").only_for(&[]);
        installer.start("xemu", Some(build_of(contents, None)), needs, Vec::new());
    }

    /// Asks for changes until `is_done`, and returns them.
    fn follow(installer: &Installer, is_done: impl Fn(&[Change]) -> bool) -> Vec<Change> {
        let since = Instant::now();
        let mut all = Vec::new();
        while !is_done(&all) {
            assert!(since.elapsed() < Duration::from_secs(30), "{all:?}");
            all.extend(installer.changes());
            let failed = all.iter().find(|change| {
                let end = change.end.as_ref();
                end.is_some_and(|end| matches!(end.outcome, Outcome::Failed(_)))
            });
            assert_eq!(failed, None);
            std::thread::sleep(LOOK_EVERY / 10);
        }
        all
    }

    #[test]
    fn whoever_asked_hears_how_it_ended() {
        let folder = Folder::new("asked");
        let contents = script("new");
        let installer = installer(&folder.0, &contents);
        assert!(!installer.is_busy());
        start(&installer, &contents);
        assert!(installer.is_busy() && installer.progress("xemu").is_some());
        let changes = follow(&installer, |_| !installer.is_busy());
        let end = changes.last().unwrap().end.clone().unwrap();
        assert_eq!(end.outcome, Outcome::Installed("7".into()));
        assert_eq!(installer.progress("xemu"), None);

        // Nothing is known to install, and nothing is lacking.
        installer.update("mine", None, Vec::new());
        let changes = follow(&installer, |_| !installer.is_busy());
        let end = changes.last().unwrap().end.clone().unwrap();
        assert_eq!(end.outcome, Outcome::UpToDate);
    }

    #[test]
    fn what_is_removed_or_given_up_does_not_come_back() {
        let folder = Folder::new("removed");
        let contents = script("new");
        let installer = installer(&folder.0, &contents);
        let own = folder.0.join("xemu");
        for closes in [false, true] {
            // It is all there but for its place, for which it waits.
            installer.pause();
            start(&installer, &contents);
            follow(&installer, |_| installer.progress("xemu") == Some(95));
            if closes {
                installer.close();
            } else {
                installer.remove("xemu", true).unwrap();
            }
            assert!(!installer.is_busy());
            installer.resume();
            std::thread::sleep(LOOK_EVERY * 10);
            assert!(!own.join(PROGRAM).join(STARTED).exists());
        }
    }
}
