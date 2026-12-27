use std::path::PathBuf;

use super::*;
use crate::asking::{BiosQuestion, BiosStage, Lack};
use crate::settings::{Files, Listing};
use crate::system::System;

fn question(stage: BiosStage, game: Option<ItemId>) -> BiosQuestion {
    BiosQuestion {
        emulator: "pcsx2".into(),
        lacks: vec![Lack::new(System::PlayStation2, None)],
        game,
        anew: false,
        stage,
    }
}

/// Says that a folder with nothing in it is open in the file browser.
fn show_folder(app: &mut AppState) {
    app.set_listing(Listing {
        path: "/games/bios".into(),
        parent: Some("/games".into()),
        ..Listing::default()
    });
}

fn title(app: &AppState) -> String {
    app.view().dialog.expect("a question").title
}

#[test]
fn a_folder_with_bios_files_is_asked_for_over_the_games() {
    let mut app = AppState::new(library());
    press(&mut app, &[Confirm, Right]);
    let before = app.view();
    let game = Some(ItemId::for_content(ContentKind::Game, "/roms/B".as_ref()));
    app.ask_for_bios(question(BiosStage::Looking, game));
    assert_eq!(title(&app), "Getting the BIOS for PlayStation 2…");
    // Nothing else reacts, and there is one answer.
    assert_eq!(press(&mut app, &[NextTab, Down, Right]), None);
    assert_eq!(app.view().dialog.unwrap().focused, 0);
    assert_eq!(app.view().active_tab, before.active_tab);

    let missing = question(BiosStage::Missing, game);
    app.ask_for_bios(missing.clone());
    assert_eq!(app.bios_question(), Some(&missing));
    assert_eq!(title(&app), "PlayStation 2 needs its BIOS.");
    let browse = Some(Effect::Settings(SettingsRequest::Browse(Files::None, None)));
    assert_eq!(press(&mut app, &[Confirm]), browse);
    assert_eq!(app.bios_question(), None);
    show_folder(&mut app);
    let view = app.view();
    assert!(view.menu.is_some() && view.dialog.is_none());
    let menu = view.menu.unwrap();
    assert_eq!((&*menu.title, menu.of_card), ("PlayStation 2", false));
    let rows = view.settings.unwrap().rows;
    assert_eq!(rows[0].label, "Use this folder");
    // Up to the first row, and not out of it.
    let folder: PathBuf = "/games/bios".into();
    let choose = SettingsRequest::BiosFolder(missing.clone(), folder);
    let chosen = press(&mut app, &[Left, Up, Up, Confirm]);
    assert_eq!(chosen, Some(Effect::Settings(choose)));
    assert_eq!(app.view(), before, "back at the game");

    app.ask_for_bios(question(BiosStage::NotThere, game));
    let asked = "There is no BIOS for PlayStation 2 in that folder.";
    assert_eq!(title(&app), asked);
    press(&mut app, &[Confirm]);
    show_folder(&mut app);
    press(&mut app, &[Back]);
    assert_eq!(app.view(), before, "going back chooses nothing");
    app.ask_for_bios(missing);
    assert_eq!(press(&mut app, &[Right, Right, Confirm]), None);
    assert_eq!(app.view(), before);
}

#[test]
fn the_settings_stay_open_below_the_folders() {
    let mut app = AppState::new(library());
    app.show_emulators();
    assert!(app.shows_emulator("pcsx2"));
    let before = app.view();
    app.ask_for_bios(question(BiosStage::Missing, None));
    assert!(!app.shows_emulator("pcsx2"), "it is asked already");
    press(&mut app, &[Confirm]);
    show_folder(&mut app);
    assert!(!app.view().menu.is_some());
    press(&mut app, &[Back]);
    assert_eq!(app.view(), before);
}

#[test]
fn consoles_are_named_together() {
    let mut app = AppState::new(library());
    let lacks = [
        Lack::new(System::Saturn, Some("Japan")),
        Lack::new(System::ThreeDo, None),
        Lack::new(System::SegaCd, None),
    ];
    for (count, expected) in [
        (1, "Saturn (Japan) needs its BIOS."),
        (2, "Saturn (Japan) and 3DO need their BIOS."),
        (3, "Saturn (Japan), 3DO and Sega CD need their BIOS."),
    ] {
        app.ask_for_bios(BiosQuestion {
            lacks: lacks[..count].into(),
            ..question(BiosStage::Missing, None)
        });
        assert_eq!(title(&app), expected);
    }
}
