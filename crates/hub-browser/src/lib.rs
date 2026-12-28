//! `hub-browser` — the browser that comes with Hub: Chromium, in the build of
//! [ungoogled-chromium](https://github.com/ungoogled-software/ungoogled-chromium-portablelinux),
//! apart from any that the system has (ADR-0083).
//!
//! [`Browser`] installs it, keeps it new, removes it and says how to open it. Unlike players, it
//! is not kept at one version: it shows what strangers wrote, so it has to have the latest
//! corrections. All that takes time is done on a thread, with the steps of `hub-installer`.
//! Whoever has a `Browser` looks now and then what [changed](Browser::changes).

#![forbid(unsafe_code)]

mod kept;
mod launch;
mod release;

use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use anyhow::Result;
use hub_installer::{
    Gate, PROGRAM, Progress, STARTED, delete, discard, download, move_if_there, put_in_place,
    unpack,
};
use hub_traits::{Downloads, LaunchPlan};

use kept::Kept;
use release::{MAX_ANSWER, Release};

/// What it is called.
pub const NAME: &str = "Chromium";

/// Whether there are builds for this machine.
const HAS_BUILDS: bool = cfg!(all(target_os = "linux", target_arch = "x86_64"));

/// The folder, in that of the browser, for what is not in its place yet or not any more.
const WORK: &str = "installing";

/// How it is with the browser.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// It is not there.
    NotInstalled,
    /// It is not there yet, but so far, in percent.
    Installing(u8),
    /// It can be opened. A newer one may be on its way.
    Ready,
}

/// What happened to it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Change {
    /// Installing it got on, or is over.
    Progress,
    /// Why it could not be installed, though the user asked for it.
    Failed(String),
}

/// The browser.
pub struct Browser {
    /// Where everything of it is.
    folder: PathBuf,
    downloads: Arc<dyn Downloads>,
    gate: Arc<Gate>,
    running: RefCell<Option<Install>>,
    kept: RefCell<Kept>,
    /// How often it was installed or removed.
    count: Cell<u32>,
}

/// Installing it, on a thread. Dropping this stops it.
struct Install {
    progress: Arc<Progress>,
    /// The percent that are shown.
    shown: u8,
    /// When it began.
    since: i64,
    /// Whether the user asked for it.
    is_asked_for: bool,
    /// The version that was installed, if there was a newer one.
    end: Receiver<Result<Option<String>>>,
}

impl Drop for Install {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

impl Browser {
    /// The one in `folder`, unless there is none for this machine. Nothing is installed yet.
    pub fn new(folder: PathBuf, downloads: Arc<dyn Downloads>) -> Option<Self> {
        HAS_BUILDS.then(|| Self::open(folder, downloads))
    }

    fn open(folder: PathBuf, downloads: Arc<dyn Downloads>) -> Self {
        // What was going on when Hub ended.
        discard(folder.join(WORK));
        Self {
            kept: RefCell::new(Kept::read(&folder)),
            folder,
            downloads,
            gate: Arc::default(),
            running: RefCell::default(),
            count: Cell::default(),
        }
    }

    /// Does what is to be done without being asked for, as Hub starts at the time `now`, in seconds
    /// since the Unix epoch: installs it if Hub `is_new` here or that broke off, or else looks for
    /// a newer one, once a day.
    pub fn begin(&self, is_new: bool, now: i64) {
        let is_wanted = if self.is_there() {
            self.kept.borrow().is_due(now)
        } else {
            is_new || self.kept.borrow().is_awaited
        };
        if is_wanted {
            self.start(false, now);
        }
    }

    /// Installs it, as the user asks for it at the time `now`.
    pub fn install(&self, now: i64) {
        if let Some(install) = &mut *self.running.borrow_mut() {
            install.is_asked_for = true;
            return;
        }
        self.start(true, now);
    }

    fn start(&self, is_asked_for: bool, now: i64) {
        if !self.is_there() {
            self.change(|kept| kept.is_awaited = true);
        }
        let task = Task {
            folder: self.folder.clone(),
            work: self.new_work(),
            // Nothing is known about one without the version, so it is replaced.
            there: self
                .is_there()
                .then(|| self.kept.borrow().version.clone())
                .flatten(),
            downloads: self.downloads.clone(),
            gate: self.gate.clone(),
            progress: Arc::default(),
        };
        let progress = task.progress.clone();
        let (sender, end) = channel();
        let thread = {
            let sender = sender.clone();
            move || {
                // Nobody hears it if it was given up.
                let _ = sender.send(task.run());
            }
        };
        let thread = std::thread::Builder::new()
            .name("browser".into())
            .spawn(thread);
        if let Err(error) = thread {
            let _ = sender.send(Err(error.into()));
        }
        *self.running.borrow_mut() = Some(Install {
            progress,
            shown: 0,
            since: now,
            is_asked_for,
            end,
        });
    }

    fn is_there(&self) -> bool {
        self.folder.join(PROGRAM).join(STARTED).is_file()
    }

    /// Remembers something else from now on.
    fn change(&self, change: impl FnOnce(&mut Kept)) {
        let mut kept = self.kept.borrow_mut();
        change(&mut kept);
        kept.write(&self.folder);
    }

    /// How it is with it.
    pub fn state(&self) -> State {
        if self.is_there() {
            return State::Ready;
        }
        let running = self.running.borrow();
        running.as_ref().map_or(State::NotInstalled, |install| {
            State::Installing(install.shown)
        })
    }

    /// Whether anything goes on.
    pub fn is_busy(&self) -> bool {
        self.running.borrow().is_some()
    }

    /// What changed since the last time, if anything did. To be asked for as long as it is
    /// [busy](Self::is_busy).
    pub fn changes(&self) -> Option<Change> {
        let mut running = self.running.borrow_mut();
        let install = running.as_mut()?;
        let end = match install.end.try_recv() {
            Ok(end) => end,
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("it was given up")),
            Err(TryRecvError::Empty) => {
                let percent = install.progress.percent();
                let changed = percent != install.shown;
                install.shown = percent;
                return changed.then_some(Change::Progress);
            }
        };
        let install = running.take()?;
        drop(running);
        // What did not come over the network can come later, and nothing else.
        let is_answered = end.is_ok() || !install.progress.broke_off();
        self.change(|kept| {
            if is_answered {
                kept.asked = Some(install.since);
                kept.is_awaited = false;
            }
            if let Ok(Some(version)) = &end {
                kept.version = Some(version.clone());
            }
        });
        match end {
            Ok(Some(version)) => tracing::info!(version, "installed the browser"),
            Ok(None) => tracing::info!("the browser is the newest"),
            Err(error) => {
                tracing::error!("cannot install the browser: {error:#}");
                if install.is_asked_for {
                    return Some(Change::Failed(format!("{error:#}")));
                }
            }
        }
        Some(Change::Progress)
    }

    /// Leaves the program where it is until [`resume`](Self::resume), as it may be running. If it
    /// is just being replaced, this waits for that.
    pub fn pause(&self) {
        self.gate.set_closed(true);
    }

    /// Goes on replacing it.
    pub fn resume(&self) {
        self.gate.set_closed(false);
    }

    /// Stops everything, as Hub ends. The program is not left half replaced.
    pub fn close(&self) {
        self.running.borrow_mut().take();
        self.pause();
    }

    /// How to open it, if it is there.
    pub fn launch_plan(&self) -> Option<LaunchPlan> {
        self.is_there()
            .then(|| launch::plan(&self.folder, launch::Size::Screen))
    }

    /// The same in a window that leaves room around it, over something that waits.
    pub fn small_launch_plan(&self) -> Option<LaunchPlan> {
        self.is_there()
            .then(|| launch::plan(&self.folder, launch::Size::Small))
    }

    /// Deletes it, and what it keeps about the user if that is wanted. It does not come back by
    /// itself.
    pub fn remove(&self, with_data: bool) -> Result<()> {
        // This stops it, and then it does not get past here any more.
        self.running.borrow_mut().take();
        let _place = self.gate.enter();
        let work = self.new_work();
        fs::create_dir_all(&work)?;
        let profile = with_data.then_some(launch::PROFILE);
        let mut folders = [PROGRAM, launch::CACHE].into_iter().chain(profile);
        let moved =
            folders.try_for_each(|name| move_if_there(&self.folder.join(name), &work.join(name)));
        discard(work);
        moved?;
        self.change(|kept| *kept = Kept::default());
        tracing::info!(with_data, "removed the browser");
        Ok(())
    }

    /// A folder to work in, which does not exist yet.
    fn new_work(&self) -> PathBuf {
        let count = self.count.get() + 1;
        self.count.set(count);
        self.folder.join(WORK).join(count.to_string())
    }
}

/// Installing the newest one, for a thread of its own.
struct Task {
    folder: PathBuf,
    /// The folder to work in, which is gone afterwards.
    work: PathBuf,
    /// The version there is.
    there: Option<String>,
    downloads: Arc<dyn Downloads>,
    gate: Arc<Gate>,
    progress: Arc<Progress>,
}

impl Task {
    /// Returns the version that was installed, if it is newer than the one there was.
    fn run(&self) -> Result<Option<String>> {
        let release = self.progress.note(self.ask())?;
        let there = self.there.as_deref();
        if there.is_some_and(|there| !release.is_newer_than(there)) {
            return Ok(None);
        }
        let installed = self.install(&release, &self.work);
        delete(&self.work);
        installed.map(|()| Some(release.version))
    }

    fn ask(&self) -> Result<Release> {
        let mut said = Vec::new();
        let answer = self.downloads.open(&release::address(), MAX_ANSWER)?;
        answer.take(MAX_ANSWER).read_to_end(&mut said)?;
        Release::find(&said)
    }

    fn install(&self, release: &Release, work: &Path) -> Result<()> {
        self.progress.expect(release.size);
        fs::create_dir_all(work)?;
        let file = work.join("build");
        download(&*self.downloads, &release.file(), &file, &self.progress)?;
        unpack(&file, &work.join(PROGRAM), &self.progress)?;
        // Held until it is done.
        let _place = self.gate.pass(&self.progress)?;
        put_in_place(work, &self.folder)?;
        launch::set_up(&self.folder);
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests;
