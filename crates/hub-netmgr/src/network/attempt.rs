//! Something about a network that is tried, and what came of it.

use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use hub_core::{NetworkTrouble, WifiId, WifiSecurity};
use zbus::zvariant::OwnedObjectPath;

use super::seen::Settings;

/// Why NetworkManager gave up: there is no password, or it was not taken.
const NO_SECRETS: u32 = 7;
/// Nobody gave an address, or it cannot be used.
const NO_ADDRESS: [u32; 5] = [5, 6, 15, 16, 17];

/// How long it can take until the system knows that nobody is at an address.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);

pub(super) struct Attempt {
    path: OwnedObjectPath,
    /// The network it is about.
    id: WifiId,
    what: What,
}

enum What {
    /// A network that was not known before.
    New,
    Known,
    /// Another address, whose way out has to answer. With how it was before.
    Address(Settings, Option<Ipv4Addr>),
}

impl Attempt {
    pub(super) fn new(path: OwnedObjectPath, id: &WifiId) -> Self {
        Self::of(path, id, What::New)
    }

    pub(super) fn known(path: OwnedObjectPath, id: &WifiId) -> Self {
        Self::of(path, id, What::Known)
    }

    pub(super) fn address(
        path: OwnedObjectPath,
        id: &WifiId,
        before: Settings,
        gateway: Option<Ipv4Addr>,
    ) -> Self {
        Self::of(path, id, What::Address(before, gateway))
    }

    fn of(path: OwnedObjectPath, id: &WifiId, what: What) -> Self {
        let id = id.clone();
        Self { path, id, what }
    }

    pub(super) fn path(&self) -> &OwnedObjectPath {
        &self.path
    }

    pub(super) fn title(&self) -> String {
        self.id.title()
    }

    pub(super) fn is_new(&self) -> bool {
        matches!(self.what, What::New)
    }

    pub(super) fn is_address(&self) -> bool {
        matches!(self.what, What::Address(..))
    }

    /// Who has to answer before it is taken as right.
    pub(super) fn gateway(&self) -> Option<Ipv4Addr> {
        match self.what {
            What::Address(_, gateway) => gateway,
            What::New | What::Known => None,
        }
    }

    /// What to go back to if it is not.
    pub(super) fn before(&self) -> Option<&Settings> {
        match &self.what {
            What::Address(before, _) => Some(before),
            What::New | What::Known => None,
        }
    }
}

/// What to tell the user, as NetworkManager gave up for this `reason`.
pub(super) fn failure(attempt: &Attempt, reason: Option<u32>) -> NetworkTrouble {
    let name = attempt.title();
    let has_password = attempt.id.security == WifiSecurity::Password;
    match reason {
        Some(NO_SECRETS) => NetworkTrouble::Password(name),
        Some(reason) if NO_ADDRESS.contains(&reason) => NetworkTrouble::NoAddress(name),
        _ => NetworkTrouble::NoAnswer { name, has_password },
    }
}

/// Whether there is somebody at this address of the network. It does not matter what they say to
/// being called, only that they do.
pub(super) fn answers(address: Ipv4Addr) -> bool {
    let there = SocketAddr::from((address, 80));
    match TcpStream::connect_timeout(&there, ANSWERS_WITHIN) {
        Ok(_) => true,
        Err(error) => !matches!(
            error.kind(),
            ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attempt(security: WifiSecurity) -> Attempt {
        let id = WifiId {
            name: "Home".into(),
            security,
        };
        Attempt::new(OwnedObjectPath::default(), &id)
    }

    #[test]
    fn the_user_is_told_what_can_be_done_about_it() {
        let locked = attempt(WifiSecurity::Password);
        let name = || String::from("Home");
        // As NetworkManager 1.56 says it: a wrong password with WPA2, and with WPA3, which does
        // not tell.
        let wrong = failure(&locked, Some(7));
        assert_eq!(wrong, NetworkTrouble::Password(name()));
        let unsure = NetworkTrouble::NoAnswer {
            name: name(),
            has_password: true,
        };
        assert_eq!(failure(&locked, Some(53)), unsure);
        let no_address = failure(&locked, Some(17));
        assert_eq!(no_address, NetworkTrouble::NoAddress(name()));
        let open = NetworkTrouble::NoAnswer {
            name: name(),
            has_password: false,
        };
        assert_eq!(failure(&attempt(WifiSecurity::Open), Some(53)), open);
    }

    #[test]
    fn being_refused_is_an_answer_too() {
        assert!(answers(Ipv4Addr::LOCALHOST));
    }
}
