//! Drivers that Fedora leaves out (ADR-0106): which of them this machine could use, and having them installed.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};

use hub_core::{Driver, Drivers as Shown};
use hub_store::Settings;

use crate::hardware::{is_graphics, pci_devices, read};
use crate::{own_screen, system_update};

/// Where the packages of RPM Fusion put what makes videos.
const MAKES_VIDEOS: [(Driver, &str); 2] = [
    (Driver::IntelVideo, "usr/lib64/dri-nonfree/iHD_drv_video.so"),
    (
        Driver::AmdVideo,
        "usr/lib64/dri-freeworld/radeonsi_drv_video.so",
    ),
];

/// The drivers, as far as the machine can be asked for them.
pub struct Drivers {
    /// Whether a graphics card can make videos, once that was tried.
    records: Cell<Option<bool>>,
    tried: RefCell<Option<Receiver<bool>>>,
    /// Whether the user had some installed.
    is_asked_for: Cell<bool>,
}

impl Drivers {
    /// Begins to find out, which takes a moment. On a desktop, that looks after all of this.
    pub fn look() -> Self {
        let (sender, tried) = channel();
        let is_ours = own_screen::is_all_there_is();
        if is_ours {
            // Nobody listens any more if Hub has ended.
            let look = move || {
                let _ = sender.send(hub_recorder::can_record());
            };
            let thread = std::thread::Builder::new().name("drivers".into());
            if let Err(error) = thread.spawn(look) {
                tracing::warn!(%error, "what the graphics card can do is not known");
            }
        }
        Self {
            records: Cell::default(),
            tried: RefCell::new(is_ours.then_some(tried)),
            is_asked_for: Cell::default(),
        }
    }

    /// Takes in what came of it. Returns whether something did.
    pub fn follow(&self) -> bool {
        let tried = self
            .tried
            .borrow()
            .as_ref()
            .and_then(|it| it.try_recv().ok());
        if let Some(records) = tried {
            tracing::info!(records, "looked whether the graphics card makes videos");
            self.records.set(Some(records));
            self.tried.replace(None);
        }
        tried.is_some()
    }

    /// How it is with them, for the interface.
    pub fn shown(&self, settings: &Settings) -> Shown {
        let records = self.records.get();
        // What works needs nothing.
        let missing = match records {
            Some(false) => missing(Path::new("/")),
            _ => Vec::new(),
        };
        Shown {
            is_refused: settings.refuses(&missing),
            missing,
            is_asked_for: self.is_asked_for.get(),
            records,
        }
    }

    /// Has the machine install all that are missing. Returns why not.
    pub fn install(&self) -> Result<(), String> {
        system_update::ask_for_drivers(&missing(Path::new("/")))?;
        self.is_asked_for.set(true);
        Ok(())
    }
}

/// Those that the graphics cards of the system in `root` could use and that are not there.
fn missing(root: &Path) -> Vec<Driver> {
    let cards = pci_devices(root).into_iter();
    let cards = cards.filter(|card| is_graphics(&read(card, "class")));
    let makers: Vec<_> = cards.map(|card| read(&card, "vendor")).collect();
    let is_missing = |(driver, file): &(Driver, &str)| {
        let maker = match driver {
            Driver::IntelVideo => "0x8086",
            Driver::AmdVideo => "0x1002",
        };
        makers.iter().any(|one| one == maker) && !fs::exists(root.join(file)).unwrap_or(false)
    };
    let missing = MAKES_VIDEOS.iter().filter(|driver| is_missing(driver));
    missing.map(|(driver, _)| *driver).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_is_for_the_cards_there_are() {
        let root = std::env::temp_dir().join(format!("hub-drivers-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let device = |at: &str, class: &str, vendor: &str| {
            write(&format!("sys/bus/pci/devices/{at}/class"), class);
            write(&format!("sys/bus/pci/devices/{at}/vendor"), vendor);
        };
        // Its sound needs none of them.
        device("0000:00:1f.3", "0x040300\n", "0x8086\n");
        assert_eq!(missing(&root), []);
        device("0000:00:02.0", "0x030000\n", "0x8086\n");
        assert_eq!(missing(&root), [Driver::IntelVideo]);
        device("0000:03:00.0", "0x030000\n", "0x1002\n");
        assert_eq!(missing(&root), Driver::ALL);
        write("usr/lib64/dri-nonfree/iHD_drv_video.so", "");
        assert_eq!(missing(&root), [Driver::AmdVideo]);
        let _ = fs::remove_dir_all(&root);
    }
}
