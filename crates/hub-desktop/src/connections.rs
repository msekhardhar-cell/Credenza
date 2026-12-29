//! Networks and Bluetooth (ADR-0095) and drives (ADR-0100): what there is now, as the services of the
//! system told it.

use std::cell::RefCell;
use std::sync::Arc;

use hub_core::language::Texts;
use hub_core::{Bluetooth, Drive, Network};
use hub_netmgr::{Connections as Services, News};

use crate::own_screen;

/// What is known, and those who can be asked for something.
pub struct Connections {
    services: Services,
    network: RefCell<Option<Network>>,
    bluetooth: RefCell<Option<Bluetooth>>,
    drives: RefCell<Vec<Drive>>,
}

impl Connections {
    /// Begins to follow it. `tell` is called on another thread.
    pub fn open(tell: impl Fn(News) + Send + Sync + 'static) -> Self {
        Self {
            services: Services::open(&(Arc::new(tell) as _), own_screen::is_all_there_is()),
            network: RefCell::default(),
            bluetooth: RefCell::default(),
            drives: RefCell::default(),
        }
    }

    pub fn services(&self) -> &Services {
        &self.services
    }

    pub fn network(&self) -> Option<Network> {
        self.network.borrow().clone()
    }

    pub fn bluetooth(&self) -> Option<Bluetooth> {
        self.bluetooth.borrow().clone()
    }

    /// Those that can be taken out. None on a desktop.
    pub fn drives(&self) -> Vec<Drive> {
        self.drives.borrow().clone()
    }

    /// Keeps what was told. Returns what to say to the user about it, if anything.
    pub fn hear(&self, news: News, texts: &Texts) -> Option<String> {
        match news {
            News::Network(network) => {
                self.network.replace(network);
                None
            }
            News::Bluetooth(bluetooth) => {
                self.bluetooth.replace(bluetooth);
                None
            }
            News::Drives(drives) => {
                self.drives.replace(drives);
                None
            }
            News::Drive(notice) => Some((texts.settings.drive_notice)(&notice)),
            News::NetworkTrouble(trouble) => Some((texts.network.trouble)(&trouble)),
            News::BluetoothTrouble(trouble) => Some((texts.network.bluetooth_trouble)(&trouble)),
        }
    }
}
