use hub_traits::{Control, Key, Pressed};

use super::*;
use crate::controls::Keys;
use crate::library::ItemId;
use crate::settings::collections::Lists;
use crate::settings::menu::Subject;
use crate::view::ViewCell;

fn with_consoles() -> Preferences {
    Preferences {
        consoles: vec![System::Nintendo64, System::Snes],
        gamepads: vec![Gamepad {
            id: 1,
            name: "Pad".into(),
            model: "a".into(),
            usable: true,
            assigned: false,
            battery: None,
        }],
        ..preferences()
    }
}

/// The rows of the table, as the button and what is in each column.
fn table(pages: &SettingsPages) -> Vec<[String; 3]> {
    let rows = pages.view().rows.into_iter();
    let cells = |row: ViewSettingsRow| {
        let [keyboard, gamepad] = &row.cells[..] else {
            panic!("two columns");
        };
        let (keyboard, gamepad) = (keyboard.value.clone(), gamepad.value.clone());
        [row.label, keyboard, gamepad]
    };
    rows.map(cells).collect()
}

/// Presses this for the button in focus, and carries out what that asks for.
fn assign(pages: &mut SettingsPages, pressed: Pressed) -> GameSettings {
    let asked = press(pages, &[Confirm]);
    assert_eq!(asked, Some(SettingsRequest::Hear));
    pages.set_hearing(true);
    let view = pages.view();
    let waits = |row: &ViewSettingsRow| row.cells.iter().any(|cell| cell.value == "Press…");
    let waiting: Vec<_> = view.rows.iter().map(waits).collect();
    assert!(view.hearing && waiting[view.focused]);
    assert_eq!(waiting.iter().filter(|waits| **waits).count(), 1);
    pages.set_hearing(false);
    let request = pages.heard(pressed);
    carry_out(pages, request)
}

fn carry_out(pages: &mut SettingsPages, request: Option<SettingsRequest>) -> GameSettings {
    let Some(SettingsRequest::Game(scope, settings)) = request else {
        panic!("nothing asked for");
    };
    let mut preferences = pages.preferences.clone();
    preferences.players.set_games(scope, settings.clone());
    pages.set_preferences(preferences);
    settings
}

#[test]
fn the_buttons_of_a_console_change_places() {
    let mut pages = pages(with_consoles());
    open(&mut pages, &["Games", "Controls"]);
    let snes = System::Snes.label();
    assert_eq!(labels(&pages)[1], format!("{snes} "));
    press(&mut pages, &[Down, Confirm]);
    let view = pages.view();
    let all = System::Snes.controls().len();
    let buttons = table(&pages);
    assert_eq!(buttons.len(), all);
    assert_eq!(buttons[0], ["Up", "↑", "Up"]);
    assert_eq!(buttons[4], ["A", "X", "Right button"]);
    assert_eq!(buttons[5], ["B", "Z", "Bottom button"]);
    assert_eq!((view.rows[0].symbol, view.rows[4].symbol), ("↑", ""));

    pages.focus(4);
    let south = Pressed::Control(Control::South);
    assign(&mut pages, south);
    let buttons = table(&pages);
    assert_eq!(buttons[4], ["A", "X", "Bottom button"]);
    assert_eq!(buttons[5], ["B", "Z", "Right button"]);
    press(&mut pages, &[Back]);
    assert_eq!(labels(&pages)[1], format!("{snes} Assigned"));

    // Changing it back is the same as resetting it.
    press(&mut pages, &[Confirm]);
    pages.focus(5);
    let settings = assign(&mut pages, south);
    assert_eq!(settings, GameSettings::default());
    assert_eq!(table(&pages).len(), all);
}

#[test]
fn focus_goes_over_the_drawing_of_a_gamepad() {
    let mut pages = pages(with_consoles());
    open(&mut pages, &["Games", "Controls"]);
    press(&mut pages, &[Confirm]);
    let nintendo_64 = pages.view().drawing;
    press(&mut pages, &[Back, Down, Confirm]);
    let view = pages.view();
    assert!(view.drawing.is_some() && view.drawing != nintendo_64);
    assert!(view.rows.iter().all(|row| row.spot.is_some()));
    let focused = |pages: &SettingsPages| {
        let view = pages.view();
        view.rows[view.focused].label.clone()
    };
    assert_eq!(focused(&pages), "Up");
    press(&mut pages, &[Right, Right]);
    assert_eq!(focused(&pages), "Select");
    press(&mut pages, &[Right, Right, Right]);
    assert_eq!(focused(&pages), "A");
    // There is nothing beyond its edges, but the tabs above.
    press(&mut pages, &[Right, Down, Down]);
    assert_eq!(focused(&pages), "B");
    press(&mut pages, &[Up, Up]);
    assert_eq!(focused(&pages), "R");
    assert!(matches!(pages.handle_input(Up), Outcome::Above));

    // Once something is assigned it can be reset, below.
    assign(&mut pages, Pressed::Key(Key::Space));
    assert_eq!(focused(&pages), "R", "focus stays");
    press(&mut pages, &[Down, Down, Down]);
    let view = pages.view();
    assert_eq!((view.focused, view.column), (view.rows.len() - 1, 0));
    let request = press(&mut pages, &[Confirm]);
    assert_eq!(carry_out(&mut pages, request), GameSettings::default());
    assert!(pages.view().rows[pages.view().focused].spot.is_some());
}

#[test]
fn each_column_is_reset_by_itself() {
    let mut pages = pages(with_consoles());
    open(&mut pages, &["Games", "Controls"]);
    press(&mut pages, &[Confirm]);
    let reset = pages.view().rows.len();
    // As with the mouse, at the first cell.
    let Outcome::Request(SettingsRequest::Hear) = pages.pick_cell(0, 0) else {
        panic!("something is asked for");
    };
    assign(&mut pages, Pressed::Key(Key::Space));
    let view = pages.view();
    assert_eq!(view.rows.len(), reset + 1);
    let enabled = |cell: &ViewCell| cell.enabled;
    let can_be: Vec<_> = view.rows[reset].cells.iter().map(enabled).collect();
    assert_eq!(can_be, [true, false]);

    press(&mut pages, &[Right]);
    let east = Pressed::Control(Control::East);
    let both = assign(&mut pages, east);
    assert!(both.keys.is_some() && both.buttons.is_some());
    pages.focus(reset);
    let request = press(&mut pages, &[Left, Left, Confirm]);
    let left = carry_out(&mut pages, request);
    assert_eq!((left.keys, left.buttons), (None, both.buttons));
    assert_eq!(press(&mut pages, &[Confirm]), None, "it is done");
    let request = press(&mut pages, &[Right, Confirm]);
    assert_eq!(carry_out(&mut pages, request), GameSettings::default());
    assert_eq!(pages.view().rows.len(), reset);
}

#[test]
fn keys_go_from_the_console_to_the_game() {
    let mut pages = pages(with_consoles());
    open(&mut pages, &["Games", "Controls"]);
    press(&mut pages, &[Confirm, Left]);
    // Its games are played with the stick, which has the arrows.
    assert_eq!(table(&pages)[4][..2], ["A", "Z"]);
    let last = table(&pages).pop().unwrap();
    assert_eq!(last[..2], ["Left stick right", "→"]);
    pages.focus(4);
    let space = Pressed::Key(Key::Space);
    assign(&mut pages, space);
    assert_eq!(table(&pages)[4][1], "Space");
    for own in [Key::Escape, Key::Char('\u{f704}')] {
        assert_eq!(pages.heard(Pressed::Key(own)), None);
    }

    // A game starts from there, and has the rest for itself.
    let game = Scope::Item(ItemId::new(7));
    pages.open_menu(Subject {
        title: "Game".into(),
        kind: Some(ContentKind::Game),
        favorite: false,
        start: None,
        added: None,
        scopes: vec![game.clone(), Scope::all_of(System::Nintendo64)],
        twins: Vec::new(),
        target: crate::edits::Target::Item(ItemId::new(7)),
        details: Vec::new(),
        matching: Vec::new(),
        lists: Lists::default(),
    });
    pages.pick_section(0);
    assert_eq!(labels(&pages)[0], "Controls ");
    press(&mut pages, &[Confirm, Left]);
    pages.focus(4);
    assert_eq!(table(&pages)[4][1], "Space");
    let settings = assign(&mut pages, Pressed::Key(Key::Tab));
    let keys = Keys::usual(System::Nintendo64);
    assert_eq!(settings.keys, Some(keys.with(Control::South, Key::Tab)));
    assert_eq!(settings.buttons, None);
    assert_eq!(pages.preferences.players.games(&game), settings);
}

#[test]
fn there_can_be_no_gamepad() {
    let mut pages = pages(Preferences {
        gamepads: Vec::new(),
        ..with_consoles()
    });
    open(&mut pages, &["Games", "Controls"]);
    press(&mut pages, &[Confirm]);
    let view = pages.view();
    assert!(view.rows[0].cells[0].enabled && !view.rows[0].cells[1].enabled);
    let request = press(&mut pages, &[Confirm]);
    assert_eq!(request, Some(SettingsRequest::Hear), "for a key");

    // There is nothing to assign them for.
    pages.set_preferences(preferences());
    open(&mut pages, &["Games"]);
    assert!(!labels(&pages).contains(&"Controls ".to_string()));
}
