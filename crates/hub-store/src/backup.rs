//! Copies of the database, for when it is damaged.
//!
//! They are in `backups/` beside it, named after when they were made.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::{OpenError, private_file, schema};

/// How many copies are kept.
const KEPT: usize = 3;
const DAY: u64 = 24 * 60 * 60;

/// A copy of a database.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Backup {
    /// Where it is.
    pub path: PathBuf,
    /// When it was made, in seconds since the Unix epoch.
    pub made: u64,
}

/// The copies of the database at `path`, the newest first.
pub fn backups(path: &Path) -> Vec<Backup> {
    let entries = fs::read_dir(folder(path)).into_iter().flatten().flatten();
    let copies = entries.filter_map(|entry| {
        let name = entry.file_name();
        let made = name.to_str()?.strip_prefix("hub-")?.strip_suffix(".db")?;
        Some(Backup {
            path: entry.path(),
            made: made.parse().ok()?,
        })
    });
    let mut copies: Vec<_> = copies.collect();
    copies.sort_by_key(|copy| std::cmp::Reverse(copy.made));
    copies
}

/// Moves the database at `path` out of the way, but keeps it. Returns where it is now.
pub fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let aside = path.with_file_name(format!("hub-damaged-{}.db", now()));
    // The journal belongs to it, and would break another database in its place. First, as
    // a database is of use without its journal, but not the other way round.
    let journal = |path: &Path| path.with_extension("db-journal");
    if journal(path).exists() {
        fs::rename(journal(path), journal(&aside))?;
    }
    fs::rename(path, &aside)?;
    Ok(aside)
}

/// Puts `copy` in the place of the database at `path`, which is set aside.
pub fn go_back(path: &Path, copy: &Backup) -> io::Result<()> {
    let partial = path.with_extension("partial");
    let _ = fs::remove_file(&partial);
    private_file(&partial)?;
    fs::copy(&copy.path, &partial)?;
    set_aside(path)?;
    fs::rename(partial, path)
}

/// Copies the database at `path`, open as `connection`, if its schema is about to change or
/// there is no copy from today. A damaged one is refused, so that it does not push out the
/// good copies.
pub(crate) fn keep(connection: &Connection, path: &Path) -> Result<(), OpenError> {
    keep_at(connection, path, schema::LATEST, now())
}

fn keep_at(connection: &Connection, path: &Path, latest: u32, now: u64) -> Result<(), OpenError> {
    let version = schema::version(connection)?;
    let is_new = version == 0;
    let newest = backups(path).first().map(|copy| copy.made / DAY);
    // Not "older than a day", which would be every other day for who starts Hub at nine.
    // And not "before today", which would be never once the clock was wrong.
    let changes = version < latest;
    if is_new || version > latest || !(changes || newest != Some(now / DAY)) {
        return Ok(());
    }
    let found: String = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if found != "ok" {
        tracing::error!(found, "the database is damaged");
        return Err(OpenError::Damaged);
    }
    match copy(connection, path, now) {
        // Without the day's copy there are still the others.
        Err(error) if !changes => tracing::error!(%error, "cannot copy the database"),
        result => result?,
    }
    Ok(())
}

fn copy(connection: &Connection, path: &Path, now: u64) -> Result<(), OpenError> {
    let folder = folder(path);
    fs::create_dir_all(&folder)?;
    let partial = folder.join("partial");
    let _ = fs::remove_file(&partial);
    // SQLite writes to an empty file, but would create one that others can read.
    private_file(&partial)?;
    connection.execute("VACUUM INTO ?1", [partial.to_string_lossy()])?;
    let copy = folder.join(format!("hub-{now}.db"));
    fs::rename(partial, &copy)?;
    tracing::info!(copy = %copy.display(), "database copied");
    for old in backups(path).into_iter().skip(KEPT) {
        fs::remove_file(old.path)?;
    }
    Ok(())
}

fn folder(path: &Path) -> PathBuf {
    path.with_file_name("backups")
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    fn days(folder: &Folder) -> Vec<u64> {
        let copies = backups(&folder.file()).into_iter();
        copies.map(|copy| copy.made / DAY).collect()
    }

    #[test]
    fn one_a_day_is_made_and_three_are_kept() {
        let folder = Folder::new("daily");
        folder.open().unwrap();
        assert!(days(&folder).is_empty(), "there was nothing to copy");
        let connection = Connection::open(folder.file()).unwrap();
        let keep = |day: u64, hour: u64| {
            let now = day * DAY + hour * 3600;
            keep_at(&connection, &folder.file(), schema::LATEST, now).unwrap();
        };
        for (day, hour) in [(9, 1), (9, 2), (10, 0), (11, 23), (12, 1)] {
            keep(day, hour);
        }
        assert_eq!(days(&folder), [12, 11, 10]);
        // The clock was wrong before.
        keep(5, 1);
        assert_eq!(days(&folder), [12, 11, 10]);
    }

    #[test]
    fn one_is_made_before_the_schema_changes() {
        let folder = Folder::new("before");
        folder.open().unwrap();
        let connection = Connection::open(folder.file()).unwrap();
        let keep = |latest, now| keep_at(&connection, &folder.file(), latest, now).unwrap();
        keep(schema::LATEST, 5 * DAY);
        keep(schema::LATEST, 5 * DAY + 1);
        assert_eq!(backups(&folder.file()).len(), 1);
        keep(schema::LATEST + 1, 5 * DAY + 2);
        assert_eq!(backups(&folder.file()).len(), 2);
    }

    #[test]
    fn a_damaged_database_is_set_aside_for_a_copy() {
        let folder = Folder::new("back");
        let store = folder.open().unwrap();
        store.set("a", Some("kept".into()));
        drop(store);
        folder.open().unwrap();
        let [copy] = &backups(&folder.file())[..] else {
            panic!("expected one copy");
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&copy.path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        fs::write(folder.file(), "not a database, but the user's").unwrap();
        assert!(matches!(folder.open(), Err(OpenError::Damaged)));
        fs::write(folder.file().with_extension("db-journal"), "its journal").unwrap();
        go_back(&folder.file(), copy).unwrap();
        let settings = folder.open().unwrap().settings().unwrap();
        assert_eq!(settings["a"], "kept");
        let files = fs::read_dir(folder.file().parent().unwrap()).unwrap();
        let mut damaged = files.flatten().filter(|file| {
            let name = file.file_name().into_string().unwrap();
            name.starts_with("hub-damaged-")
        });
        let sizes: u64 = damaged.by_ref().map(|f| f.metadata().unwrap().len()).sum();
        assert_eq!(sizes, 30 + 11);
    }

    #[test]
    fn damage_inside_is_found_before_it_is_copied() {
        let folder = Folder::new("inside");
        let store = folder.open().unwrap();
        for number in 0..500 {
            store.set(&format!("setting {number}"), Some("x".repeat(100)));
        }
        drop(store);
        let mut bytes = fs::read(folder.file()).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle..middle + 5000].fill(0xff);
        fs::write(folder.file(), &bytes).unwrap();
        assert!(matches!(folder.open(), Err(OpenError::Damaged)));
        assert_eq!(backups(&folder.file()), []);
    }
}
