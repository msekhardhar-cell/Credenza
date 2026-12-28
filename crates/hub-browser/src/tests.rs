use std::io::Cursor;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use aws_lc_rs::digest::{SHA256, digest};
use hub_traits::HttpError;

use super::*;

/// A folder for one test, deleted with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("hub-browser-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        let _ = fs::remove_dir_all(&folder);
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What GitHub has.
#[derive(Default)]
struct GitHub {
    /// The newest version, and nothing without a network.
    version: Option<&'static str>,
    /// Whether what is said about its file is wrong.
    is_damaged: bool,
    /// What was asked for.
    asked: Vec<String>,
}

#[derive(Clone, Default)]
struct Network(Arc<Mutex<GitHub>>);

impl Network {
    fn has(&self, version: Option<&'static str>, is_damaged: bool) {
        let mut github = self.0.lock().unwrap();
        (github.version, github.is_damaged) = (version, is_damaged);
    }

    /// How much was asked for since the last time: whether there is a newer one, and its file.
    fn asked(&self) -> usize {
        std::mem::take(&mut self.0.lock().unwrap().asked).len()
    }
}

impl Downloads for Network {
    fn open(&self, url: &str, _: u64) -> Result<Box<dyn Read>, HttpError> {
        let mut github = self.0.lock().unwrap();
        github.asked.push(url.into());
        let version = github.version;
        let version = version.ok_or_else(|| HttpError::Network("host not found".into()))?;
        let build = format!(
            "#!/bin/sh\n[ \"$1\" = --appimage-extract ] || exit 1\n\
             mkdir squashfs-root && echo {version} > squashfs-root/AppRun\n"
        );
        let checksum = digest(&SHA256, build.as_bytes());
        let checksum = checksum.as_ref().iter().map(|byte| format!("{byte:02x}"));
        let mut checksum: String = checksum.collect();
        if github.is_damaged {
            checksum = "0".repeat(64);
        }
        let body = if url == release::address() {
            release::tests::says(version, &checksum, build.len() as u64)
        } else {
            build
        };
        Ok(Box::new(Cursor::new(body)))
    }
}

const DAY: i64 = 24 * 60 * 60;

fn browser(folder: &Folder, network: &Network) -> Browser {
    Browser::open(folder.0.clone(), Arc::new(network.clone()))
}

/// Waits until nothing goes on, and returns why it failed.
fn follow(browser: &Browser) -> Option<String> {
    let since = Instant::now();
    let mut failed = None;
    while browser.is_busy() {
        assert!(since.elapsed() < Duration::from_secs(30), "it hangs");
        if let Some(Change::Failed(why)) = browser.changes() {
            failed = Some(why);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    failed
}

/// The version of the program that is there.
fn there(folder: &Folder) -> Option<String> {
    let program = fs::read_to_string(folder.0.join(PROGRAM).join(STARTED)).ok()?;
    Some(program.trim().into())
}

#[test]
fn it_comes_by_itself_only_where_hub_is_new() {
    let (folder, network) = (Folder::new("new"), Network::default());
    network.has(Some("1.0-1"), false);
    let browser = browser(&folder, &network);
    browser.begin(false, 0);
    assert!(!browser.is_busy() && browser.launch_plan().is_none());
    assert_eq!((browser.state(), network.asked()), (State::NotInstalled, 0));

    browser.begin(true, 0);
    assert_eq!(browser.state(), State::Installing(0));
    assert_eq!(follow(&browser), None);
    assert_eq!(browser.state(), State::Ready);
    assert_eq!(there(&folder).as_deref(), Some("1.0-1"));
    assert!(browser.launch_plan().is_some());
}

#[test]
fn a_newer_one_is_looked_for_once_a_day() {
    let (folder, network) = (Folder::new("daily"), Network::default());
    network.has(Some("1.0-1"), false);
    browser(&folder, &network).begin(false, 0);
    let first = browser(&folder, &network);
    first.install(0);
    follow(&first);
    // What the user changes stays.
    let preferences = folder.0.join(launch::PROFILE).join("Default/Preferences");
    assert!(preferences.is_file());
    fs::write(&preferences, "mine").unwrap();
    network.asked();

    // Another Hub remembers it.
    let later = browser(&folder, &network);
    network.has(Some("1.1-1"), false);
    later.begin(false, DAY - 1);
    assert!(!later.is_busy());
    later.begin(false, DAY);
    assert_eq!(later.state(), State::Ready, "the old one can be opened");
    follow(&later);
    assert_eq!(
        (there(&folder).as_deref(), network.asked()),
        (Some("1.1-1"), 2)
    );
    assert_eq!(fs::read_to_string(&preferences).unwrap(), "mine");

    // The same one is not downloaded again, and an older one is no news.
    for (version, day) in [("1.1-1", 2), ("1.0-1", 3)] {
        network.has(Some(version), false);
        later.begin(false, DAY * day);
        assert_eq!(follow(&later), None);
        assert_eq!(
            (there(&folder).as_deref(), network.asked()),
            (Some("1.1-1"), 1)
        );
    }
}

#[test]
fn what_breaks_off_goes_on_at_the_next_start() {
    let (folder, network) = (Folder::new("broken"), Network::default());
    let first = browser(&folder, &network);
    first.begin(true, 0);
    // Nobody asked for it, so nobody is told.
    assert_eq!(follow(&first), None);
    assert_eq!(first.state(), State::NotInstalled);
    first.install(0);
    assert!(follow(&first).unwrap().contains("host not found"));

    network.has(Some("1.0-1"), false);
    let next = browser(&folder, &network);
    next.begin(false, 1);
    follow(&next);
    assert_eq!(next.state(), State::Ready);

    // The old one stays if the new one is damaged, or does not come.
    for (version, is_damaged) in [(Some("1.1-1"), true), (None, false)] {
        network.has(version, is_damaged);
        next.begin(false, DAY * 9);
        assert_eq!(follow(&next), None);
        assert_eq!(there(&folder).as_deref(), Some("1.0-1"));
    }
    assert!(next.kept.borrow().is_due(DAY * 9), "it is tried again");
}

#[test]
fn it_is_not_replaced_while_it_may_run() {
    let (folder, network) = (Folder::new("runs"), Network::default());
    network.has(Some("1.0-1"), false);
    let browser = browser(&folder, &network);
    browser.install(0);
    follow(&browser);

    network.has(Some("1.1-1"), false);
    browser.pause();
    browser.begin(false, DAY);
    let work = folder.0.join(WORK);
    let since = Instant::now();
    while !work.join("2").join(PROGRAM).join(STARTED).exists() {
        assert!(since.elapsed() < Duration::from_secs(30), "it hangs");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(200));
    assert!(browser.is_busy());
    assert_eq!(there(&folder).as_deref(), Some("1.0-1"));
    browser.resume();
    follow(&browser);
    assert_eq!(there(&folder).as_deref(), Some("1.1-1"));
}

#[test]
fn what_is_removed_does_not_come_back() {
    let (folder, network) = (Folder::new("removed"), Network::default());
    network.has(Some("1.0-1"), false);
    let first = browser(&folder, &network);
    let profile = folder.0.join(launch::PROFILE);
    for with_data in [false, true] {
        first.install(0);
        follow(&first);
        first.remove(with_data).unwrap();
        assert_eq!(
            (first.state(), profile.exists()),
            (State::NotInstalled, !with_data)
        );
    }
    let next = browser(&folder, &network);
    next.begin(false, DAY * 9);
    assert!(!next.is_busy());

    // Nor does one that was still on its way.
    next.pause();
    next.install(0);
    next.remove(true).unwrap();
    next.resume();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!((next.state(), there(&folder)), (State::NotInstalled, None));
}
