use super::*;
use crate::display::{Display, DisplayMode, Displays};
use crate::network::{Link, Network, Wifi, WifiId, WifiNetwork, WifiSecurity};

fn first_start(preferences: Preferences) -> SettingsPages {
    let mut pages = pages(preferences);
    pages.open_first_start();
    pages
}

/// Its rows, each with its value.
fn rows(pages: &SettingsPages) -> Vec<(String, String)> {
    let rows = pages.view().sections.into_iter();
    rows.map(|row| (row.label, row.value)).collect()
}

fn value(pages: &SettingsPages, label: &str) -> Option<String> {
    let mut rows = rows(pages).into_iter();
    Some(rows.find(|(other, _)| other == label)?.1)
}

fn network(cable: Option<bool>, link: Link) -> Network {
    let home = WifiNetwork {
        id: WifiId {
            name: "Home".into(),
            security: WifiSecurity::Password,
        },
        strength: Some(3),
        link,
        now: None,
        kept: None,
    };
    Network {
        cable,
        wifi: Some(Wifi {
            is_on: true,
            is_blocked: false,
            networks: vec![home],
        }),
        sign_in: None,
    }
}

#[test]
fn it_has_only_what_the_machine_has() {
    let pages = first_start(Preferences::default());
    let labels: Vec<_> = rows(&pages).into_iter().map(|row| row.0).collect();
    assert_eq!(labels, ["Language", "Time zone", "Sound output", "Start"]);
    assert_eq!(pages.menu(), Some("Welcome"));
}

#[test]
fn it_says_how_everything_is_now() {
    let with = |cable, link| {
        let pages = first_start(Preferences {
            network: Some(network(cable, link)),
            ..preferences()
        });
        value(&pages, "Network").unwrap()
    };
    assert_eq!(with(None, Link::Apart), "Not connected");
    assert_eq!(with(None, Link::Connecting), "Not connected");
    assert_eq!(with(None, Link::Connected), "Home");
    assert_eq!(with(Some(false), Link::Connected), "Home");
    assert_eq!(with(Some(true), Link::Connected), "Connected");

    let mode = DisplayMode {
        width: 1920,
        height: 1080,
        refresh: 60_000,
    };
    let display = Display {
        id: "one".into(),
        modes: vec![mode],
        ..Display::default()
    };
    let pages = first_start(Preferences {
        displays: Some(Displays {
            all: vec![display],
            shown: Some(("one".into(), mode)),
            ..Displays::default()
        }),
        ..preferences()
    });
    assert_eq!(value(&pages, "Display").unwrap(), "1920 × 1080");
}

#[test]
fn what_is_chosen_leads_back_to_it() {
    let mut pages = first_start(Preferences {
        network: Some(network(None, Link::Apart)),
        ..preferences()
    });
    let mut labels = rows(&pages).into_iter().map(|row| row.0);
    let zone = labels.position(|label| label == "Time zone").unwrap();
    // The system comes before the parts of the world.
    let to_zone = vec![Down; zone];
    press(&mut pages, &[&to_zone[..], &[Confirm]].concat());
    assert!(!pages.view().in_sections);
    let chosen = press(&mut pages, &[Confirm]);
    assert!(matches!(chosen, Some(SettingsRequest::Time(_))));
    assert!(pages.view().in_sections && pages.is_first_start());
    assert_eq!(pages.view().section, zone);
}

#[test]
fn it_is_over_at_its_last_row_or_by_going_back() {
    for input in [&[Back][..], &[Down, Down, Down, Down, Down, Down, Confirm]] {
        let mut pages = first_start(Preferences::default());
        assert_eq!(
            press(&mut pages, input),
            Some(SettingsRequest::EndFirstStart)
        );
        assert!(!pages.is_first_start() && pages.menu().is_none());
    }
}
