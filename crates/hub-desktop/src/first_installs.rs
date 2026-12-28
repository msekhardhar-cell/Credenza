//! What is installed by itself when Hub is used for the first time (ADR-0078): every emulator it
//! knows, and the BIOS files that may be passed on.
//!
//! One after the other, and without a word: the page with the emulators shows how far each is.
//! What is still to come is kept, so that it goes on at the next start.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use hub_core::RETROARCH;
use hub_players::emulator::Emulators;

use crate::storage::Storage;

/// Those that are still to come.
pub struct FirstInstalls {
    storage: Rc<Storage>,
    /// Those that are tried until Hub ends, by their ids. The first goes on.
    left: RefCell<VecDeque<String>>,
}

impl FirstInstalls {
    /// None, until they are begun.
    pub fn new(storage: Rc<Storage>) -> Self {
        Self {
            storage,
            left: RefCell::default(),
        }
    }

    /// Goes on with what is still to come of `offers`. At the first start, that is all.
    pub fn begin(&self, offers: impl IntoIterator<Item = String>) {
        let mut settings = self.storage.settings.borrow_mut();
        let all = in_order(offers);
        let awaited = settings.awaited_emulators();
        let is_first = awaited.is_none();
        let mut awaited = awaited.unwrap_or_else(|| all.clone());
        let count = awaited.len();
        // An older Hub may have had others.
        awaited.retain(|id| all.contains(id));
        if is_first || awaited.len() != count {
            settings.set_awaited_emulators(&awaited);
        }
        *self.left.borrow_mut() = awaited.into();
    }

    /// The one whose turn it is.
    pub fn current(&self) -> Option<String> {
        self.left.borrow().front().cloned()
    }

    /// Has the one with this id installed too, after those there are.
    pub fn add(&self, id: &str) {
        let mut left = self.left.borrow_mut();
        if left.iter().any(|other| other == id) {
            return;
        }
        left.push_back(id.into());
        let mut settings = self.storage.settings.borrow_mut();
        let mut awaited = settings.awaited_emulators().unwrap_or_default();
        if !awaited.iter().any(|other| other == id) {
            awaited.push(id.into());
            settings.set_awaited_emulators(&awaited);
        }
    }

    /// The one with this id had its turn, or is not to have one. If it is to be tried `again`,
    /// that is at the next start.
    pub fn leave(&self, id: &str, again: bool) {
        self.left.borrow_mut().retain(|other| other != id);
        if again {
            return;
        }
        let mut settings = self.storage.settings.borrow_mut();
        let mut awaited = settings.awaited_emulators().unwrap_or_default();
        if awaited.iter().any(|other| other == id) {
            awaited.retain(|other| other != id);
            settings.set_awaited_emulators(&awaited);
        }
    }
}

/// First the RetroArch that comes with Hub, which only lacks BIOS files, then those that games
/// wait for.
fn in_order(offers: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut offers: Vec<_> = offers.into_iter().collect();
    offers.sort_by_key(|id| Emulators::turned_on_for(id).next().is_none());
    offers.insert(0, RETROARCH.into());
    offers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_games_wait_for_comes_first() {
        let ids = ["flycast", "pcsx2", "ppsspp", "rpcs3", "xemu", "gamescope"];
        let expected = [
            RETROARCH,
            "pcsx2",
            "rpcs3",
            "xemu",
            "gamescope",
            "flycast",
            "ppsspp",
        ];
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            assert_eq!(in_order(ids.map(String::from)), expected);
        }
    }

    #[test]
    fn what_is_left_goes_on_at_the_next_start() {
        let storage = Rc::new(Storage::in_memory().unwrap());
        let awaited = || storage.settings.borrow().awaited_emulators().unwrap();
        let first = FirstInstalls::new(storage.clone());
        assert_eq!(first.current(), None);
        first.begin(["ppsspp", "xemu"].map(String::from));
        assert_eq!(first.current().as_deref(), Some(RETROARCH));
        first.leave(RETROARCH, false);
        assert_eq!(first.current().as_deref(), Some("xemu"));
        // There was no network.
        first.leave("xemu", true);
        // The user removed it, or installs it now.
        first.leave("ppsspp", false);
        first.leave("mine", false);
        assert_eq!(first.current(), None);
        assert_eq!(awaited(), ["xemu"]);

        let next = FirstInstalls::new(storage.clone());
        next.begin(["ppsspp", "xemu"].map(String::from));
        assert_eq!(next.current().as_deref(), Some("xemu"));
        next.leave("xemu", false);
        assert!(awaited().is_empty());
        let last = FirstInstalls::new(storage.clone());
        last.begin(["ppsspp", "xemu"].map(String::from));
        assert_eq!(last.current(), None);
        // Something needs it now.
        last.add("gamescope");
        last.add("gamescope");
        assert_eq!(last.current().as_deref(), Some("gamescope"));
        assert_eq!(awaited(), ["gamescope"]);
        // Another Hub does not know it.
        let other = FirstInstalls::new(storage.clone());
        other.begin(["xemu".to_string()]);
        assert_eq!(other.current(), None);
        assert!(awaited().is_empty());
    }
}
