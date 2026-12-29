//! Drives that are plugged in, by UDisks, which a desktop would ask for the same (ADR-0100).
//!
//! What is on a drive can be read as soon as it is plugged in. Before it is taken out, all that was
//! written has to be on it, which UDisks sees to when it is asked to let go.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use hub_core::{Drive, DriveNotice};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::bus::{self, Objects, Properties, all, get, path, why};
use crate::{News, Tell};

const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILES: &str = "org.freedesktop.UDisks2.Filesystem";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const IN_USE: &str = "org.freedesktop.UDisks2.Error.DeviceBusy";

/// Changes come in swarms, of which only the end is shown.
const SWARM: Duration = Duration::from_millis(300);
/// How long it can take until everything is written, which slow sticks take their time for.
const WRITTEN_WITHIN: Duration = Duration::from_secs(15 * 60);

/// What the thread hears of.
pub(crate) enum Event {
    Changed,
    /// Have what is on the drive with this id written, and let go of it.
    TakeOut(String),
}

/// Starts the thread. Nothing if there is no way to talk to any service.
pub(crate) fn open(tell: Tell) -> Option<Sender<Event>> {
    let (sender, events) = channel();
    let to_itself = sender.clone();
    let run = move || match Worker::new(&to_itself, tell) {
        Ok(mut worker) => worker.run(&events),
        Err(error) => tracing::info!(%error, "nobody can be asked about drives"),
    };
    let thread = std::thread::Builder::new().name("drives".into());
    let started = thread.spawn(run);
    started
        .inspect_err(|error| tracing::error!(%error, "cannot ask about drives"))
        .ok()?;
    Some(sender)
}

struct Worker {
    connection: Connection,
    tell: Tell,
    /// What was opened, or could not be. It is not tried again before it was gone, or nothing could be
    /// taken out.
    seen: HashSet<OwnedObjectPath>,
    /// What was told last.
    told: Vec<Drive>,
}

impl Worker {
    fn new(sender: &Sender<Event>, tell: Tell) -> zbus::Result<Self> {
        let connection = bus::connect(WRITTEN_WITHIN)?;
        bus::listen(&connection, SERVICE, sender, |_| Event::Changed)?;
        // It is only started when somebody asks for it.
        let bus = zbus::blocking::fdo::DBusProxy::new(&connection)?;
        let service = SERVICE.try_into().map_err(zbus::Error::Names)?;
        bus.start_service_by_name(service, 0)?;
        Ok(Self {
            connection,
            tell,
            seen: HashSet::new(),
            told: Vec::new(),
        })
    }

    fn run(&mut self, events: &Receiver<Event>) {
        self.look();
        while let Ok(event) = events.recv() {
            self.take(event);
            let until = Instant::now() + SWARM;
            while let Ok(event) =
                events.recv_timeout(until.saturating_duration_since(Instant::now()))
            {
                self.take(event);
            }
            self.look();
        }
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Changed => {}
            Event::TakeOut(id) => self.take_out(&id),
        }
    }

    /// Opens what is new, and tells what there is.
    fn look(&mut self) {
        let Some(mut objects) = self.objects() else {
            return self.show(Vec::new());
        };
        self.seen.retain(|path| objects.contains_key(path));
        let new = closed(&objects);
        let new: Vec<_> = new.filter(|path| !self.seen.contains(path)).collect();
        for path in &new {
            self.seen.insert(path.clone());
            if let Err(error) = self.call(path, FILES, "Mount") {
                tracing::warn!(path = path.as_str(), %error, "cannot open a drive");
                let name = drive_of(&objects, path).map(|drive| name(&objects, &drive));
                let failed = DriveNotice::Failed(name.unwrap_or_default(), why(&error));
                (self.tell)(News::Drive(failed));
            }
        }
        if !new.is_empty() {
            objects = self.objects().unwrap_or_default();
        }
        self.show(drives(&objects));
    }

    fn objects(&self) -> Option<Objects> {
        let objects = bus::objects(&self.connection, SERVICE, ROOT);
        objects
            .inspect_err(|error| tracing::info!(%error, "nothing is known about drives"))
            .ok()
    }

    fn show(&mut self, drives: Vec<Drive>) {
        if drives != self.told {
            self.told.clone_from(&drives);
            (self.tell)(News::Drives(drives));
        }
    }

    fn take_out(&mut self, id: &str) {
        let Some(at) = self.told.iter().position(|drive| drive.id == id) else {
            return;
        };
        let mut drives = self.told.clone();
        drives[at].is_leaving = true;
        let name = drives[at].name.clone();
        self.show(drives);
        let notice = match self.let_go(id) {
            Ok(()) => DriveNotice::Out(name),
            Err(zbus::Error::MethodError(error, ..)) if error.as_str() == IN_USE => {
                DriveNotice::InUse(name)
            }
            Err(error) => {
                tracing::warn!(id, %error, "cannot let go of a drive");
                DriveNotice::Failed(name, why(&error))
            }
        };
        (self.tell)(News::Drive(notice));
    }

    /// Closes all that is open on the drive, and turns it off if it can be.
    fn let_go(&self, id: &str) -> zbus::Result<()> {
        let objects = bus::objects(&self.connection, SERVICE, ROOT)?;
        let Some((drive, interfaces)) = objects.iter().find(|(path, _)| path.as_str() == id) else {
            return Ok(());
        };
        let of_it = objects.iter().filter(|(path, interfaces)| {
            let is_open = interfaces
                .get(FILES)
                .is_some_and(|it| !folders(it).is_empty());
            is_open && drive_of(&objects, path).as_ref() == Some(drive)
        });
        for (path, _) in of_it {
            self.call(path, FILES, "Unmount")?;
        }
        let can = |what| {
            let properties = interfaces.get(DRIVE);
            properties.and_then(|properties| get(properties, what)) == Some(true)
        };
        let end = if can("CanPowerOff") {
            self.call(drive, DRIVE, "PowerOff")
        } else if can("Ejectable") {
            self.call(drive, DRIVE, "Eject")
        } else {
            Ok(())
        };
        // Everything is on it by now, so it can be taken out all the same.
        end.unwrap_or_else(|error| tracing::info!(id, %error, "a drive stays on"));
        Ok(())
    }

    fn call(&self, path: &OwnedObjectPath, of: &str, method: &str) -> zbus::Result<()> {
        let object = Proxy::new(&self.connection, SERVICE, path, of)?;
        let options = HashMap::<&str, OwnedValue>::new();
        object.call_method(method, &(options,)).map(|_| ())
    }
}

/// What could be read, but is not open. Only what is there to be plugged in and out: the other drives
/// of a machine are for whoever set it up.
fn closed(objects: &Objects) -> impl Iterator<Item = OwnedObjectPath> {
    let closed = objects.iter().filter(|(_, interfaces)| {
        let (Some(block), Some(files)) = (interfaces.get(BLOCK), interfaces.get(FILES)) else {
            return false;
        };
        let says = |what| get(block, what) == Some(true);
        says("HintAuto") && !says("HintIgnore") && folders(files).is_empty()
    });
    closed.map(|(path, _)| path.clone())
}

/// The drives with something open on them that can be taken out, by name.
fn drives(objects: &Objects) -> Vec<Drive> {
    let mut open: HashMap<OwnedObjectPath, Vec<PathBuf>> = HashMap::new();
    for (path, interfaces) in objects {
        let (Some(block), Some(files)) = (interfaces.get(BLOCK), interfaces.get(FILES)) else {
            continue;
        };
        // Whatever the system itself runs from is not one of them.
        if get(block, "HintAuto") == Some(true)
            && let Some(drive) = drive_of(objects, path)
        {
            open.entry(drive).or_default().extend(folders(files));
        }
    }
    open.retain(|_, folders| !folders.is_empty());
    let drives = open.into_iter().map(|(id, mut folders)| {
        folders.sort();
        Drive {
            name: name(objects, &id),
            id: id.to_string(),
            folders,
            is_leaving: false,
        }
    });
    let mut drives: Vec<_> = drives.collect();
    drives.sort_by(|one, other| (&one.name, &one.id).cmp(&(&other.name, &other.id)));
    drives
}

/// The drive that the block device at `path` is a part of.
fn drive_of(objects: &Objects, path_of: &OwnedObjectPath) -> Option<OwnedObjectPath> {
    let block = objects.get(path_of)?.get(BLOCK)?;
    path(block, "Drive").map(Into::into)
}

/// What a drive is called: as what is on it if that is one thing with a name, or else as it was sold.
fn name(objects: &Objects, drive: &OwnedObjectPath) -> String {
    let on_it = objects.iter().filter(|(path, interfaces)| {
        interfaces.contains_key(FILES) && drive_of(objects, path).as_ref() == Some(drive)
    });
    let labels = on_it.map(|(_, interfaces)| {
        let label = interfaces
            .get(BLOCK)
            .and_then(|block| get(block, "IdLabel"));
        label.unwrap_or("").to_owned()
    });
    let labels: Vec<_> = labels.collect();
    if let [label] = &labels[..]
        && !label.is_empty()
    {
        return label.clone();
    }
    let sold = objects
        .get(drive)
        .and_then(|interfaces| interfaces.get(DRIVE));
    let word = |what| {
        let word: Option<&str> = sold.and_then(|sold| get(sold, what));
        word.unwrap_or("").trim()
    };
    let sold = format!("{} {}", word("Vendor"), word("Model"));
    match sold.trim() {
        "" => "USB".into(),
        sold => sold.into(),
    }
}

/// Where it is open. Each path ends with a zero.
fn folders(files: &Properties) -> Vec<PathBuf> {
    let folders: Vec<Vec<u8>> = all(files, "MountPoints").unwrap_or_default();
    let folders = folders.into_iter().map(|mut path| {
        path.pop_if(|last| *last == 0);
        OsString::from_vec(path).into()
    });
    folders.collect()
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::Value;

    use super::*;

    fn at(name: &str) -> OwnedObjectPath {
        format!("{ROOT}/{name}").try_into().unwrap()
    }

    fn properties(all: Vec<(&str, Value<'_>)>) -> Properties {
        let owned = |(name, value): (&str, Value<'_>)| (name.into(), value.try_to_owned().unwrap());
        all.into_iter().map(owned).collect()
    }

    /// Something that can be read on the drive called `drive`, and where it is open.
    fn files(
        drive: &str,
        label: &str,
        is_auto: bool,
        open: &[&str],
    ) -> HashMap<String, Properties> {
        let drive = at(drive);
        let block = vec![
            ("Drive", Value::from(drive.as_ref())),
            ("IdLabel", label.into()),
            ("HintAuto", is_auto.into()),
            ("HintIgnore", false.into()),
        ];
        let open = open.iter().map(|path| [path.as_bytes(), b"\0"].concat());
        let open: Vec<Vec<u8>> = open.collect();
        HashMap::from([
            (BLOCK.into(), properties(block)),
            (FILES.into(), properties(vec![("MountPoints", open.into())])),
        ])
    }

    fn sold(vendor: &str, model: &str) -> HashMap<String, Properties> {
        let words = vec![("Vendor", vendor.into()), ("Model", model.into())];
        HashMap::from([(DRIVE.into(), properties(words))])
    }

    #[test]
    fn only_what_is_plugged_in_is_opened() {
        let objects = Objects::from([
            (at("sda1"), files("stick", "FILMS", true, &[])),
            (
                at("sdb1"),
                files("other", "OPEN", true, &["/run/media/me/OPEN"]),
            ),
            (at("nvme1"), files("system", "root", false, &[])),
        ]);
        assert_eq!(closed(&objects).collect::<Vec<_>>(), [at("sda1")]);
    }

    #[test]
    fn a_drive_is_there_once_with_all_that_is_open() {
        let objects = Objects::from([
            (
                at("sda1"),
                files("stick", "FILMS", true, &["/run/media/me/FILMS"]),
            ),
            (at("stick"), sold("Acme", "Stick")),
            (at("sdb1"), files("two", "B", true, &["/run/media/me/B"])),
            (at("sdb2"), files("two", "A", true, &["/run/media/me/A"])),
            (at("two"), sold("", "Big Drive ")),
            (at("sdc1"), files("closed", "C", true, &[])),
            (at("nvme1"), files("system", "root", false, &["/"])),
        ]);
        let drives = drives(&objects);
        let names: Vec<_> = drives.iter().map(|drive| &*drive.name).collect();
        assert_eq!(names, ["Big Drive", "FILMS"]);
        let folders: Vec<PathBuf> = vec!["/run/media/me/A".into(), "/run/media/me/B".into()];
        assert_eq!(drives[0].folders, folders);
        assert_eq!(drives[1].id, at("stick").as_str());
    }

    #[test]
    fn a_drive_without_any_name_is_called_something() {
        let objects = Objects::from([(at("sda1"), files("stick", "", true, &["/run/media/me/1"]))]);
        assert_eq!(drives(&objects)[0].name, "USB");
    }
}
