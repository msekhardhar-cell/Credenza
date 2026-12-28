//! Installing emulators, as the makers of each release it (ADR-0041), and getting them what they
//! lack.
//!
//! A thread downloads one, checks it and unpacks it in a folder of its own. Only then does it
//! take the place of the one there is, and not while something is being played.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use aws_lc_rs::digest::{self, SHA256};
use hub_core::{Emulator, RETROARCH, System};
use hub_players::bios::Needs;
use hub_players::checksum;
use hub_players::emulator::{self, Emulators, PROGRAM, REPLACEABLE, STARTED};
use hub_players::release::{Download, Releases};
use hub_traits::HttpClient;

use crate::LOOK_EVERY;
use crate::http::DesktopHttp;
use crate::session::Session;
use crate::supplies::Supplies;

/// The folder, beside those of the emulators, for what is not in its place yet or not any more.
const WORK: &str = "installing";
/// The most there is to read about a release.
const MAX_ABOUT: u64 = 4 << 20;
/// The largest build there can be. They are around 100 MB.
const MAX_SIZE: u64 = 1 << 30;
/// How far it is once everything is downloaded, in percent.
const DOWNLOADED: u64 = 95;
/// How long unpacking may take.
const UNPACKING: Duration = Duration::from_secs(300);

/// What came of installing an emulator.
pub enum Outcome {
    /// This version is in its place.
    Installed(String),
    /// It is the newest already, as far as somebody looked.
    Newest,
    /// Why nothing changed.
    Failed(String),
}

/// How installing one ended.
pub struct End {
    pub outcome: Outcome,
    /// Whether something could not be downloaded, which can be there another time.
    pub broke_off: bool,
}

/// What is told about the one with this id: that it got on, or how it ended.
type OnChange = Box<dyn Fn(&str, Option<End>)>;

/// The installations that go on.
pub struct Installs {
    session: Rc<Session>,
    /// Where the emulators are.
    folder: PathBuf,
    running: RefCell<BTreeMap<String, Install>>,
    /// How many there were.
    count: Cell<u32>,
    on_change: OnceCell<OnChange>,
    timer: slint::Timer,
    this: Weak<Self>,
}

/// One that runs on a thread. Dropping this stops it.
struct Install {
    progress: Arc<Progress>,
    /// The percent that are shown.
    shown: u8,
    /// Where it works.
    work: PathBuf,
    /// The version that was unpacked, or nothing if there is no newer one.
    result: Receiver<Result<Option<String>>>,
}

/// How far one is, and whether it is still wanted.
#[derive(Default)]
pub struct Progress {
    /// How much there is to download, and how much of it is, in bytes.
    size: AtomicU64,
    downloaded: AtomicU64,
    is_cancelled: AtomicBool,
    broke_off: AtomicBool,
}

impl Progress {
    pub fn is_cancelled(&self) -> bool {
        self.is_cancelled.load(Ordering::Relaxed)
    }

    /// Passes on what came of asking for a download, and remembers if there was none.
    pub fn note<T>(&self, result: Result<T>) -> Result<T> {
        if result.is_err() {
            self.broke_off.store(true, Ordering::Relaxed);
        }
        result
    }

    fn percent(&self) -> u8 {
        let size = self.size.load(Ordering::Relaxed).max(1);
        let downloaded = self.downloaded.load(Ordering::Relaxed).min(size);
        u8::try_from(downloaded * DOWNLOADED / size).unwrap_or_default()
    }
}

/// What is to be done for an emulator.
struct Task {
    id: String,
    emulators: Emulators,
    /// The version that is there, if its program is to be updated as well.
    build: Option<Option<String>>,
    /// The BIOS files that it is to have.
    needs: Needs,
    /// Where these can be.
    folders: Vec<PathBuf>,
}

impl Drop for Install {
    fn drop(&mut self) {
        self.progress.is_cancelled.store(true, Ordering::Relaxed);
    }
}

impl Installs {
    /// None yet. The emulators are in `folder`.
    pub fn new(session: Rc<Session>, folder: PathBuf) -> Rc<Self> {
        // What was going on when Hub ended.
        discard(folder.join(WORK));
        Rc::new_cyclic(|this| Self {
            session,
            folder,
            running: RefCell::default(),
            count: Cell::default(),
            on_change: OnceCell::new(),
            timer: slint::Timer::default(),
            this: this.clone(),
        })
    }

    /// Has `handler` told about every change. To be called once.
    pub fn on_change(&self, handler: impl Fn(&str, Option<End>) + 'static) {
        let _ = self.on_change.set(Box::new(handler));
    }

    /// How far installing the one with this id is, in percent, if that goes on.
    pub fn progress(&self, id: &str) -> Option<u8> {
        self.running.borrow().get(id).map(|install| install.shown)
    }

    /// Installs the newest version of the one with this id, in place of the one that is `there`,
    /// and gets it the BIOS files it lacks, which can be in `folders`.
    pub fn update(&self, id: &str, there: Option<&Emulator>, folders: Vec<PathBuf>) {
        let there = there.filter(|emulator| emulator.program.is_file());
        let version = there.and_then(|emulator| emulator.version.clone());
        // The RetroArch that comes with Hub is as new as that.
        let build = (id != RETROARCH).then_some(version);
        let needs = self.session.players().emulators.needs(id);
        self.start(id, build, needs, folders);
    }

    /// Installs the one with this id unless it is `there`, and gets it the BIOS files it lacks,
    /// which can be in `folders`.
    pub fn complete(&self, id: &str, there: Option<&Emulator>, folders: Vec<PathBuf>) {
        if there.is_some_and(|emulator| emulator.program.is_file()) {
            let needs = self.session.players().emulators.needs(id);
            self.start(id, None, needs, folders);
        } else {
            self.update(id, None, folders);
        }
    }

    /// Only gets it the BIOS files it lacks for these `systems`.
    pub fn supply(&self, id: &str, systems: &[System], folders: Vec<PathBuf>) {
        let needs = self.session.players().emulators.needs(id);
        self.start(id, None, needs.only_for(systems), folders);
    }

    fn start(&self, id: &str, build: Option<Option<String>>, needs: Needs, folders: Vec<PathBuf>) {
        if self.running.borrow().contains_key(id) {
            return;
        }
        let task = Task {
            id: id.into(),
            emulators: self.session.players().emulators.clone(),
            build,
            needs,
            folders,
        };
        let work = self.new_work(id);
        let progress = Arc::new(Progress::default());
        let (sender, result) = channel();
        let thread = {
            let (work, progress) = (work.clone(), progress.clone());
            move || {
                let result = task.prepare(&work, &progress);
                if !matches!(result, Ok(Some(_))) {
                    delete(&work);
                }
                // The user may not want it any more.
                if sender.send(result).is_err() {
                    delete(&work);
                }
            }
        };
        let thread = std::thread::Builder::new()
            .name("install".into())
            .spawn(thread);
        if let Err(error) = thread {
            let end = End {
                outcome: Outcome::Failed(error.to_string()),
                broke_off: true,
            };
            return self.tell(id, Some(end));
        }
        tracing::info!(id, "updating an emulator");
        let install = Install {
            progress,
            shown: 0,
            work,
            result,
        };
        self.running.borrow_mut().insert(id.into(), install);
        let this = self.this.clone();
        let poll = move || {
            if let Some(installs) = this.upgrade() {
                installs.poll();
            }
        };
        self.timer
            .start(slint::TimerMode::Repeated, LOOK_EVERY, poll);
    }

    /// Deletes the one with this id, and what it saved if that is wanted. What is installed of it
    /// just now is not any more.
    pub fn remove(&self, id: &str, with_saves: bool) -> Result<()> {
        self.running.borrow_mut().remove(id);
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

    fn tell(&self, id: &str, end: Option<End>) {
        if let Some(handler) = self.on_change.get() {
            handler(id, end);
        }
    }

    fn poll(&self) {
        // It could be the very one that would be replaced. Everything waits for its end.
        if self.session.is_playing() {
            return;
        }
        let mut changes = Vec::new();
        self.running.borrow_mut().retain(|id, install| {
            let result = match install.result.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("it was given up")),
                Err(TryRecvError::Empty) => {
                    let percent = install.progress.percent();
                    if percent != install.shown {
                        install.shown = percent;
                        changes.push((id.clone(), None));
                    }
                    return true;
                }
            };
            let outcome = result.and_then(|version| {
                let Some(version) = version else {
                    return Ok(Outcome::Newest);
                };
                put_in_place(&install.work, &self.folder.join(id))?;
                Ok(Outcome::Installed(version))
            });
            discard(install.work.clone());
            let outcome = outcome.unwrap_or_else(|error| {
                tracing::error!(id, "cannot install an emulator: {error:#}");
                Outcome::Failed(format!("{error:#}"))
            });
            let end = End {
                outcome,
                broke_off: install.progress.broke_off.load(Ordering::Relaxed),
            };
            changes.push((id.clone(), Some(end)));
            false
        });
        if self.running.borrow().is_empty() {
            self.timer.stop();
        }
        for (id, end) in changes {
            if let Some(Outcome::Installed(version)) = end.as_ref().map(|end| &end.outcome) {
                tracing::info!(id, version, "installed an emulator");
                self.configure(&id);
            }
            self.tell(&id, end);
        }
    }

    /// Gives the one with this id its first configuration, unless it has one.
    fn configure(&self, id: &str) {
        let emulators = &self.session.players().emulators;
        let Some((path, contents)) = emulators.first_configuration(id) else {
            return;
        };
        let write = || {
            fs::create_dir_all(path.parent().unwrap_or(&path))?;
            File::create_new(&path)?.write_all(contents.as_bytes())
        };
        match write() {
            Err(error) if error.kind() != ErrorKind::AlreadyExists => {
                // It asks the user then.
                tracing::warn!(id, %error, "cannot set up an emulator");
            }
            _ => {}
        }
    }
}

impl Task {
    /// Downloads and unpacks the newest version in the folder `work`, unless that is there.
    /// Returns which it is. BIOS files are where they belong afterwards.
    fn prepare(&self, work: &Path, progress: &Progress) -> Result<Option<String>> {
        let http = DesktopHttp::new();
        let build = progress.note(self.new_build(&http));
        let needs = (self.emulators.clone(), self.needs.clone());
        let supplies = Supplies::look(&self.id, needs, &self.folders, &http, progress);
        let size = build.as_ref().ok().and_then(Option::as_ref);
        let size = size.map_or(0, |build| build.size);
        let all = size.saturating_add(supplies.size());
        progress.size.store(all, Ordering::Relaxed);
        let version = build.and_then(|build| {
            let Some(build) = build else { return Ok(None) };
            fs::create_dir_all(work)?;
            let file = work.join("build");
            download(&http, &build, &file, progress)?;
            unpack(&file, &work.join(PROGRAM), progress)?;
            Ok(Some(build.version))
        });
        let new = work.join(PROGRAM).join(STARTED);
        let program = match &version {
            Ok(Some(_)) => new,
            _ => self
                .emulators
                .folder_of(&self.id)
                .join(PROGRAM)
                .join(STARTED),
        };
        supplies.get(&program, work, &http, progress);
        version
    }

    /// The build to download, if there is a newer one than what is there.
    fn new_build(&self, http: &DesktopHttp) -> Result<Option<Download>> {
        let Some(there) = &self.build else {
            return Ok(None);
        };
        let releases = emulator::releases(&self.id).context("there is no such emulator")?;
        let build = newest(http, releases)?;
        Ok((there.as_ref() != Some(&build.version)).then_some(build))
    }
}

/// Asks what is the newest of `releases`.
pub fn newest(http: &DesktopHttp, releases: Releases) -> Result<Download> {
    let about = http.get(&releases.url(), MAX_ABOUT)?;
    ensure!(about.status == 200, "GitHub said {}", about.status);
    let download = releases.find(&about.body);
    download.context("there is none for this computer")
}

/// Downloads what is `wanted` to `path`.
pub fn download(
    http: &DesktopHttp,
    wanted: &Download,
    path: &Path,
    progress: &Progress,
) -> Result<()> {
    ensure!(wanted.size <= MAX_SIZE, "it is too large");
    let is_encrypted = wanted.url.starts_with("https://");
    let other = (!is_encrypted).then(DesktopHttp::for_known_files);
    let http = other.as_ref().unwrap_or(http);
    let body = http.open(&wanted.url, wanted.size).map_err(Into::into);
    progress.note(body.and_then(|body| save(body, path, wanted, progress)))
}

/// Writes what is in `body` to `path`, and checks that it is all of `download` and nothing else.
fn save(mut body: impl Read, path: &Path, download: &Download, progress: &Progress) -> Result<()> {
    let mut file = File::create(path)?;
    let mut checksum = digest::Context::new(&SHA256);
    let mut buffer = vec![0; 128 << 10];
    loop {
        ensure!(!progress.is_cancelled(), "it was given up");
        let read = match body.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error).context("the download broke off"),
        };
        file.write_all(&buffer[..read])?;
        checksum.update(&buffer[..read]);
        let read = read as u64;
        progress.downloaded.fetch_add(read, Ordering::Relaxed);
    }
    let checksum = checksum::hexadecimal(checksum.finish().as_ref());
    ensure!(
        checksum == download.sha256,
        "the download is damaged: its checksum is wrong"
    );
    Ok(file.sync_all()?)
}

/// Has `build` unpack itself in the folder `to`. It cannot be started as it is everywhere: that
/// takes FUSE, which a sandbox does not have.
fn unpack(build: &Path, to: &Path, progress: &Progress) -> Result<()> {
    make_executable(build)?;
    fs::create_dir_all(to)?;
    let unpacking = Command::new(build)
        .arg("--appimage-extract")
        .current_dir(to)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot unpack it")?;
    let status = wait(unpacking, UNPACKING, progress)?;
    let is_there = status.success() && to.join(STARTED).exists();
    ensure!(is_there, "it could not be unpacked");
    Ok(fs::remove_file(build)?)
}

/// Waits for a program to end, but no longer than this `time`, and not once it is not wanted.
pub fn wait(mut program: Child, time: Duration, progress: &Progress) -> Result<ExitStatus> {
    let since = Instant::now();
    loop {
        if let Some(status) = program.try_wait()? {
            return Ok(status);
        }
        if progress.is_cancelled() || since.elapsed() > time {
            program.kill()?;
            program.wait()?;
            bail!("it was given up");
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// There is nothing to install where files are not marked as programs.
#[cfg(not(unix))]
fn make_executable(_: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Has the program that was unpacked in `work` take its place in the folder `own` of its
/// emulator. The one that was there is in `work` afterwards.
fn put_in_place(work: &Path, own: &Path) -> Result<()> {
    fs::create_dir_all(own)?;
    let (program, old) = (own.join(PROGRAM), work.join("old"));
    move_if_there(&program, &old)?;
    if let Err(error) = fs::rename(work.join(PROGRAM), &program) {
        move_if_there(&old, &program)?;
        return Err(error.into());
    }
    Ok(())
}

fn move_if_there(from: &Path, to: &Path) -> Result<()> {
    match fs::rename(from, to) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Deletes a folder that Hub works in, on a thread of its own: there can be thousands of files.
fn discard(work: PathBuf) {
    if !work.exists() {
        return;
    }
    let thread = std::thread::Builder::new().name("discard".into());
    if let Err(error) = thread.spawn(move || delete(&work)) {
        tracing::warn!(%error, "cannot delete what is left of an installation");
    }
}

fn delete(work: &Path) {
    match fs::remove_dir_all(work) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            tracing::warn!(%error, "cannot delete what is left of an installation");
        }
        _ => {}
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A folder for one test, deleted with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = format!("hub-installs-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn download(sha256: &str, size: u64) -> Download {
        Download {
            version: "1".into(),
            url: String::new(),
            sha256: sha256.into(),
            size,
        }
    }

    #[test]
    fn only_what_has_the_right_checksum_is_taken() {
        let folder = Folder::new("checksum");
        let path = folder.0.join("build");
        // Of "abc", as in the standard.
        let right = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let progress = Progress::default();
        progress.size.store(4, Ordering::Relaxed);
        save(&b"abc"[..], &path, &download(right, 3), &progress).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        assert_eq!(progress.percent(), 71, "there is more to download");

        let damaged = save(&b"abd"[..], &path, &download(right, 3), &progress);
        assert!(damaged.unwrap_err().to_string().contains("checksum"));
        assert!(progress.note(Ok(())).is_ok() && !progress.broke_off.load(Ordering::Relaxed));
        assert!(
            progress
                .note(Err::<(), _>(anyhow::anyhow!("no network")))
                .is_err()
        );
        assert!(progress.broke_off.load(Ordering::Relaxed));
        progress.is_cancelled.store(true, Ordering::Relaxed);
        assert!(save(&b"abc"[..], &path, &download(right, 3), &progress).is_err());
    }

    /// A build that unpacks to a program with `contents`.
    fn build(work: &Path, contents: &str) {
        fs::create_dir_all(work).unwrap();
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = --appimage-extract ] || exit 1\n\
             mkdir AppDir && ln -s ./AppDir squashfs-root && echo {contents} > AppDir/AppRun\n"
        );
        fs::write(work.join("build"), script).unwrap();
    }

    #[test]
    fn a_new_version_takes_the_place_of_the_old_one() {
        let folder = Folder::new("place");
        let own = folder.0.join("xemu");
        fs::create_dir_all(own.join("data")).unwrap();
        fs::write(own.join("data/save"), "").unwrap();
        for version in ["one", "two"] {
            let work = folder.0.join(version);
            build(&work, version);
            unpack(
                &work.join("build"),
                &work.join(PROGRAM),
                &Progress::default(),
            )
            .unwrap();
            put_in_place(&work, &own).unwrap();
            let started = own.join(PROGRAM).join(STARTED);
            assert_eq!(fs::read_to_string(started).unwrap().trim(), version);
        }
        assert!(own.join("data/save").is_file());
        // Without a new one, the old one stays.
        let nothing = folder.0.join("nothing");
        fs::create_dir_all(&nothing).unwrap();
        assert!(put_in_place(&nothing, &own).is_err());
        assert!(own.join(PROGRAM).join(STARTED).is_file());
    }

    #[test]
    fn what_does_not_unpack_is_refused() {
        let folder = Folder::new("broken");
        let path = folder.0.join("build");
        fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        let unpacked = unpack(&path, &folder.0.join(PROGRAM), &Progress::default());
        assert!(unpacked.is_err());
    }
}
