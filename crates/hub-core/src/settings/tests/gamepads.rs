use crate::input::{GamepadStyle, Vibration};

use super::*;

#[test]
fn the_buttons_of_a_gamepad_are_assigned_and_reset() {
    let gamepad = |id, usable, assigned| Gamepad {
        id,
        name: format!("Pad {id}"),
        model: format!("model {id}"),
        usable,
        assigned,
        battery: (id == 4).then_some(80),
    };
    let with = |gamepads| Preferences {
        gamepads,
        ..preferences()
    };
    let rows = |pages: &SettingsPages| {
        let rows = pages.view().rows.into_iter();
        rows.map(|row| (row.label, row.value)).collect::<Vec<_>>()
    };
    let mut pages = pages(with(vec![]));
    // There is nothing to go to.
    assert!(matches!(pages.pick_section(2), Outcome::Handled));
    assert!(pages.view().in_sections);
    assert_eq!(pages.view().note, "No gamepad is connected.");

    pages.set_preferences(with(vec![
        gamepad(3, true, false),
        gamepad(4, false, false),
    ]));
    assert_eq!(pages.view().note, "");
    pages.pick_section(2);
    assert_eq!(rows(&pages), [("Gamepads".into(), "2".into())]);
    pages.pick_row(0);
    assert_eq!(rows(&pages)[1], ("Pad 4".into(), "Not recognized".into()));
    pages.pick_row(1);
    let labels = |pages: &SettingsPages| {
        let rows = rows(pages).into_iter();
        rows.map(|(label, _)| label).collect::<Vec<_>>()
    };
    // There is nothing to reset.
    assert_eq!(labels(&pages), ["Assign buttons", "Dead zone", "Battery"]);
    assert_eq!(rows(&pages)[2].1, "80%");
    let Outcome::Request(SettingsRequest::AssignButtons(4)) = pages.pick_row(0) else {
        panic!("not asked to assign");
    };

    pages.set_assigning(Some(vec![]));
    assert_eq!((rows(&pages).len(), pages.view().focused), (14, 0));
    pages.set_assigning(Some(vec![true, false]));
    assert_eq!(pages.view().focused, 2);
    assert_eq!(rows(&pages)[1], ("Down".into(), "None".into()));
    assert_eq!(rows(&pages)[2], ("Left".into(), "Press…".into()));
    pages.set_assigning(None);
    pages.set_preferences(with(vec![gamepad(4, true, true)]));
    assert_eq!(rows(&pages)[1].0, "Reset buttons");

    // It is disconnected.
    pages.set_preferences(with(vec![gamepad(3, true, false)]));
    assert_eq!(labels(&pages), ["Pad 3", "Vibration"]);
    pages.set_preferences(with(vec![]));
    assert_eq!(pages.view().page, "Input");
    assert!(rows(&pages).is_empty());
}

#[test]
fn players_are_told_of_the_dead_zone_of_each_model() {
    let gamepad = |id, model: &str| Gamepad {
        id,
        name: model.into(),
        model: model.into(),
        usable: true,
        assigned: false,
        battery: None,
    };
    let style = |vibration, dead_zones: &[(&str, u32)]| GamepadStyle {
        vibration,
        dead_zones: dead_zones
            .iter()
            .map(|(of, by)| (of.to_string(), *by))
            .collect(),
    };
    let with = |gamepads| Preferences {
        input: InputStyle {
            gamepads,
            ..InputStyle::default()
        },
        gamepads: vec![gamepad(1, "a"), gamepad(2, "b")],
        ..preferences()
    };
    let mut pages = pages(with(style(Vibration::Strong, &[("b", 5)])));
    open(&mut pages, &["Input", "Gamepads", "a"]);
    let further = press(&mut pages, &[Down, Confirm, Down, Down, Confirm]);
    let both = style(Vibration::Strong, &[("a", 10), ("b", 5)]);
    assert_eq!(further, Some(SettingsRequest::Gamepads(both)));

    open(&mut pages, &["Input", "Gamepads", "b"]);
    let none = press(&mut pages, &[Down, Confirm, Up, Confirm]);
    let usual = style(Vibration::Strong, &[]);
    assert_eq!(none, Some(SettingsRequest::Gamepads(usual)));

    open(&mut pages, &["Input", "Gamepads", "Vibration"]);
    let weaker = press(&mut pages, &[Up, Confirm]);
    let medium = style(Vibration::Medium, &[("b", 5)]);
    assert_eq!(weaker, Some(SettingsRequest::Gamepads(medium)));
}
