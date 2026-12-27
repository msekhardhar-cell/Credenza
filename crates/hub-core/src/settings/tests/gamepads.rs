use super::*;

#[test]
fn the_buttons_of_a_gamepad_are_assigned_and_reset() {
    let gamepad = |id, usable, assigned| Gamepad {
        id,
        name: format!("Pad {id}"),
        usable,
        assigned,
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
    assert_eq!(rows(&pages)[1], ("Pad 4".into(), "Not recognized".into()));
    pages.pick_row(1);
    assert_eq!(rows(&pages).len(), 1, "there is nothing to reset");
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
    assert_eq!(rows(&pages), [("Pad 3".into(), String::new())]);
    pages.set_preferences(with(vec![]));
    assert!(pages.view().in_sections);
}
