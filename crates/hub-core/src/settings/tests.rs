mod content;
mod controls;
mod emulators;
mod files;
mod gamepads;
mod interface;
mod library;
mod pc;
mod shelves;
mod sound;
mod time;
mod utilities;

use NavInput::{Back, Confirm, Down, Left, Right, Search, Up};

use super::*;
use crate::player::{Aspect, MOST_RUN_AHEAD, Shader};
use crate::query::Group;

fn theme(id: &str, problem: Option<&str>) -> ThemeChoice {
    ThemeChoice {
        id: id.into(),
        name: id.to_uppercase(),
        problem: problem.map(String::from),
    }
}

fn preferences() -> Preferences {
    Preferences {
        themes: vec![Themes {
            kind: ContentKind::Game,
            choices: vec![
                theme("default", None),
                theme("old", Some("too old")),
                theme("light", None),
            ],
            chosen: "default".into(),
            locked: None,
            fields: Vec::new(),
        }],
        ..Preferences::default()
    }
}

fn pages(preferences: Preferences) -> SettingsPages {
    let mut pages = SettingsPages::new();
    pages.set_preferences(preferences);
    pages
}

/// Presses `inputs`, returning what the last one asked for.
fn press(pages: &mut SettingsPages, inputs: &[NavInput]) -> Option<SettingsRequest> {
    let mut last = None;
    for &input in inputs {
        last = match pages.handle_input(input) {
            Outcome::Request(request) => Some(request),
            _ => None,
        };
    }
    last
}

#[test]
fn the_sections_stay_beside_the_page() {
    let mut pages = pages(preferences());
    let sections = pages.view().sections.into_iter();
    let sections: Vec<_> = sections.map(|row| row.label).collect();
    let shared = ["Interface", "Sound", "Gamepads", "Library", "Utilities"];
    let kinds = ["Games", "Video", "Music", "Comics"];
    assert_eq!(sections, [&shared[..], &kinds].concat());
    press(&mut pages, &[Down; 5]);
    let preview = pages.view();
    assert!(preview.in_sections);
    assert_eq!(preview.section, 5);
    assert_eq!(preview.page, "Kind(Game)");
    assert_eq!(preview.rows[0].value, "DEFAULT");

    let opened = press(&mut pages, &[Right]);
    assert_eq!(opened, Some(SettingsRequest::Refresh));
    let view = pages.view();
    assert!(!view.in_sections);
    assert_eq!((view.section, &view.page), (5, &preview.page));
    assert_eq!(view.rows, preview.rows);

    // Left changes a row that has values, and else goes to the sections.
    open(&mut pages, &["Interface"]);
    let language = press(&mut pages, &[Left]);
    assert!(matches!(language, Some(SettingsRequest::Language(_))));
    assert_eq!(press(&mut pages, &[Down, Down, Down, Left]), None);
    assert!(pages.view().in_sections);

    // What the desktop has to allow is only asked for: the switch follows once it has.
    let labels = pages.view().rows;
    let key = labels
        .iter()
        .position(|row| row.label == "Overlay with Shift+Tab");
    open(&mut pages, &["Interface"]);
    let asked = press(&mut pages, &vec![Down; key.unwrap()]).or(press(&mut pages, &[Confirm]));
    assert_eq!(asked, Some(SettingsRequest::OverlayKey(true)));

    // Further in, only back leaves a page.
    open(&mut pages, &["Games", "Theme"]);
    press(&mut pages, &[Left]);
    assert_eq!(pages.view().page, "Themes(Game)");
    assert_eq!(pages.view().section, 5);
}

/// Goes from the sections to the page behind the rows with these `labels`, returning what
/// opening it asked for.
fn open(pages: &mut SettingsPages, labels: &[&str]) -> Option<SettingsRequest> {
    pages.reset();
    let mut last = None;
    for label in labels {
        focus(pages, label);
        last = press(pages, &[Confirm]);
    }
    last
}

/// Goes down to the row with this `label`.
fn focus(pages: &mut SettingsPages, label: &str) {
    let view = pages.view();
    let rows = if view.in_sections {
        &view.sections
    } else {
        &view.rows
    };
    let Some(row) = rows.iter().position(|row| row.label == label) else {
        panic!("no {label} in {rows:?}");
    };
    pages.focus(row);
}

fn labels(pages: &SettingsPages) -> Vec<String> {
    let rows = pages.view().rows.into_iter();
    let shown = |row: ViewSettingsRow| match row.control {
        ViewControl::Switch(true) => "On".into(),
        ViewControl::Switch(false) => "Off".into(),
        ViewControl::Chosen => format!("{}✓", row.value),
        _ => row.value,
    };
    rows.map(|row| format!("{} {}", row.label.clone(), shown(row)))
        .collect()
}

/// Presses `inputs`, carrying out the last request for the settings of games.
fn set_up(pages: &mut SettingsPages, inputs: &[NavInput]) -> GameSettings {
    let Some(SettingsRequest::Game(scope, settings)) = press(pages, inputs) else {
        panic!("no settings asked for");
    };
    let mut preferences = pages.preferences.clone();
    preferences.players.set_games(scope, settings.clone());
    pages.set_preferences(preferences);
    settings
}
