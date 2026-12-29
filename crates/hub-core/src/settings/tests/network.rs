use std::net::Ipv4Addr;

use super::*;
use crate::bluetooth::{BluetoothDevice, BluetoothKind, PairingCode, PairingQuestion};
use crate::network::{KeptNetwork, Link, OwnAddress, Wifi, WifiNetwork, WifiSecurity};

fn id(name: &str, security: WifiSecurity) -> WifiId {
    WifiId {
        name: name.into(),
        security,
    }
}

fn wifi(name: &str, security: WifiSecurity) -> WifiNetwork {
    WifiNetwork {
        id: id(name, security),
        strength: Some(3),
        link: Link::Apart,
        now: None,
        kept: None,
    }
}

fn home() -> WifiNetwork {
    WifiNetwork {
        link: Link::Connected,
        now: Some(address(20)),
        kept: Some(KeptNetwork {
            joins_itself: true,
            address: None,
            can_change: true,
        }),
        ..wifi("Home", WifiSecurity::Password)
    }
}

fn address(last: u8) -> OwnAddress {
    OwnAddress {
        address: Ipv4Addr::new(192, 168, 1, last),
        prefix: 24,
        gateway: Some(Ipv4Addr::new(192, 168, 1, 1)),
        dns: vec![Ipv4Addr::new(192, 168, 1, 1)],
    }
}

fn with(networks: Vec<WifiNetwork>) -> Preferences {
    let wifi = Wifi {
        is_on: true,
        is_blocked: false,
        networks,
    };
    Preferences {
        network: Some(Network {
            cable: Some(false),
            wifi: Some(wifi),
            sign_in: None,
        }),
        ..preferences()
    }
}

fn some() -> Vec<WifiNetwork> {
    vec![
        home(),
        wifi("Café", WifiSecurity::Open),
        wifi("Neighbor", WifiSecurity::Password),
        wifi("Office", WifiSecurity::Other),
    ]
}

fn network(request: Option<SettingsRequest>) -> NetworkRequest {
    match request {
        Some(SettingsRequest::Network(request)) => request,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_network_is_joined_by_confirming_it() {
    let mut pages = pages(with(some()));
    open(&mut pages, &["Network"]);
    let rows = pages.view().rows;
    let shown: Vec<_> = rows.iter().map(|row| (&*row.label, &*row.value)).collect();
    let expected = [
        ("Cable", "Not connected"),
        ("Wi-Fi", ""),
        ("Home", "Connected"),
        ("Café", ""),
        ("Neighbor", ""),
        ("Office", ""),
        ("Hidden network", ""),
    ];
    assert_eq!(shown, expected);
    assert_eq!(rows[1].control, ViewControl::Switch(true));
    assert_eq!(rows[3].icon, Some(ViewIcon::Wifi(3, false)));
    assert_eq!(rows[4].icon, Some(ViewIcon::Wifi(3, true)));

    focus(&mut pages, "Café");
    let open_one = NetworkRequest::Join(id("Café", WifiSecurity::Open), None);
    assert_eq!(network(press(&mut pages, &[Confirm])), open_one);

    focus(&mut pages, "Office");
    assert_eq!(press(&mut pages, &[Confirm]), None);
    assert!(pages.view().note.contains("more than a password"));

    focus(&mut pages, "Neighbor");
    press(&mut pages, &[Confirm]);
    assert!(pages.typing().is_some_and(|typing| typing.secret));
    let request = network(pages.submit(" pass word "));
    assert!(!format!("{request:?}").contains("pass word"));
    let password = Some(Secret(" pass word ".into()));
    let join = NetworkRequest::Join(id("Neighbor", WifiSecurity::Password), password);
    assert_eq!(request, join, "with the spaces at its ends");
    assert_eq!(pages.view().page, "Network");
}

#[test]
fn a_hidden_network_is_asked_for_by_name_and_password() {
    let mut pages = pages(with(some()));
    open(&mut pages, &["Network", "Hidden network"]);
    assert!(pages.typing().is_some_and(|typing| !typing.secret));
    assert_eq!(pages.view().note, "Name of the network");
    assert_eq!(pages.submit("Attic"), None);
    assert_eq!(pages.view().note, "Password for Attic");
    assert!(pages.typing().is_some_and(|typing| typing.secret));
    let password = Some(Secret("12345678".into()));
    let join = NetworkRequest::JoinHidden("Attic".into(), password);
    assert_eq!(network(pages.submit("12345678")), join);
    assert_eq!(pages.view().page, "Network");

    // Without a password it is an open one, and without a name it is none.
    open(&mut pages, &["Network", "Hidden network"]);
    pages.submit("Attic");
    let join = NetworkRequest::JoinHidden("Attic".into(), None);
    assert_eq!(network(pages.submit("")), join);
    open(&mut pages, &["Network", "Hidden network"]);
    assert_eq!(pages.submit(" "), None);
    assert!(!pages.is_typing());
}

#[test]
fn focus_stays_on_a_network_while_the_list_changes() {
    let mut pages = pages(with(some()));
    let focused = |pages: &SettingsPages| {
        let view = pages.view();
        view.rows[view.focused].label.clone()
    };
    open(&mut pages, &["Network"]);
    focus(&mut pages, "Neighbor");
    let mut others = some();
    others.insert(1, wifi("New", WifiSecurity::Open));
    others.swap(3, 4);
    pages.set_preferences(with(others.clone()));
    assert_eq!(focused(&pages), "Neighbor");
    focus(&mut pages, "Hidden network");
    pages.set_preferences(with(some()));
    assert_eq!(focused(&pages), "Hidden network");

    // The section stays too, as those above it come and go.
    open(&mut pages, &["Library"]);
    pages.set_preferences(preferences());
    assert_eq!(pages.view().page, "Library");
    assert_eq!(pages.view().sections[pages.view().section].label, "Library");
    // Without anyone to ask about networks, there is no page about them.
    pages.set_preferences(with(some()));
    open(&mut pages, &["Network", "Home"]);
    pages.set_preferences(preferences());
    assert!(pages.view().in_sections);
}

#[test]
fn a_known_network_can_be_changed_and_forgotten() {
    let mut pages = pages(with(some()));
    let home_id = || id("Home", WifiSecurity::Password);
    open(&mut pages, &["Network", "Home"]);
    let shown = |pages: &SettingsPages| {
        let rows = pages.view().rows.into_iter();
        let shown: Vec<_> = rows.map(|row| (row.label, row.value)).collect();
        shown
    };
    let expected = [
        ("Disconnect", ""),
        ("Password", ""),
        ("Connect automatically", ""),
        ("IP address", "192.168.1.20"),
        ("Forget", ""),
    ];
    assert_eq!(
        shown(&pages),
        expected.map(|(label, value)| (label.into(), value.into()))
    );
    assert_eq!(
        network(press(&mut pages, &[Confirm])),
        NetworkRequest::Leave
    );
    let not_itself = NetworkRequest::JoinItself(home_id(), false);
    assert_eq!(
        network(press(&mut pages, &[Down, Down, Confirm])),
        not_itself
    );

    // An own address begins with the one it has.
    press(&mut pages, &[Down, Confirm]);
    assert_eq!(shown(&pages).len(), 2);
    press(&mut pages, &[Confirm]);
    let expected = [
        ("Automatic", ""),
        ("IP address", "192.168.1.20/24"),
        ("Gateway", "192.168.1.1"),
        ("DNS", "192.168.1.1"),
        ("Apply", ""),
    ];
    assert_eq!(
        shown(&pages),
        expected.map(|(label, value)| (label.into(), value.into()))
    );
    press(&mut pages, &[Down, Confirm]);
    assert_eq!(pages.submit("192.168.1"), None);
    assert!(pages.is_typing(), "it is not taken");
    assert!(pages.view().note.contains("not an IP address"));
    assert_eq!(pages.submit("192.168.1.30"), None);
    assert!(!pages.is_typing());
    focus(&mut pages, "Apply");
    let own = NetworkRequest::Address(home_id(), Some(address(30)));
    assert_eq!(network(press(&mut pages, &[Confirm])), own);
    assert_eq!(pages.view().rows[0].label, "Disconnect");

    // Without an address there is nothing to apply.
    open(&mut pages, &["Network", "Home", "IP address", "Automatic"]);
    press(&mut pages, &[Down, Confirm]);
    pages.submit("");
    focus(&mut pages, "Apply");
    assert_eq!(press(&mut pages, &[Confirm]), None);
    assert!(pages.view().note.contains("needs an IP address"));
    // Back to the one that the network gives.
    focus(&mut pages, "Automatic");
    press(&mut pages, &[Confirm, Down]);
    let given = NetworkRequest::Address(home_id(), None);
    assert_eq!(network(press(&mut pages, &[Confirm])), given);

    open(&mut pages, &["Network", "Home"]);
    focus(&mut pages, "Forget");
    let forget = NetworkRequest::Forget(home_id());
    assert_eq!(network(press(&mut pages, &[Confirm])), forget);
    assert_eq!(pages.view().page, "Network");
}

#[test]
fn a_network_of_the_system_can_only_be_used() {
    let mut of_system = home();
    of_system.link = Link::Apart;
    of_system.strength = None;
    of_system.now = None;
    if let Some(kept) = &mut of_system.kept {
        kept.can_change = false;
    }
    let mut pages = pages(with(vec![of_system]));
    open(&mut pages, &["Network", "Home"]);
    let rows = pages.view().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!((&*rows[0].value, rows[0].enabled), ("Out of reach", false));
}

#[test]
fn a_switch_on_the_machine_is_stronger() {
    let mut blocked = with(some());
    if let Some(wifi) = blocked.network.as_mut().and_then(|of| of.wifi.as_mut()) {
        wifi.is_blocked = true;
    }
    let mut pages = pages(blocked);
    open(&mut pages, &["Network"]);
    let rows = pages.view().rows;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].control, ViewControl::Switch(false));
    assert_eq!(press(&mut pages, &[Down, Confirm]), None);
    assert!(!pages.view().note.is_empty());
}

fn device(id: &str, is_paired: bool) -> BluetoothDevice {
    BluetoothDevice {
        id: id.into(),
        name: id.to_uppercase(),
        kind: BluetoothKind::Gamepad,
        is_paired,
        link: Link::Apart,
        battery: None,
    }
}

fn around(devices: Vec<BluetoothDevice>, code: Option<PairingCode>) -> Preferences {
    let question = code.map(|code| PairingQuestion {
        device: "NEW".into(),
        code,
    });
    Preferences {
        bluetooth: Some(Bluetooth {
            is_on: true,
            is_blocked: false,
            devices,
            question,
        }),
        ..preferences()
    }
}

fn bluetooth(request: Option<SettingsRequest>) -> BluetoothRequest {
    match request {
        Some(SettingsRequest::Bluetooth(request)) => request,
        other => panic!("{other:?}"),
    }
}

#[test]
fn devices_are_paired_used_and_forgotten() {
    let connected = BluetoothDevice {
        link: Link::Connected,
        battery: Some(80),
        ..device("old", true)
    };
    let devices = vec![connected, device("new", false)];
    let mut pages = pages(around(devices.clone(), None));
    assert_eq!(pages.looking(), None);
    open(&mut pages, &["Bluetooth"]);
    assert_eq!(pages.looking(), Some(Looking::BluetoothDevices));
    let rows = pages.view().rows;
    assert_eq!((&*rows[1].label, &*rows[1].value), ("OLD", "80%"));
    focus(&mut pages, "NEW");
    let pair = BluetoothRequest::Pair("new".into());
    assert_eq!(bluetooth(press(&mut pages, &[Confirm])), pair);

    // What is asked before opens by itself, and the answer closes it.
    let compare = Some(PairingCode::Compare("012345".into()));
    pages.set_preferences(around(devices.clone(), compare));
    assert_eq!(pages.view().note, "Does NEW show 012345?");
    let yes = BluetoothRequest::Answer(true);
    assert_eq!(bluetooth(press(&mut pages, &[Confirm])), yes);
    let no = BluetoothRequest::Answer(false);
    assert_eq!(bluetooth(press(&mut pages, &[Down, Confirm])), no);
    assert_eq!(bluetooth(press(&mut pages, &[Back])), no);
    pages.set_preferences(around(devices.clone(), None));
    assert_eq!(pages.view().page, "Bluetooth");

    let code = Some(PairingCode::Type("4711".into()));
    pages.set_preferences(around(devices.clone(), code.clone()));
    assert!(pages.view().note.contains("4711"));
    assert_eq!(pages.view().rows.len(), 1);
    pages.set_preferences(around(devices.clone(), None));

    // Nobody is asked anything on another page.
    open(&mut pages, &["Library"]);
    pages.set_preferences(around(devices.clone(), code));
    assert_eq!(pages.view().page, "Library");
    pages.set_preferences(around(devices, None));

    open(&mut pages, &["Bluetooth", "OLD"]);
    let disconnect = BluetoothRequest::Disconnect("old".into());
    assert_eq!(bluetooth(press(&mut pages, &[Confirm])), disconnect);
    let forget = BluetoothRequest::Forget("old".into());
    assert_eq!(bluetooth(press(&mut pages, &[Down, Confirm])), forget);
    assert_eq!(pages.view().page, "Bluetooth");
}
