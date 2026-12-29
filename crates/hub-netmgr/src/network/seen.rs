//! What NetworkManager says, and what that means.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::net::Ipv4Addr;

use hub_core::{KeptNetwork, Link, Network, OwnAddress, Wifi, WifiId, WifiNetwork, WifiSecurity};
use zbus::zvariant::OwnedObjectPath;

use crate::bus::{Objects, Properties, all, get, path};

use super::{ACTIVE, DEVICE, MANAGER, POINT, ROOT, WIRELESS};

/// How a network is set up, by the parts and names of NetworkManager.
pub(super) type Settings = BTreeMap<String, Properties>;

/// Kinds of devices.
const ETHERNET: u32 = 1;
const WIFI: u32 = 2;

/// How far a device is: from being told to connect until it is, both included.
const PREPARING: u32 = 40;
pub(super) const CONNECTED: u32 = 100;
pub(super) const FAILED: u32 = 120;
/// Up to here NetworkManager leaves a device alone.
const UNMANAGED: u32 = 10;

/// What can be reached: only a page that has to be seen first, or everything.
const PORTAL: u32 = 2;
const FULL: u32 = 4;

/// What an access point says of itself: that it takes something to be let in, and what.
const PRIVACY: u32 = 0x1;
const TAKES_PASSWORD: u32 = 0x100 | 0x400;
const TAKES_USER: u32 = 0x200 | 0x2000;
/// It has no password, but what goes over the air is not to be read by others.
const ENHANCED_OPEN: u32 = 0x800;

/// Gone with the connection, as it is only tried.
const VOLATILE: u32 = 0x4;

/// What the user may do.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) struct Rights {
    pub(super) connects: bool,
    /// Whether networks can be changed that are not only of this user.
    pub(super) changes_all: bool,
}

/// A network that NetworkManager keeps.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Profile {
    pub(super) path: OwnedObjectPath,
    pub(super) id: WifiId,
    pub(super) kept: KeptNetwork,
    /// Whether it is only tried.
    pub(super) is_volatile: bool,
    /// When it was used last.
    last: u64,
}

/// The device for networks without a cable.
pub(super) struct Card<'a> {
    pub(super) path: &'a OwnedObjectPath,
    device: &'a Properties,
    wireless: &'a Properties,
    state: u32,
}

fn of<'a>(objects: &'a Objects, path: &str, interface: &str) -> Option<&'a Properties> {
    let mut objects = objects.iter();
    let (_, object) = objects.find(|(other, _)| other.as_str() == path)?;
    object.get(interface)
}

/// The best of them, if there are several.
pub(super) fn card(objects: &Objects) -> Option<Card<'_>> {
    let cards = objects.iter().filter_map(|(path, object)| {
        let device = object.get(DEVICE)?;
        let state = get(device, "State")?;
        let is_one = get(device, "DeviceType") == Some(WIFI) && state > UNMANAGED;
        let wireless = object.get(WIRELESS)?;
        is_one.then_some(Card {
            path,
            device,
            wireless,
            state,
        })
    });
    // Always the same one, if both are as good.
    cards.max_by_key(|card| (card.state, Reverse(card.path.to_string())))
}

/// The path of its connection, while it has one.
pub(super) fn active(card: &Card<'_>) -> Option<OwnedObjectPath> {
    path(card.device, "ActiveConnection").map(Into::into)
}

/// The path of what the card is connected or connecting with.
pub(super) fn used(objects: &Objects, card: &Card<'_>) -> Option<OwnedObjectPath> {
    let active = of(objects, active(card)?.as_str(), ACTIVE)?;
    path(active, "Connection").map(Into::into)
}

fn security(point: &Properties) -> WifiSecurity {
    let flags = |name| get::<u32>(point, name).unwrap_or(0);
    let takes = flags("WpaFlags") | flags("RsnFlags");
    if takes & TAKES_PASSWORD != 0 {
        WifiSecurity::Password
    } else if takes & TAKES_USER != 0 || (takes == 0 && flags("Flags") & PRIVACY != 0) {
        WifiSecurity::Other
    } else {
        WifiSecurity::Open
    }
}

/// What the access points around are of, by what tells networks apart, and how well each is heard
/// in percent. One without a name does not count.
fn around(objects: &Objects, card: &Card<'_>) -> BTreeMap<WifiId, u8> {
    let points: Vec<OwnedObjectPath> = all(card.wireless, "AccessPoints").unwrap_or_default();
    let mut networks = BTreeMap::new();
    for point in points.iter().filter_map(|path| of(objects, path, POINT)) {
        let name: Vec<u8> = all(point, "Ssid").unwrap_or_default();
        // Some send as many zeros as their name has letters.
        if name.iter().all(|byte| *byte == 0) {
            continue;
        }
        let id = WifiId {
            name,
            security: security(point),
        };
        let strength = get(point, "Strength").unwrap_or(0);
        let best = networks.entry(id).or_insert(strength);
        *best = strength.max(*best);
    }
    networks
}

/// Whether the open network `id` is one whose air others cannot read.
pub(super) fn is_enhanced(objects: &Objects, id: &WifiId) -> bool {
    let points = objects.values().filter_map(|object| object.get(POINT));
    let flags = points
        .filter(|point| all::<Vec<u8>>(point, "Ssid").as_ref() == Some(&id.name))
        .map(|point| get::<u32>(point, "RsnFlags").unwrap_or(0));
    let flags: Vec<_> = flags.collect();
    !flags.is_empty() && flags.iter().all(|flags| flags & ENHANCED_OPEN != 0)
}

/// How well something is heard, for a sign with so many arcs.
fn arcs(percent: u8) -> u8 {
    match percent {
        0..30 => 1,
        30..55 => 2,
        55..80 => 3,
        _ => 4,
    }
}

/// The address of the card, while it has one.
fn address_now(objects: &Objects, card: &Card<'_>) -> Option<OwnAddress> {
    let config = path(card.device, "Ip4Config")?;
    let config = of(
        objects,
        config.as_str(),
        "org.freedesktop.NetworkManager.IP4Config",
    )?;
    let servers: Vec<Properties> = all(config, "NameserverData").unwrap_or_default();
    let server = |server: &Properties| get::<&str>(server, "address")?.parse().ok();
    let dns = servers.iter().filter_map(server).collect();
    own_address(config, "AddressData", "Gateway", dns)
}

fn own_address(
    from: &Properties,
    addresses: &str,
    gateway: &str,
    dns: Vec<Ipv4Addr>,
) -> Option<OwnAddress> {
    let addresses: Vec<Properties> = all(from, addresses)?;
    let first = addresses.first()?;
    Some(OwnAddress {
        address: get::<&str>(first, "address")?.parse().ok()?,
        prefix: get::<u32>(first, "prefix")?.try_into().ok()?,
        gateway: get::<&str>(from, gateway).and_then(|gateway| gateway.parse().ok()),
        dns,
    })
}

/// What `settings` say of the network at `path`, unless they are of something else. `user` is who
/// Hub runs for.
pub(super) fn profile(
    path: &OwnedObjectPath,
    flags: u32,
    settings: &Settings,
    user: Option<&str>,
    rights: Rights,
) -> Option<Profile> {
    let wireless = settings.get("802-11-wireless")?;
    let is_joined = matches!(get(wireless, "mode"), None | Some("infrastructure"));
    let connection = settings.get("connection")?;
    let key = settings.get("802-11-wireless-security");
    let security = match key.map(|key| get::<&str>(key, "key-mgmt").unwrap_or_default()) {
        None | Some("owe") => WifiSecurity::Open,
        Some("wpa-psk" | "sae") => WifiSecurity::Password,
        Some(_) => WifiSecurity::Other,
    };
    let ipv4 = settings.get("ipv4");
    let has_own = ipv4.and_then(|ipv4| get(ipv4, "method")) == Some("manual");
    let address = ipv4.filter(|_| has_own).and_then(|ipv4| {
        let dns: Vec<u32> = all(ipv4, "dns").unwrap_or_default();
        let dns = dns.into_iter().map(|dns| dns.to_ne_bytes().into());
        own_address(ipv4, "address-data", "gateway", dns.collect())
    });
    let users: Vec<String> = all(connection, "permissions").unwrap_or_default();
    let is_ours = user.is_some_and(|user| {
        let name = |entry: &String| entry.split(':').nth(1).map(String::from);
        users.len() == 1 && users.iter().filter_map(name).any(|name| name == user)
    });
    is_joined.then(|| Profile {
        path: path.clone(),
        id: WifiId {
            name: all(wireless, "ssid").unwrap_or_default(),
            security,
        },
        kept: KeptNetwork {
            joins_itself: get(connection, "autoconnect").unwrap_or(true),
            address,
            can_change: is_ours || rights.changes_all,
        },
        is_volatile: flags & VOLATILE != 0,
        last: get(connection, "timestamp").unwrap_or(0),
    })
}

/// The one of `profiles` to use for the network `id`: that in use, or else the last that was.
pub(super) fn best<'a>(
    profiles: &'a [Profile],
    id: &WifiId,
    used: Option<&OwnedObjectPath>,
) -> Option<&'a Profile> {
    let kept = profiles
        .iter()
        .filter(|profile| profile.id == *id && !profile.is_volatile);
    kept.max_by_key(|profile| (Some(&profile.path) == used, profile.last))
}

/// All of it, as it is shown.
pub(super) fn network(objects: &Objects, profiles: &[Profile], rights: Rights) -> Option<Network> {
    let manager = of(objects, ROOT, MANAGER)?;
    if !rights.connects {
        return None;
    }
    let sockets = objects.values().filter_map(|object| {
        let device = object.get(DEVICE)?;
        let state: u32 = get(device, "State")?;
        let is_one = get(device, "DeviceType") == Some(ETHERNET) && state > UNMANAGED;
        is_one.then_some(state == CONNECTED)
    });
    let reach = get(manager, "Connectivity");
    // With several ways out, it says how it is with the first, which can be a dead end.
    let mut devices = objects.values().filter_map(|object| object.get(DEVICE));
    let has_portal = devices.any(|device| get(device, "Ip4Connectivity") == Some(PORTAL));
    let has_to_sign_in = reach == Some(PORTAL) || (reach != Some(FULL) && has_portal);
    let page = get(manager, "ConnectivityCheckUri").filter(|page: &&str| !page.is_empty());
    let wifi = card(objects).map(|card| Wifi {
        is_on: get(manager, "WirelessEnabled").unwrap_or(false),
        is_blocked: get(manager, "WirelessHardwareEnabled") == Some(false),
        networks: networks(objects, &card, profiles),
    });
    Some(Network {
        cable: sockets.reduce(|one, other| one || other),
        wifi,
        sign_in: page.filter(|_| has_to_sign_in).map(Into::into),
    })
}

/// Those around and those that are kept. The one in use is first, and those out of reach are last.
fn networks(objects: &Objects, card: &Card<'_>, profiles: &[Profile]) -> Vec<WifiNetwork> {
    let used = used(objects, card);
    let link = match card.state {
        CONNECTED => Link::Connected,
        PREPARING..CONNECTED => Link::Connecting,
        _ => Link::Apart,
    };
    let is_used = |profile: &&Profile| link != Link::Apart && Some(&profile.path) == used.as_ref();
    let in_use = profiles.iter().find(is_used).map(|profile| &profile.id);
    let around = around(objects, card);
    let mut ids: Vec<&WifiId> = around.keys().collect();
    let kept = profiles.iter().filter(|profile| !profile.is_volatile);
    ids.extend(kept.map(|profile| &profile.id).chain(in_use));
    ids.sort();
    ids.dedup();
    let mut networks: Vec<_> = ids
        .into_iter()
        .map(|id| {
            let link = if Some(id) == in_use {
                link
            } else {
                Link::Apart
            };
            let is_connected = link == Link::Connected;
            WifiNetwork {
                id: id.clone(),
                strength: around.get(id).map(|percent| arcs(*percent)),
                link,
                now: is_connected.then(|| address_now(objects, card)).flatten(),
                kept: best(profiles, id, used.as_ref()).map(|profile| profile.kept.clone()),
            }
        })
        .collect();
    // They are in the order of their names, which counts among equals.
    networks.sort_by_key(|network| {
        let is_known = network.kept.is_some();
        Reverse((network.link != Link::Apart, network.strength, is_known))
    });
    networks
}

#[cfg(test)]
mod tests;
