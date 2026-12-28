//! What is done for one emulator, on a thread of its own.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use aws_lc_rs::digest::{self, SHA256};
use hub_players::bios::Needs;
use hub_players::checksum;
use hub_players::download::Download;
use hub_players::emulator::{Build, Emulators, PROGRAM, STARTED};
use hub_traits::Downloads;

use crate::gate::Gate;
use crate::supplies::Supplies;
use crate::{End, LOOK_EVERY, Outcome};

/// The largest build there can be. They are around 100 MB.
const MAX_SIZE: u64 = 1 << 30;
/// How far it is once everything is downloaded, in percent.
const DOWNLOADED: u64 = 95;
/// How long a program that was just written may be of use to somebody else.
const BUSY: Duration = Duration::from_secs(10);
/// How long unpacking may take.
const UNPACKING: Duration = Duration::from_secs(300);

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
    /// Whether it is not wanted any more.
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

    /// Whether something could not be downloaded, which can be there another time.
    pub fn broke_off(&self) -> bool {
        self.broke_off.load(Ordering::Relaxed)
    }

    /// Says how much there is to download, in bytes.
    pub fn expect(&self, size: u64) {
        self.size.store(size, Ordering::Relaxed);
    }

    /// Has it stop, and change nothing any more.
    pub fn cancel(&self) {
        self.is_cancelled.store(true, Ordering::Relaxed);
    }

    /// How far it is.
    pub fn percent(&self) -> u8 {
        let size = self.size.load(Ordering::Relaxed).max(1);
        let downloaded = self.downloaded.load(Ordering::Relaxed).min(size);
        u8::try_from(downloaded * DOWNLOADED / size).unwrap_or_default()
    }
}

/// What is to be done for an emulator.
pub struct Task {
    pub id: String,
    pub emulators: Emulators,
    pub downloads: Arc<dyn Downloads>,
    pub gate: Arc<Gate>,
    /// What to install of it, if that is not there.
    pub build: Option<Build>,
    /// The BIOS files that it is to have.
    pub needs: Needs,
    /// Where these can be.
    pub folders: Vec<PathBuf>,
}

impl Task {
    /// Does all of it in the folder `work`, which is gone afterwards.
    pub fn run(&self, work: &Path, progress: &Progress) -> End {
        let version = self.prepare(work, progress).and_then(|version| {
            if version.is_some() {
                self.put_in_place(work, progress)?;
            }
            Ok(version)
        });
        delete(work);
        let outcome = match version {
            Ok(Some(version)) => {
                tracing::info!(id = self.id, version, "installed an emulator");
                Outcome::Installed(version)
            }
            Ok(None) => Outcome::UpToDate,
            Err(error) => {
                tracing::error!(id = self.id, "cannot install an emulator: {error:#}");
                Outcome::Failed(format!("{error:#}"))
            }
        };
        End {
            outcome,
            broke_off: progress.broke_off(),
        }
    }

    /// Downloads and unpacks the build in the folder `work`, if there is one to install, and
    /// returns its version. BIOS files are where they belong afterwards.
    fn prepare(&self, work: &Path, progress: &Progress) -> Result<Option<String>> {
        let needs = (self.emulators.clone(), self.needs.clone());
        let supplies = Supplies::look(&self.id, needs, &self.folders, progress);
        let size = self.build.map_or(0, |build| build.file.size);
        let all = size.saturating_add(supplies.size());
        progress.expect(all);
        let build = || {
            let Some(build) = self.build else {
                return Ok(None);
            };
            fs::create_dir_all(work)?;
            let file = work.join("build");
            download(&*self.downloads, &build.file, &file, progress)?;
            unpack(&file, &work.join(PROGRAM), progress)?;
            Ok(Some(build.version.into()))
        };
        let version = build();
        let new = work.join(PROGRAM).join(STARTED);
        let program = match &version {
            Ok(Some(_)) => new,
            _ => self
                .emulators
                .folder_of(&self.id)
                .join(PROGRAM)
                .join(STARTED),
        };
        supplies.get(&program, work, &*self.downloads, progress);
        version
    }

    /// Has what was unpacked take its place, once nothing is being played: it could be the very
    /// one that is replaced.
    fn put_in_place(&self, work: &Path, progress: &Progress) -> Result<()> {
        // Held until it is all done.
        let _place = self.gate.pass(progress)?;
        put_in_place(work, &self.emulators.folder_of(&self.id))?;
        self.configure();
        Ok(())
    }

    /// Gives the emulator its first configuration, unless it has one.
    fn configure(&self) {
        let Some((path, contents)) = self.emulators.first_configuration(&self.id) else {
            return;
        };
        let write = || {
            fs::create_dir_all(path.parent().unwrap_or(&path))?;
            File::create_new(&path)?.write_all(contents.as_bytes())
        };
        match write() {
            Err(error) if error.kind() != ErrorKind::AlreadyExists => {
                // It asks the user then.
                tracing::warn!(id = self.id, %error, "cannot set up an emulator");
            }
            _ => {}
        }
    }
}

/// Downloads what is `wanted` to `path`.
pub fn download(
    downloads: &dyn Downloads,
    wanted: &Download<'_>,
    path: &Path,
    progress: &Progress,
) -> Result<()> {
    ensure!(wanted.size <= MAX_SIZE, "it is too large");
    let body = downloads.open(wanted.url, wanted.size).map_err(Into::into);
    progress.note(body.and_then(|body| save(body, path, wanted, progress)))
}

/// Writes what is in `body` to `path`, and checks that it is all of `download` and nothing else.
fn save(
    mut body: impl Read,
    path: &Path,
    download: &Download<'_>,
    progress: &Progress,
) -> Result<()> {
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

/// Has `build`, an AppImage, unpack itself in the folder `to`. It cannot be started as it is everywhere: that
/// takes FUSE, which a sandbox does not have.
pub fn unpack(build: &Path, to: &Path, progress: &Progress) -> Result<()> {
    make_executable(build)?;
    fs::create_dir_all(to)?;
    let mut command = Command::new(build);
    command
        .arg("--appimage-extract")
        .current_dir(to)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let unpacking = start_new(&mut command, progress).context("cannot unpack it")?;
    let status = wait(unpacking, UNPACKING, progress)?;
    let is_there = status.success() && to.join(STARTED).exists();
    ensure!(is_there, "it could not be unpacked");
    Ok(fs::remove_file(build)?)
}

/// Starts a program that was just written. A process that another thread starts meanwhile, such as a
/// player, has the file open as well until it is a program itself, and nobody can start it so long.
fn start_new(command: &mut Command, progress: &Progress) -> std::io::Result<Child> {
    let since = Instant::now();
    loop {
        match command.spawn() {
            Err(error)
                if error.kind() == ErrorKind::ExecutableFileBusy
                    && !progress.is_cancelled()
                    && since.elapsed() < BUSY =>
            {
                std::thread::sleep(LOOK_EVERY);
            }
            started => return started,
        }
    }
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

/// Has the program that was unpacked in `work`, as [`PROGRAM`], take its place in the folder `own`.
/// The one that was there is in `work` afterwards.
pub fn put_in_place(work: &Path, own: &Path) -> Result<()> {
    fs::create_dir_all(own)?;
    let (program, old) = (own.join(PROGRAM), work.join("old"));
    move_if_there(&program, &old)?;
    if let Err(error) = fs::rename(work.join(PROGRAM), &program) {
        move_if_there(&old, &program)?;
        return Err(error.into());
    }
    Ok(())
}

/// Moves `from` to `to`, if it exists.
pub fn move_if_there(from: &Path, to: &Path) -> Result<()> {
    match fs::rename(from, to) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Deletes a folder that was worked in, on a thread of its own: there can be thousands of files.
pub fn discard(work: PathBuf) {
    if !work.exists() {
        return;
    }
    let thread = std::thread::Builder::new().name("discard".into());
    if let Err(error) = thread.spawn(move || delete(&work)) {
        tracing::warn!(%error, "cannot delete what is left of an installation");
    }
}

/// Deletes a folder that was worked in, if it exists.
pub fn delete(work: &Path) {
    match fs::remove_dir_all(work) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            tracing::warn!(%error, "cannot delete what is left of an installation");
        }
        _ => {}
    }
}

#[cfg(all(test, unix))]
pub mod tests {
    use std::io::Cursor;

    use hub_traits::HttpError;

    use super::*;

    /// A folder for one test, deleted with it.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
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

    fn download(sha256: &str, size: u64) -> Download<'_> {
        Download {
            url: "",
            sha256,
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

    /// What downloads of any address are.
    pub struct Always(pub Vec<u8>);

    impl Downloads for Always {
        fn open(&self, _: &str, max_bytes: u64) -> Result<Box<dyn Read>, HttpError> {
            let body = Cursor::new(self.0.clone());
            Ok(Box::new(body.take(max_bytes)))
        }
    }

    /// One whose file is `contents`, or should have another checksum.
    pub fn build_of(contents: &str, sha256: Option<&'static str>) -> Build {
        let own = checksum::hexadecimal(digest::digest(&SHA256, contents.as_bytes()).as_ref());
        let file = Download {
            url: "https://example.org/build",
            sha256: sha256.unwrap_or_else(|| own.leak()),
            size: contents.len() as u64,
        };
        Build { version: "7", file }
    }

    /// Installing xemu in `folder`, whose build is `contents`, without BIOS files.
    fn task(folder: &Folder, contents: &str, sha256: Option<&'static str>) -> Task {
        let emulators = Emulators::new(&folder.0, folder.0.join("bios"));
        Task {
            id: "xemu".into(),
            needs: emulators.needs("xemu").only_for(&[]),
            emulators,
            downloads: Arc::new(Always(contents.into())),
            gate: Arc::default(),
            build: Some(build_of(contents, sha256)),
            folders: Vec::new(),
        }
    }

    #[test]
    fn a_download_ends_as_a_program_in_its_place() {
        let folder = Folder::new("whole");
        let work = folder.0.join("work");
        let progress = Progress::default();
        let end = task(&folder, &script("new"), None).run(&work, &progress);
        let installed = End {
            outcome: Outcome::Installed("7".into()),
            broke_off: false,
        };
        assert_eq!(end, installed);
        assert_eq!(progress.percent(), 95, "all is downloaded");
        let own = folder.0.join("xemu");
        assert!(own.join(PROGRAM).join(STARTED).is_file());
        assert!(!work.exists());
        if let Some((configuration, _)) =
            Emulators::new(&folder.0, "/bios").first_configuration("xemu")
        {
            assert!(configuration.is_file());
            // What the user set up in it stays.
            fs::write(&configuration, "mine").unwrap();
            task(&folder, &script("newer"), None).run(&work, &progress);
            assert_eq!(fs::read_to_string(&configuration).unwrap(), "mine");
        }

        let wrong = Some("00");
        let end = task(&folder, &script("bad"), wrong).run(&work, &progress);
        assert!(matches!(end.outcome, Outcome::Failed(why) if why.contains("checksum")));
        assert!(end.broke_off && !work.exists());
        assert!(
            own.join(PROGRAM).join(STARTED).is_file(),
            "the old one stays"
        );
    }

    #[test]
    fn nothing_is_replaced_while_something_is_played() {
        let folder = Folder::new("played");
        let started = folder.0.join("xemu").join(PROGRAM).join(STARTED);
        for gives_up in [true, false] {
            let task = task(&folder, &script("new"), None);
            let (gate, progress) = (task.gate.clone(), Arc::new(Progress::default()));
            gate.set_closed(true);
            let work = folder.0.join("work");
            let thread = {
                let (work, progress) = (work.clone(), progress.clone());
                std::thread::spawn(move || task.run(&work, &progress))
            };
            let since = Instant::now();
            while !work.join(PROGRAM).join(STARTED).exists() {
                if thread.is_finished() {
                    panic!("it is not unpacked: {:?}", thread.join());
                }
                assert!(since.elapsed() < Duration::from_secs(30), "it hangs");
                std::thread::sleep(LOOK_EVERY);
            }
            std::thread::sleep(LOOK_EVERY * 4);
            assert!(!thread.is_finished() && !started.exists());
            if gives_up {
                progress.cancel();
            } else {
                gate.set_closed(false);
            }
            let end = thread.join().unwrap();
            let is_installed = matches!(end.outcome, Outcome::Installed(_));
            assert_eq!((is_installed, started.exists()), (!gives_up, !gives_up));
            assert!(!work.exists());
        }
    }

    /// A build that unpacks to a program with `contents`.
    pub fn script(contents: &str) -> String {
        format!(
            "#!/bin/sh\n[ \"$1\" = --appimage-extract ] || exit 1\n\
             mkdir AppDir && ln -s ./AppDir squashfs-root && echo {contents} > AppDir/AppRun\n"
        )
    }

    fn build(work: &Path, contents: &str) {
        fs::create_dir_all(work).unwrap();
        fs::write(work.join("build"), script(contents)).unwrap();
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
    fn what_somebody_still_has_open_is_waited_for() {
        let folder = Folder::new("busy");
        build(&folder.0, "one");
        let path = folder.0.join("build");
        let open = File::options().append(true).open(&path).unwrap();
        let closing = std::thread::spawn(move || {
            std::thread::sleep(LOOK_EVERY * 4);
            drop(open);
        });
        let to = folder.0.join(PROGRAM);
        unpack(&path, &to, &Progress::default()).unwrap();
        assert!(to.join(STARTED).is_file());
        closing.join().unwrap();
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
