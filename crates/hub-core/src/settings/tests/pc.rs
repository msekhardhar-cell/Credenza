use super::*;
use crate::pc::PcGame;

/// Does what `request` asks for.
fn follow(pages: &mut SettingsPages, request: Option<SettingsRequest>) {
    let Some(SettingsRequest::PcGames(pc_games)) = request else {
        panic!("{request:?}");
    };
    pages.set_preferences(Preferences {
        pc_games,
        ..pages.preferences.clone()
    });
}

fn choose(pages: &mut SettingsPages, file: &str) {
    pages.set_listing(Listing {
        path: "/games".into(),
        files: vec![file.into()],
        ..Listing::default()
    });
    let request = press(pages, &[Confirm]);
    follow(pages, request);
}

#[test]
fn a_program_is_added_set_up_and_removed() {
    let mut pages = pages(preferences());
    open(&mut pages, &["Games", "PC games"]);
    assert_eq!(labels(&pages), ["Add a PC game "]);
    let browse = press(&mut pages, &[Confirm]);
    assert_eq!(browse, Some(SettingsRequest::Browse(Files::Programs, None)));
    choose(&mut pages, "/games/ninja.sh");
    let rows = ["Program /games/ninja.sh", "Arguments Not set", "Remove "];
    assert_eq!(labels(&pages), rows);

    press(&mut pages, &[Down, Confirm]);
    let request = pages.submit("--lang \"vi\"");
    follow(&mut pages, request);
    assert_eq!(labels(&pages)[1], "Arguments --lang \"vi\"");
    press(&mut pages, &[Confirm]);
    assert_eq!(pages.typing().unwrap().text.0, "--lang \"vi\"");
    press(&mut pages, &[Back]);

    // It is started with the same after it moved.
    press(&mut pages, &[Up, Confirm]);
    choose(&mut pages, "/games/new");
    assert_eq!(labels(&pages), ["new /games/new", "Add a PC game "]);
    let expected = PcGame {
        program: "/games/new".into(),
        arguments: "--lang \"vi\"".into(),
    };
    assert_eq!(pages.preferences.pc_games, [expected]);

    // It is there once only.
    pages.focus(1);
    press(&mut pages, &[Confirm]);
    choose(&mut pages, "/games/new");
    assert_eq!(pages.preferences.pc_games.len(), 1);
    pages.focus(2);
    let request = press(&mut pages, &[Confirm]);
    follow(&mut pages, request);
    assert_eq!(labels(&pages), ["Add a PC game "]);
}

#[test]
fn only_consoles_have_buttons_to_assign() {
    let with = |consoles| {
        let mut pages = pages(Preferences {
            consoles,
            ..preferences()
        });
        open(&mut pages, &["Games"]);
        labels(&pages)
    };
    assert!(!with(vec![System::Pc]).contains(&"Controls ".into()));
    assert!(with(vec![System::Pc, System::Nes]).contains(&"Controls ".into()));
}
