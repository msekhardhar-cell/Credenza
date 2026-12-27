//! Changing files: copying, moving, renaming, making folders, and deleting. On a thread of its
//! own, as it can take long.
//!
//! What must hold, whatever goes wrong (ADR-0074):
//!
//! - Nothing is overwritten. What is to be replaced goes to the trash first.
//! - A copy has a name of its own that is hidden, until it is complete and on the disk.
//! - What is moved to another disk is only deleted once all of it is there.
//! - A link is copied as a link, and deleting one leaves alone what it leads to.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, FileTimes, Metadata, Permissions};
use std::io::{self, ErrorKind, Read};
use std::ops::RangeInclusive;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::names::{free, name_of};

/// How much to copy before it is written to the disk. Until that is done nothing can be stopped, and
/// a slow disk would seem to be done long before it is. So it depends on how fast the disk is.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Stretch(u64);

impl Stretch {
    const FIRST: Self = Self(1 << 20);
    const LEAST: u64 = 256 << 10;
    /// More is not faster, and would take long on a disk that becomes slow all at once, as USB
    /// sticks do.
    const MOST: u64 = 32 << 20;
    /// How long one is to take.
    const TAKES: RangeInclusive<Duration> = Duration::from_millis(250)..=Duration::from_millis(500);

    /// The one to follow this one, which took so long.
    fn after(self, took: Duration) -> Self {
        Self(if took < *Self::TAKES.start() {
            (self.0 * 2).min(Self::MOST)
        } else if took > *Self::TAKES.end() {
            (self.0 / 2).max(Self::LEAST)
        } else {
            self.0
        })
    }
}

/// What to do where there is something of the same name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clash {
    /// Give the new one another name.
    KeepBoth,
    /// Move the old one to the trash.
    Replace,
    /// Leave the new one where it is.
    Skip,
}

/// Something to do with files.
#[derive(Clone, PartialEq, Debug)]
pub enum Task {
    /// Copy these to a folder, or move them there.
    Transfer {
        paths: Vec<PathBuf>,
        into: PathBuf,
        moves: bool,
        clash: Clash,
    },
    /// Move these to the trash.
    Trash(Vec<PathBuf>),
    /// Delete these for good.
    Delete(Vec<PathBuf>),
    /// Give this another name.
    Rename(PathBuf, OsString),
    /// Make a folder in this one.
    NewFolder(PathBuf, OsString),
}

/// Why something was not done.
#[derive(Debug)]
pub enum Why {
    /// What the system says.
    Io(io::Error),
    /// It was to go into itself.
    IntoItself,
    /// There is something of that name.
    Exists,
    /// It is neither a file nor a folder nor a link.
    Special,
    /// The disk has no links, such as this one.
    Link(String),
    /// The disk does not take this name.
    Name(String),
    /// It cannot go to the trash, for this reason.
    Trash(String),
    /// It was copied, but cannot be deleted where it was.
    StillThere(io::Error),
    /// The user has had enough.
    Stopped,
}

impl From<io::Error> for Why {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// What came of a [`Task`].
#[derive(Default, Debug)]
pub struct Outcome {
    /// What there is now that was not there.
    pub made: Vec<PathBuf>,
    /// What was not done, and why.
    pub failed: Vec<(PathBuf, Why)>,
    /// Whether the thread that did it is gone without a word.
    pub is_lost: bool,
}

/// What came of giving something the name at `path`. FAT has none with a colon, for one.
fn named<T>(path: &Path, result: io::Result<T>) -> Result<T, Why> {
    result.map_err(|error| match error.kind() {
        ErrorKind::InvalidInput | ErrorKind::InvalidFilename => Why::Name(name_of(path)),
        _ => Why::Io(error),
    })
}

/// How far a [`Task`] is.
#[derive(Default)]
pub struct Progress {
    /// In bytes, of what is copied.
    done: AtomicU64,
    total: AtomicU64,
    stop: AtomicBool,
    /// What it is at.
    name: Mutex<String>,
}

impl Progress {
    /// How many bytes were copied, and how many there are. Nothing if none are.
    pub fn bytes(&self) -> Option<(u64, u64)> {
        let total = self.total.load(Ordering::Relaxed);
        let done = self.done.load(Ordering::Relaxed).min(total);
        (total > 0).then_some((done, total))
    }

    pub fn name(&self) -> String {
        let name = self.name.lock().unwrap_or_else(PoisonError::into_inner);
        name.clone()
    }

    fn is_at(&self, path: &Path) {
        *self.name.lock().unwrap_or_else(PoisonError::into_inner) = name_of(path);
    }

    fn check(&self) -> Result<(), Why> {
        if self.stop.load(Ordering::Relaxed) {
            Err(Why::Stopped)
        } else {
            Ok(())
        }
    }
}

/// How to move something to the trash.
pub type Trash = dyn Fn(&Path) -> Result<(), String> + Send;

/// A [`Task`] that is being done.
pub struct Work {
    pub progress: Arc<Progress>,
    outcome: Receiver<Outcome>,
}

impl Work {
    pub fn start(task: Task, trash: Box<Trash>) -> io::Result<Self> {
        let progress = Arc::new(Progress::default());
        let (sender, outcome) = channel();
        let shared = progress.clone();
        let work = move || {
            // Nobody listens if the window is gone.
            let _ = sender.send(run(&task, &shared, &trash));
        };
        std::thread::Builder::new()
            .name("work".into())
            .spawn(work)?;
        Ok(Self { progress, outcome })
    }

    /// Has it end soon. What is complete stays.
    pub fn stop(&self) {
        self.progress.stop.store(true, Ordering::Relaxed);
    }

    /// What came of it, once it is over.
    pub fn outcome(&self) -> Option<Outcome> {
        match self.outcome.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Outcome {
                is_lost: true,
                ..Outcome::default()
            }),
        }
    }

    /// Waits until it is over.
    pub fn wait(self) {
        let _ = self.outcome.recv();
    }
}

/// Does all of `task`, however much of it fails.
fn run(task: &Task, progress: &Progress, trash: &Trash) -> Outcome {
    let mut outcome = Outcome::default();
    let mut each = |paths: &[PathBuf], act: &dyn Fn(&Path) -> Result<Option<PathBuf>, Why>| {
        for path in paths {
            progress.is_at(path);
            match progress.check().and_then(|()| act(path)) {
                Ok(made) => outcome.made.extend(made),
                Err(Why::Stopped) => return,
                Err(why) => {
                    tracing::warn!(path = %path.display(), ?why, "not done");
                    outcome.failed.push((path.clone(), why));
                }
            }
        }
    };
    match task {
        Task::Transfer {
            paths,
            into,
            moves,
            clash,
        } => {
            let transfer = Transfer {
                into,
                moves: *moves,
                clash: *clash,
                progress,
                trash,
            };
            transfer.measure(paths);
            each(paths, &|path| transfer.bring(path));
        }
        Task::Trash(paths) => each(paths, &|path| {
            path.symlink_metadata()?;
            trash(path).map(|()| None).map_err(Why::Trash)
        }),
        Task::Delete(paths) => each(paths, &|path| Ok(remove(path).map(|()| None)?)),
        Task::Rename(path, name) => {
            let to = path.with_file_name(name);
            each(std::slice::from_ref(path), &|path| {
                // On some disks names that differ only in case are the same.
                if exists(&to) && !is_same(path, &to) {
                    return Err(Why::Exists);
                }
                named(&to, fs::rename(path, &to))?;
                Ok(Some(to.clone()))
            });
        }
        Task::NewFolder(into, name) => {
            each(&[into.join(name)], &|path| match fs::create_dir(path) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => Err(Why::Exists),
                made => named(path, made).map(|()| Some(path.into())),
            })
        }
    }
    outcome
}

/// Copying to a folder, or moving there.
struct Transfer<'a> {
    into: &'a Path,
    moves: bool,
    clash: Clash,
    progress: &'a Progress,
    trash: &'a Trash,
}

impl Transfer<'_> {
    /// Looks how much there is to copy.
    fn measure(&self, paths: &[PathBuf]) {
        let device = self.into.metadata().map(|into| into.dev()).ok();
        for path in paths {
            let from = path.symlink_metadata().map(|from| from.dev()).ok();
            if !self.moves || from != device {
                self.progress.is_at(path);
                let size = size(path, self.progress);
                self.progress.total.fetch_add(size, Ordering::Relaxed);
            }
        }
    }

    /// Copies or moves what is at `from`, and returns where it is then, if it did.
    fn bring(&self, from: &Path) -> Result<Option<PathBuf>, Why> {
        let metadata = from.symlink_metadata()?;
        let name = from.file_name().ok_or(Why::IntoItself)?;
        let into = self.into.canonicalize()?;
        if metadata.is_dir() && into.starts_with(from.canonicalize()?) {
            return Err(Why::IntoItself);
        }
        let parent = from.parent().map(Path::canonicalize).transpose()?;
        let is_here = parent.as_deref() == Some(&*into);
        if is_here && self.moves {
            return Ok(None);
        }
        let is_folder = metadata.is_dir();
        let is_taken = exists(&self.into.join(name));
        let replaces = match self.clash {
            _ if !is_taken || is_here => false,
            Clash::KeepBoth => false,
            Clash::Replace => true,
            Clash::Skip => return Ok(None),
        };
        // The short way, where nothing can go wrong in between.
        if self.moves && !replaces {
            let to = self.free(name, is_folder);
            match fs::rename(from, &to) {
                Err(error) if error.kind() == ErrorKind::CrossesDevices => {}
                moved => return named(&to, moved).map(|()| Some(to.clone())),
            }
        }
        let beside = self.beside();
        let is_moved = self.moves && fs::rename(from, &beside).is_ok();
        // Gives up with everything as it was.
        let undo = |why| {
            let undone = if is_moved {
                fs::rename(&beside, from)
            } else {
                remove(&beside)
            };
            if let Err(error) = undone
                && error.kind() != ErrorKind::NotFound
            {
                tracing::error!(path = %beside.display(), %error, "something is left over");
            }
            why
        };
        if !is_moved {
            Copying::new(self.progress)
                .all(from, &beside)
                .map_err(undo)?;
        }
        if replaces {
            let old = self.into.join(name);
            (self.trash)(&old).map_err(|error| undo(Why::Trash(error)))?;
        }
        let to = self.free(name, is_folder);
        named(&to, fs::rename(&beside, &to)).map_err(undo)?;
        write_down(self.into);
        if self.moves && !is_moved {
            match remove(from) {
                // It was in what was replaced.
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    return Err(Why::StillThere(error));
                }
                _ => {}
            }
        }
        Ok(Some(to))
    }

    /// Where something called `name` can go.
    fn free(&self, name: &OsStr, is_folder: bool) -> PathBuf {
        let is_taken = |name: &OsStr| exists(&self.into.join(name));
        self.into.join(free(name, is_folder, is_taken))
    }

    /// A place in the folder for what is not complete.
    fn beside(&self) -> PathBuf {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let names = std::iter::repeat_with(|| {
            let count = COUNT.fetch_add(1, Ordering::Relaxed);
            let name = format!(".file-explorer-{}-{count}.part", std::process::id());
            self.into.join(name)
        });
        let mut names = names.filter(|path| !exists(path));
        names.next().unwrap_or_default()
    }
}

/// Copying something with all there is in it.
struct Copying<'a> {
    progress: &'a Progress,
    stretch: Stretch,
    /// When it began, and how much of it is copied.
    begun: Instant,
    copied: u64,
    /// The files that may not be on the disk yet.
    unwritten: Vec<PathBuf>,
    /// What folders are to be in the end. One that nobody may write to could not be filled.
    folders: Vec<(PathBuf, Metadata)>,
}

impl<'a> Copying<'a> {
    fn new(progress: &'a Progress) -> Self {
        Self {
            progress,
            stretch: Stretch::FIRST,
            begun: Instant::now(),
            copied: 0,
            unwritten: Vec::new(),
            folders: Vec::new(),
        }
    }

    /// Copies what is at `from` to `to`, where nothing is, and has it written to the disk.
    fn all(mut self, from: &Path, to: &Path) -> Result<(), Why> {
        self.copy(from, to)?;
        self.write()?;
        // Those within others come later in the list.
        for (folder, metadata) in self.folders.iter().rev() {
            write_down(folder);
            keep(folder, metadata);
        }
        Ok(())
    }

    fn copy(&mut self, from: &Path, to: &Path) -> Result<(), Why> {
        self.progress.check()?;
        let metadata = from.symlink_metadata()?;
        if metadata.is_symlink() {
            let link = std::os::unix::fs::symlink(fs::read_link(from)?, to);
            link.map_err(|error| match error.kind() {
                ErrorKind::PermissionDenied | ErrorKind::Unsupported => Why::Link(name_of(from)),
                _ => Why::Io(error),
            })?;
        } else if metadata.is_dir() {
            named(to, fs::create_dir(to))?;
            for entry in fs::read_dir(from)? {
                let entry = entry?;
                self.copy(&entry.path(), &to.join(entry.file_name()))?;
            }
            self.folders.push((to.into(), metadata));
        } else if metadata.is_file() {
            self.progress.is_at(from);
            self.copy_file(from, to)?;
            keep(to, &metadata);
            self.unwritten.push(to.into());
        } else {
            return Err(Why::Special);
        }
        Ok(())
    }

    fn copy_file(&mut self, from: &Path, to: &Path) -> Result<(), Why> {
        let from = File::open(from)?;
        let mut to = named(to, File::create_new(to))?;
        loop {
            self.progress.check()?;
            let left = self.stretch.0 - self.copied;
            // By the system, which shares the blocks where the disk can.
            let copied = io::copy(&mut (&from).take(left), &mut to)?;
            if copied == 0 {
                return Ok(());
            }
            self.copied += copied;
            if copied == left {
                to.sync_data()?;
                self.write()?;
            }
            self.progress.done.fetch_add(copied, Ordering::Relaxed);
        }
    }

    /// Has all files that are complete written to the disk, and begins another stretch.
    fn write(&mut self) -> Result<(), Why> {
        for file in std::mem::take(&mut self.unwritten) {
            self.progress.check()?;
            File::open(file)?.sync_all()?;
        }
        self.stretch = self.stretch.after(self.begun.elapsed());
        self.begun = Instant::now();
        self.copied = 0;
        Ok(())
    }
}

/// Gives what is at `path` the permissions and the time of `metadata`. Not every disk can.
fn keep(path: &Path, metadata: &Metadata) {
    let set = || {
        let file = File::open(path)?;
        if let Ok(modified) = metadata.modified() {
            file.set_times(FileTimes::new().set_modified(modified))?;
        }
        let permissions: Permissions = metadata.permissions();
        fs::set_permissions(path, permissions)
    };
    if let Err(error) = set() {
        tracing::debug!(path = %path.display(), %error, "not all is as it was");
    }
}

/// Has the names in the folder at `path` written to the disk. Not every one can.
fn write_down(path: &Path) {
    if let Err(error) = File::open(path).and_then(|folder| folder.sync_all()) {
        tracing::debug!(path = %path.display(), %error, "cannot write down a folder");
    }
}

/// How large all files at `path` are.
fn size(path: &Path, progress: &Progress) -> u64 {
    let Ok(metadata) = path.symlink_metadata() else {
        return 0;
    };
    if progress.check().is_err() || !metadata.is_dir() {
        return if metadata.is_file() {
            metadata.len()
        } else {
            0
        };
    }
    let entries = fs::read_dir(path).into_iter().flatten().flatten();
    entries.map(|entry| size(&entry.path(), progress)).sum()
}

/// Whether there is anything at `path`, such as a link that leads nowhere.
fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

fn is_same(a: &Path, b: &Path) -> bool {
    let id = |path: &Path| path.symlink_metadata().map(|file| (file.dev(), file.ino()));
    matches!((id(a), id(b)), (Ok(a), Ok(b)) if a == b)
}

/// Deletes what is at `path`, for good. Of a link only that.
fn remove(path: &Path) -> io::Result<()> {
    if path.symlink_metadata()?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testing::TempDir;

    /// Does `task` with a trash that is the folder `trash`.
    fn done(task: &Task, trash: &Path) -> Outcome {
        fs::create_dir_all(trash).unwrap();
        let trash = trash.to_path_buf();
        run(task, &Progress::default(), &move |path: &Path| {
            let to = trash.join(path.file_name().unwrap());
            fs::rename(path, to).map_err(|error| error.to_string())
        })
    }

    fn transfer(dir: &TempDir, from: &[&str], moves: bool, clash: Clash) -> Outcome {
        let task = Task::Transfer {
            paths: from.iter().map(|name| dir.path().join(name)).collect(),
            into: dir.path().join("to"),
            moves,
            clash,
        };
        done(&task, &dir.path().join("trash"))
    }

    fn made(outcome: &Outcome) -> Vec<String> {
        assert!(outcome.failed.is_empty(), "{outcome:?}");
        outcome.made.iter().map(|path| name_of(path)).collect()
    }

    #[test]
    fn copying_keeps_everything_as_it_was() {
        let dir = TempDir::new("copy").with(&[("a/b/c.txt", "abc"), ("a/d", "d"), ("to/x", "")]);
        let at = |name: &str| dir.path().join(name);
        std::os::unix::fs::symlink("/nowhere", at("a/link")).unwrap();
        fs::set_permissions(at("a/d"), Permissions::from_mode(0o750)).unwrap();
        // A folder that nobody may write to.
        fs::set_permissions(at("a/b"), Permissions::from_mode(0o555)).unwrap();
        let old = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let file = File::open(at("a/d")).unwrap();
        file.set_times(FileTimes::new().set_modified(old)).unwrap();
        let outcome = transfer(&dir, &["a"], false, Clash::KeepBoth);
        assert_eq!(made(&outcome), ["a"]);
        let all = dir.all();
        let of = |prefix: &str| -> Vec<String> {
            let names = all.iter().filter_map(|name| name.strip_prefix(prefix));
            names.map(String::from).collect()
        };
        assert_eq!(of("to/a/"), ["", "b/", "b/c.txt", "d", "link"]);
        assert_eq!(of("a/"), of("to/a/"));
        assert_eq!(dir.read("to/a/b/c.txt"), "abc");
        assert_eq!(
            fs::read_link(at("to/a/link")).unwrap(),
            Path::new("/nowhere")
        );
        let copy = at("to/a/d").metadata().unwrap();
        assert_eq!(copy.permissions().mode() & 0o777, 0o750);
        assert_eq!(copy.modified().unwrap(), old);
        let folder = at("to/a/b").metadata().unwrap();
        assert_eq!(folder.permissions().mode() & 0o777, 0o555);
        for name in ["a/b", "to/a/b"] {
            fs::set_permissions(at(name), Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn nothing_is_overwritten() {
        let files = [("a.txt", "new"), ("to/a.txt", "old")];
        for moves in [false, true] {
            let dir = TempDir::new(&format!("both-{moves}")).with(&files);
            let outcome = transfer(&dir, &["a.txt"], moves, Clash::KeepBoth);
            assert_eq!(made(&outcome), ["a (2).txt"]);
            assert_eq!(
                (dir.read("to/a.txt"), dir.read("to/a (2).txt")),
                ("old".into(), "new".into())
            );
            assert_eq!(dir.path().join("a.txt").exists(), !moves);

            let dir = TempDir::new(&format!("skip-{moves}")).with(&files);
            let outcome = transfer(&dir, &["a.txt"], moves, Clash::Skip);
            assert!(made(&outcome).is_empty());
            assert_eq!(
                (dir.read("to/a.txt"), dir.read("a.txt")),
                ("old".into(), "new".into())
            );

            let dir = TempDir::new(&format!("replace-{moves}")).with(&files);
            let outcome = transfer(&dir, &["a.txt"], moves, Clash::Replace);
            assert_eq!(made(&outcome), ["a.txt"]);
            assert_eq!(
                (dir.read("to/a.txt"), dir.read("trash/a.txt")),
                ("new".into(), "old".into())
            );
            assert_eq!(dir.path().join("a.txt").exists(), !moves);
        }
    }

    #[test]
    fn what_cannot_go_to_the_trash_is_not_replaced() {
        for moves in [false, true] {
            let name = format!("no-trash-{moves}");
            let dir = TempDir::new(&name).with(&[("a", "new"), ("to/a", "old")]);
            let before = dir.all();
            let task = Task::Transfer {
                paths: vec![dir.path().join("a")],
                into: dir.path().join("to"),
                moves,
                clash: Clash::Replace,
            };
            let trash = |_: &Path| Err("there is none".to_string());
            let outcome = run(&task, &Progress::default(), &trash);
            assert!(
                matches!(&outcome.failed[..], [(_, Why::Trash(_))]),
                "{outcome:?}"
            );
            assert_eq!(dir.all(), before);
            assert_eq!(
                (dir.read("a"), dir.read("to/a")),
                ("new".into(), "old".into())
            );
        }
    }

    #[test]
    fn a_folder_does_not_go_into_itself_or_where_it_is() {
        let dir = TempDir::new("itself").with(&[("to/in/file", "x")]);
        for moves in [false, true] {
            let task = |from: &str, into: &str| Task::Transfer {
                paths: vec![dir.path().join(from)],
                into: dir.path().join(into),
                moves,
                clash: Clash::Replace,
            };
            let trash = dir.path().join("trash");
            for (from, into) in [("to", "to/in"), ("to", "to")] {
                let outcome = done(&task(from, into), &trash);
                assert!(
                    matches!(&outcome.failed[..], [(_, Why::IntoItself)]),
                    "{outcome:?}"
                );
            }
            // A copy beside the original is another one, whatever was chosen.
            let outcome = done(&task("to/in", "to"), &trash);
            let expected: &[&str] = if moves { &[] } else { &["in (2)"] };
            assert_eq!(made(&outcome), expected);
        }
        assert_eq!(dir.read("to/in/file"), "x");
        assert_eq!(dir.read("to/in (2)/file"), "x");
    }

    #[test]
    fn moving_to_another_disk_leaves_nothing_behind() {
        let shared = Path::new("/dev/shm");
        let here = TempDir::within(Path::new(env!("CARGO_MANIFEST_DIR")), "disk");
        let here = here.with(&[("a/b", "123"), ("c", "45")]);
        let device = |path: &Path| path.metadata().map(|at| at.dev()).ok();
        if !shared.is_dir() || device(shared) == device(here.path()) {
            return;
        }
        let there = TempDir::within(shared, "disk");
        let progress = Progress::default();
        let task = Task::Transfer {
            paths: vec![here.path().join("a"), here.path().join("c")],
            into: there.path().into(),
            moves: true,
            clash: Clash::Skip,
        };
        let outcome = run(&task, &progress, &|_: &Path| Ok(()));
        assert_eq!(made(&outcome), ["a", "c"]);
        assert_eq!(there.all(), ["a/", "a/b", "c"]);
        assert!(here.all().is_empty());
        assert_eq!(progress.bytes(), Some((5, 5)));
    }

    #[test]
    fn a_stretch_is_as_long_as_the_disk_is_fast() {
        // What is copied at a time in the end, from `first` on, at so many bytes in a second.
        let settled = |first: Stretch, speed: u64| {
            let next = |stretch: &Stretch| {
                let took = Duration::from_secs_f64(stretch.0 as f64 / speed as f64);
                Some(stretch.after(took))
            };
            std::iter::successors(Some(first), next).nth(20).unwrap()
        };
        assert_eq!(settled(Stretch::FIRST, 1 << 30), Stretch(Stretch::MOST));
        assert_eq!(settled(Stretch::FIRST, 1 << 10), Stretch(Stretch::LEAST));
        for speed in [2 << 20, 5 << 20, 20 << 20, 60 << 20] {
            // Also if the disk was fast until now.
            for first in [Stretch::FIRST, Stretch(Stretch::MOST)] {
                let takes = Duration::from_secs_f64(settled(first, speed).0 as f64 / speed as f64);
                assert!(Stretch::TAKES.contains(&takes), "{speed}: {takes:?}");
            }
        }
    }

    #[test]
    fn files_of_any_size_are_copied_whole() {
        let dir = TempDir::new("sizes").with(&[("from/x", ""), ("to/x", "")]);
        let first = Stretch::FIRST.0 as usize;
        let sizes = [0, 1, first - 1, first, first + 1, 5 * first + 7];
        let content = |size: usize| (0..size).map(|at| (at % 251) as u8).collect::<Vec<_>>();
        for size in sizes {
            fs::write(dir.path().join(format!("from/{size}")), content(size)).unwrap();
        }
        let progress = Progress::default();
        let copying = Copying::new(&progress);
        copying
            .all(&dir.path().join("from"), &dir.path().join("to/from"))
            .unwrap();
        for size in sizes {
            let copy = fs::read(dir.path().join(format!("to/from/{size}"))).unwrap();
            assert!(copy == content(size), "{size}");
        }
        let all = sizes.iter().sum::<usize>() as u64;
        assert_eq!(progress.done.load(Ordering::Relaxed), all);
    }

    #[test]
    fn what_was_stopped_leaves_no_trace() {
        let dir = TempDir::new("stop").with(&[("a/b", "1"), ("a/c", "2"), ("to/x", "")]);
        let before = dir.all();
        let progress = Progress::default();
        let transfer = Transfer {
            into: &dir.path().join("to"),
            moves: false,
            clash: Clash::KeepBoth,
            progress: &progress,
            trash: &|_: &Path| Ok(()),
        };
        // Stopped after the first of the two files.
        let beside = transfer.beside();
        let mut copying = Copying::new(&progress);
        fs::create_dir(&beside).unwrap();
        copying
            .copy(&dir.path().join("a/b"), &beside.join("b"))
            .unwrap();
        progress.stop.store(true, Ordering::Relaxed);
        let stopped = copying.copy(&dir.path().join("a/c"), &beside.join("c"));
        assert!(matches!(stopped, Err(Why::Stopped)));
        remove(&beside).unwrap();
        assert!(matches!(
            transfer.bring(&dir.path().join("a")),
            Err(Why::Stopped)
        ));
        assert_eq!(dir.all(), before);
    }

    #[test]
    fn a_copy_that_fails_leaves_no_trace() {
        let dir = TempDir::new("fail").with(&[("a/b", "1"), ("a/c", "2"), ("to/x", "")]);
        fs::set_permissions(dir.path().join("a/c"), Permissions::from_mode(0o000)).unwrap();
        if File::open(dir.path().join("a/c")).is_ok() {
            return; // by root
        }
        let before = dir.all();
        let outcome = transfer(&dir, &["a"], false, Clash::KeepBoth);
        let failed = &outcome.failed[..];
        assert!(matches!(failed, [(_, Why::Io(_))]), "{outcome:?}");
        fs::remove_dir(dir.path().join("trash")).unwrap();
        assert_eq!(dir.all(), before);
    }

    #[test]
    fn deleting_a_link_leaves_what_it_leads_to() {
        let dir = TempDir::new("delete").with(&[("a/b", "1"), ("c/d", "2")]);
        let at = |name: &str| dir.path().join(name);
        std::os::unix::fs::symlink(at("c"), at("a/to c")).unwrap();
        std::os::unix::fs::symlink(at("c"), at("link")).unwrap();
        let outcome = done(
            &Task::Delete(vec![at("a"), at("link"), at("none")]),
            &at("trash"),
        );
        assert_eq!(outcome.failed.len(), 1);
        assert_eq!(dir.all(), ["c/", "c/d", "trash/"]);
        let outcome = done(&Task::Trash(vec![at("c")]), &at("trash"));
        assert!(made(&outcome).is_empty());
        assert_eq!(dir.all(), ["trash/", "trash/c/", "trash/c/d"]);
    }

    #[test]
    fn a_new_name_has_to_be_free() {
        let dir = TempDir::new("rename").with(&[("a", "1"), ("b", "2")]);
        let at = |name: &str| dir.path().join(name);
        let trash = at("trash");
        let outcome = done(&Task::Rename(at("a"), "b".into()), &trash);
        assert!(matches!(&outcome.failed[..], [(_, Why::Exists)]));
        let outcome = done(&Task::NewFolder(at(""), "b".into()), &trash);
        assert!(matches!(&outcome.failed[..], [(_, Why::Exists)]));
        assert_eq!(
            made(&done(&Task::Rename(at("a"), "c".into()), &trash)),
            ["c"]
        );
        assert_eq!(
            made(&done(&Task::NewFolder(at(""), "d".into()), &trash)),
            ["d"]
        );
        assert_eq!(dir.all(), ["b", "c", "d/", "trash/"]);
    }

    #[test]
    fn it_works_on_a_thread() {
        let dir = TempDir::new("thread");
        let task = Task::NewFolder(dir.path().into(), "new".into());
        let work = Work::start(task, Box::new(|_: &Path| Ok(()))).unwrap();
        let outcome = loop {
            if let Some(outcome) = work.outcome() {
                break outcome;
            }
            std::thread::yield_now();
        };
        assert_eq!(made(&outcome), ["new"]);
        assert!(work.outcome().unwrap().is_lost);
        work.wait();
    }
}
