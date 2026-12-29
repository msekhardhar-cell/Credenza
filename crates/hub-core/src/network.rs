//! How this machine is connected to others (ADR-0095).

use std::net::Ipv4Addr;

use crate::settings::Secret;

/// What there is to connect with, and what is in reach.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Network {
    /// Whether it is connected by a cable, if it has a socket for one.
    pub cable: Option<bool>,
    /// Nothing without a card for it.
    pub wifi: Option<Wifi>,
    /// The page to sign in on before anything else can be reached.
    pub sign_in: Option<String>,
}

impl Network {
    /// Whether others can be reached, as far as that is known.
    pub fn is_connected(&self) -> bool {
        let mut wifi = self.wifi.iter().flat_map(|wifi| &wifi.networks);
        let has_link = self.cable == Some(true) || wifi.any(|one| one.link == Link::Connected);
        has_link && self.sign_in.is_none()
    }
}

#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Wifi {
    pub is_on: bool,
    /// Whether a switch on the machine itself has it off.
    pub is_blocked: bool,
    /// Those in reach and those that are kept, in the order to list them.
    pub networks: Vec<WifiNetwork>,
}

/// What tells networks apart. Their name is not always text.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct WifiId {
    pub name: Vec<u8>,
    pub security: WifiSecurity,
}

impl WifiId {
    /// The name as it can be shown.
    pub fn title(&self) -> String {
        String::from_utf8_lossy(&self.name).into_owned()
    }
}

/// What it takes to be let in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum WifiSecurity {
    Open,
    Password,
    /// What cannot be set up here, such as a name and password for each user.
    Other,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WifiNetwork {
    pub id: WifiId,
    /// How well it is heard, from 1 to 4. Nothing if it is not in reach.
    pub strength: Option<u8>,
    pub link: Link,
    /// The address this machine has in it, while it is connected.
    pub now: Option<OwnAddress>,
    /// What is known about it from earlier.
    pub kept: Option<KeptNetwork>,
}

/// Whether something is connected.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Link {
    #[default]
    Apart,
    Connecting,
    Connected,
}

/// How a network is set up that was used before.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptNetwork {
    /// Whether it is connected to whenever it is in reach.
    pub joins_itself: bool,
    /// Its own address, or nothing if the network gives one.
    pub address: Option<OwnAddress>,
    /// Whether Hub may change or forget it.
    pub can_change: bool,
}

/// An address that the network does not give.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OwnAddress {
    pub address: Ipv4Addr,
    /// How many bits of it are the same in all of the network.
    pub prefix: u8,
    /// Who leads out of it.
    pub gateway: Option<Ipv4Addr>,
    pub dns: Vec<Ipv4Addr>,
}

/// What people have at home, unless they say something else.
const USUAL_PREFIX: u8 = 24;

/// Reads an address like `192.168.1.20/24`.
pub(crate) fn read_address(text: &str) -> Option<(Ipv4Addr, u8)> {
    let (address, prefix) = match text.split_once('/') {
        Some((address, prefix)) => (address, prefix.trim().parse().ok()?),
        None => (text, USUAL_PREFIX),
    };
    let address: Ipv4Addr = address.trim().parse().ok()?;
    let is_for_one = !address.is_unspecified() && !address.is_multicast();
    (is_for_one && (1..=32).contains(&prefix)).then_some((address, prefix))
}

/// Reads addresses with anything usual between them.
pub(crate) fn read_addresses(text: &str) -> Option<Vec<Ipv4Addr>> {
    let parts = text.split([',', ';', ' ']).filter(|part| !part.is_empty());
    parts.map(|part| part.parse().ok()).collect()
}

/// Something to do about it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NetworkRequest {
    Wifi(bool),
    /// Connect to this one, with a password if it is not known or not right any more.
    Join(WifiId, Option<Secret>),
    /// Connect to one that does not say its name.
    JoinHidden(String, Option<Secret>),
    Leave,
    Forget(WifiId),
    /// Whether to connect to it whenever it is in reach.
    JoinItself(WifiId, bool),
    /// Have this address in it, or the one it gives.
    Address(WifiId, Option<OwnAddress>),
    /// Open the page to sign in on.
    SignIn,
}

/// What did not come of a request.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NetworkTrouble {
    /// The network with this name did not take the password.
    Password(String),
    /// It did not answer. Some that take a password do not say that it is the wrong one.
    NoAnswer { name: String, has_password: bool },
    /// It gave no address.
    NoAddress(String),
    /// Nobody was reached with the address the user gave, so it is as it was before.
    AddressBack(String),
    /// The system does not do it, for this reason.
    Refused(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_read_as_people_write_them() {
        let address = |a, b, c, d| Ipv4Addr::new(a, b, c, d);
        let home = address(192, 168, 1, 20);
        assert_eq!(read_address("192.168.1.20"), Some((home, 24)));
        assert_eq!(read_address(" 192.168.1.20 / 16 "), Some((home, 16)));
        for wrong in [
            "",
            "192.168.1",
            "192.168.1.20/33",
            "192.168.1.20/0",
            "0.0.0.0",
            "224.0.0.1",
        ] {
            assert_eq!(read_address(wrong), None, "{wrong}");
        }
        let both = vec![address(1, 1, 1, 1), address(9, 9, 9, 9)];
        assert_eq!(read_addresses("1.1.1.1, 9.9.9.9"), Some(both));
        assert_eq!(read_addresses(" "), Some(Vec::new()));
        assert_eq!(read_addresses("1.1.1.1 dns"), None);
    }
}
