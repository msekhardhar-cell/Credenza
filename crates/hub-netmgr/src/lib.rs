//! `hub-netmgr` — networks, Bluetooth and drives that are plugged in, by the services of the system
//! for them: NetworkManager, BlueZ (ADR-0095) and UDisks (ADR-0100).
//!
//! [`Connections`] says what there is whenever that changes, and does what the settings ask for.
//! Each service has a thread of its own. Where one is not there, or does not let the user do
//! anything, there is nothing said about it.

#![forbid(unsafe_code)]

use hub_core::{
    Bluetooth, BluetoothRequest, BluetoothTrouble, Drive, DriveNotice, Looking, Network,
    NetworkRequest, NetworkTrouble,
};

#[cfg(target_os = "linux")]
mod bluetooth;
#[cfg(target_os = "linux")]
mod bus;
#[cfg(target_os = "linux")]
mod drives;
#[cfg(target_os = "linux")]
mod network;
#[cfg(target_os = "linux")]
mod switch;

/// What there is to say.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum News {
    /// How this is now, or nothing if nobody can be asked about it.
    Network(Option<Network>),
    NetworkTrouble(NetworkTrouble),
    Bluetooth(Option<Bluetooth>),
    BluetoothTrouble(BluetoothTrouble),
    /// The drives that can be taken out now.
    Drives(Vec<Drive>),
    Drive(DriveNotice),
}

/// Hears the news, on a thread of its own.
pub type Tell = std::sync::Arc<dyn Fn(News) + Send + Sync>;

/// What talks to these services, as long as Hub runs.
#[derive(Default)]
pub struct Connections {
    #[cfg(target_os = "linux")]
    network: Option<std::sync::mpsc::Sender<network::Event>>,
    #[cfg(target_os = "linux")]
    bluetooth: Option<std::sync::mpsc::Sender<bluetooth::Event>>,
    #[cfg(target_os = "linux")]
    drives: Option<std::sync::mpsc::Sender<drives::Event>>,
}

impl Connections {
    /// Begins to listen. Nothing is known before `tell` was called. Drives are only opened if nobody
    /// else does, such as a desktop.
    pub fn open(tell: &Tell, opens_drives: bool) -> Self {
        #[cfg(target_os = "linux")]
        return Self {
            network: network::open(tell.clone()),
            bluetooth: bluetooth::open(tell.clone()),
            drives: opens_drives.then(|| drives::open(tell.clone())).flatten(),
        };
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (tell, opens_drives);
            Self::default()
        }
    }

    /// Looks for what is new around, for as long as that is on the screen. It takes time from what
    /// is connected.
    pub fn look(&self, for_what: Option<Looking>) {
        #[cfg(target_os = "linux")]
        if let Some(network) = &self.network {
            let looks = for_what == Some(Looking::Networks);
            let _ = network.send(network::Event::Look(looks));
        }
        #[cfg(target_os = "linux")]
        if let Some(bluetooth) = &self.bluetooth {
            let looks = for_what == Some(Looking::BluetoothDevices);
            let _ = bluetooth.send(bluetooth::Event::Look(looks));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = for_what;
    }

    pub fn network(&self, request: NetworkRequest) {
        #[cfg(target_os = "linux")]
        if let Some(network) = &self.network {
            let _ = network.send(network::Event::Ask(request));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = request;
    }

    pub fn bluetooth(&self, request: BluetoothRequest) {
        #[cfg(target_os = "linux")]
        if let Some(bluetooth) = &self.bluetooth {
            let _ = bluetooth.send(bluetooth::Event::Ask(request));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = request;
    }

    /// Has everything written on the drive with this `id`, so that it can be taken out.
    pub fn take_out(&self, id: String) {
        #[cfg(target_os = "linux")]
        if let Some(drives) = &self.drives {
            let _ = drives.send(drives::Event::TakeOut(id));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = id;
    }
}
