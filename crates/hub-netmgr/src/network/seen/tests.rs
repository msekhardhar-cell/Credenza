use hub_core::Secret;
use zbus::zvariant::{ObjectPath, Value};

use super::*;
use crate::bus::value;
use crate::network::change;

const RIGHTS: Rights = Rights {
    connects: true,
    changes_all: false,
};
const CONFIG: &str = "org.freedesktop.NetworkManager.IP4Config";

fn at(path: &str) -> OwnedObjectPath {
    ObjectPath::try_from(format!("{ROOT}/{path}"))
        .unwrap()
        .into()
}

fn properties<const N: usize>(all: [(&str, Value<'_>); N]) -> Properties {
    let all = all.into_iter();
    all.map(|(name, to)| (name.into(), value(to).unwrap()))
        .collect()
}

fn add<const N: usize>(objects: &mut Objects, path: &str, of: &str, all: [(&str, Value<'_>); N]) {
    let object = objects.entry(at(path)).or_default();
    object.insert(of.into(), properties(all));
}

/// A machine as NetworkManager 1.56 described it, with a cable that leads nowhere and a card in
/// this `state`, which uses the profile 1.
fn machine(state: u32) -> Objects {
    let mut objects = Objects::new();
    let manager = properties([
        ("WirelessEnabled", true.into()),
        ("WirelessHardwareEnabled", true.into()),
        ("Connectivity", 4u32.into()),
        ("ConnectivityCheckUri", "http://check.example/".into()),
    ]);
    let root = ObjectPath::try_from(ROOT).unwrap().into();
    objects.insert(root, [(MANAGER.into(), manager)].into());
    let device = |kind: u32, state: u32| [("DeviceType", kind.into()), ("State", state.into())];
    add(&mut objects, "Devices/1", DEVICE, device(32, 100));
    add(&mut objects, "Devices/2", DEVICE, device(ETHERNET, 20));
    // One that somebody else sees to.
    add(&mut objects, "Devices/3", DEVICE, device(ETHERNET, 10));
    let active = match state {
        PREPARING..=CONNECTED => at("ActiveConnection/1"),
        _ => ObjectPath::try_from("/").unwrap().into(),
    };
    let card = [
        ("DeviceType", WIFI.into()),
        ("State", state.into()),
        ("ActiveConnection", active.into_inner().into()),
        ("Ip4Config", at("IP4Config/1").into_inner().into()),
    ];
    add(&mut objects, "Devices/4", DEVICE, card);
    let points: Vec<_> = (1..=7).map(|n| at(&format!("AccessPoint/{n}"))).collect();
    let points = points.into_iter().map(OwnedObjectPath::into_inner);
    let points = [("AccessPoints", points.collect::<Vec<_>>().into())];
    add(&mut objects, "Devices/4", WIRELESS, points);
    let mut point = |number: u32, name: &str, flags: [u32; 3], strength: u8| {
        let all = [
            ("Ssid", name.as_bytes().to_vec().into()),
            ("Flags", flags[0].into()),
            ("WpaFlags", flags[1].into()),
            ("RsnFlags", flags[2].into()),
            ("Strength", strength.into()),
        ];
        add(&mut objects, &format!("AccessPoint/{number}"), POINT, all);
    };
    point(1, "Home", [1, 0, 392], 40);
    point(2, "Home", [1, 0, 0x488], 90);
    point(3, "Café", [0, 0, 0], 60);
    point(4, "", [1, 0, 392], 100);
    point(5, "Office", [1, 0, 0x288], 95);
    point(6, "Old", [1, 0, 0], 20);
    point(7, "Quiet", [0, 0, 0x888], 60);
    let connection = [("Connection", at("Settings/1").into_inner().into())];
    add(&mut objects, "ActiveConnection/1", ACTIVE, connection);
    let entry = properties([("address", "10.77.2.55".into()), ("prefix", 24u32.into())]);
    let server = properties([("address", "10.77.2.1".into())]);
    let config = [
        ("AddressData", vec![entry].into()),
        ("Gateway", "10.77.2.1".into()),
        ("NameserverData", vec![server].into()),
    ];
    add(&mut objects, "IP4Config/1", CONFIG, config);
    objects
}

fn id(name: &str, security: WifiSecurity) -> WifiId {
    WifiId {
        name: name.into(),
        security,
    }
}

/// The profile with this number, as Hub makes it.
fn made(number: u32, id: &WifiId, flags: u32) -> Profile {
    let password = Secret("correct horse".into());
    let password = (id.security == WifiSecurity::Password).then_some(&password);
    let settings = change::new(id, password, (false, false), Some("me"));
    let path = at(&format!("Settings/{number}"));
    profile(&path, flags, &settings, Some("me"), RIGHTS).unwrap()
}

fn listed(network: &Network) -> Vec<(String, WifiSecurity, Option<u8>, Link)> {
    let networks = network.wifi.iter().flat_map(|wifi| &wifi.networks);
    let shown = |of: &WifiNetwork| (of.id.title(), of.id.security, of.strength, of.link);
    networks.map(shown).collect()
}

#[test]
fn networks_are_listed_with_the_one_in_use_first() {
    use WifiSecurity::{Open, Other, Password};
    let home = id("Home", Password);
    let gone = id("Attic", Password);
    let profiles = [made(1, &home, 0), made(2, &gone, 0)];
    let shown = network(&machine(CONNECTED), &profiles, RIGHTS).unwrap();
    assert_eq!(shown.cable, Some(false));
    assert_eq!(shown.sign_in, None);
    let expected = [
        ("Home", Password, Some(4), Link::Connected),
        ("Office", Other, Some(4), Link::Apart),
        ("Café", Open, Some(3), Link::Apart),
        ("Quiet", Open, Some(3), Link::Apart),
        ("Old", Other, Some(1), Link::Apart),
        ("Attic", Password, None, Link::Apart),
    ];
    let expected = expected.map(|(name, of, strength, link)| (name.into(), of, strength, link));
    assert_eq!(listed(&shown), expected);
    let first = &shown.wifi.as_ref().unwrap().networks[0];
    let now = first.now.as_ref().unwrap();
    assert_eq!(now.address, Ipv4Addr::new(10, 77, 2, 55));
    assert_eq!((now.prefix, now.dns.len()), (24, 1));
    let kept = first.kept.as_ref().unwrap();
    assert!(kept.joins_itself && kept.can_change && kept.address.is_none());

    // While it connects, and while it does not.
    let shown = network(&machine(50), &profiles, RIGHTS).unwrap();
    assert_eq!(listed(&shown)[0].3, Link::Connecting);
    let shown = network(&machine(30), &profiles, RIGHTS).unwrap();
    assert!(
        listed(&shown)
            .iter()
            .all(|network| network.3 == Link::Apart)
    );
}

#[test]
fn one_that_is_only_tried_is_not_known_yet() {
    let home = id("Home", WifiSecurity::Password);
    let shown = network(&machine(50), &[made(1, &home, 0x5)], RIGHTS).unwrap();
    let first = &shown.wifi.as_ref().unwrap().networks[0];
    assert_eq!((&first.id, first.link), (&home, Link::Connecting));
    assert_eq!(first.kept, None);
    assert_eq!(best(&[made(1, &home, 0x5)], &home, None), None);
}

#[test]
fn nothing_is_shown_that_cannot_be_used() {
    let objects = machine(30);
    assert_eq!(network(&objects, &[], Rights::default()), None);
    assert_eq!(network(&Objects::new(), &[], RIGHTS), None);
    let mut without = objects;
    without.remove(&at("Devices/2"));
    without.remove(&at("Devices/4"));
    let shown = network(&without, &[], RIGHTS).unwrap();
    assert_eq!(shown, Network::default());
}

#[test]
fn a_page_to_sign_in_on_is_told() {
    let page = |of_all: u32, of_card: u32| {
        let mut objects = machine(CONNECTED);
        let root = ObjectPath::try_from(ROOT).unwrap().into();
        let all = [
            (root, MANAGER, "Connectivity", of_all),
            (at("Devices/4"), DEVICE, "Ip4Connectivity", of_card),
        ];
        for (path, of, name, to) in all {
            let object = objects.get_mut(&path).unwrap();
            let properties = object.get_mut(of).unwrap();
            properties.insert(name.into(), value(to).unwrap());
        }
        network(&objects, &[], RIGHTS).unwrap().sign_in
    };
    assert_eq!(page(PORTAL, 1).as_deref(), Some("http://check.example/"));
    assert!(page(3, PORTAL).is_some(), "another way out is a dead end");
    assert_eq!(page(FULL, PORTAL), None, "there is another way out");
    assert_eq!(page(3, 3), None);
}

#[test]
fn an_own_address_is_read_as_it_was_written() {
    let home = id("Home", WifiSecurity::Password);
    let path = at("Settings/1");
    let mut settings = change::new(&home, None, (false, false), Some("me"));
    let own = OwnAddress {
        address: Ipv4Addr::new(192, 168, 1, 20),
        prefix: 16,
        gateway: Some(Ipv4Addr::new(192, 168, 0, 1)),
        dns: vec![Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(9, 9, 9, 9)],
    };
    let read = |settings: &Settings| {
        let read = profile(&path, 0, settings, Some("me"), RIGHTS).unwrap();
        read.kept
    };
    change::address(&mut settings, Some(&own));
    assert_eq!(read(&settings).address, Some(own));
    change::address(&mut settings, None);
    assert_eq!(read(&settings).address, None);
    change::joins_itself(&mut settings, false);
    assert!(!read(&settings).joins_itself);
}

#[test]
fn only_networks_of_the_user_can_be_changed() {
    let home = id("Home", WifiSecurity::Password);
    let path = at("Settings/1");
    let can_change = |of: Option<&str>, user, rights| {
        let settings = change::new(&home, None, (false, false), of);
        let read = profile(&path, 0, &settings, user, rights).unwrap();
        read.kept.can_change
    };
    assert!(can_change(Some("me"), Some("me"), RIGHTS));
    assert!(!can_change(Some("you"), Some("me"), RIGHTS));
    assert!(!can_change(None, Some("me"), RIGHTS), "of everybody");
    assert!(!can_change(Some("me"), None, RIGHTS));
    let all = Rights {
        changes_all: true,
        ..RIGHTS
    };
    assert!(can_change(None, Some("me"), all));

    // A network that this machine makes itself is none to be in.
    let mut settings = change::new(&home, None, (false, false), None);
    let wireless = settings.get_mut("802-11-wireless").unwrap();
    wireless.insert("mode".into(), value("ap").unwrap());
    assert_eq!(profile(&path, 0, &settings, None, RIGHTS), None);
}

#[test]
fn an_open_network_can_be_a_closed_book() {
    let objects = machine(30);
    assert!(is_enhanced(&objects, &id("Quiet", WifiSecurity::Open)));
    assert!(!is_enhanced(&objects, &id("Café", WifiSecurity::Open)));
    assert!(!is_enhanced(&objects, &id("Nowhere", WifiSecurity::Open)));
}
