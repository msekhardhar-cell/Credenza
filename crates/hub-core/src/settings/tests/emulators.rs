use super::*;
use crate::emulator::{RETROARCH, Upkeep};
use crate::player::Graphics;

/// Does what `inputs` ask for last.
fn carry_out(pages: &mut SettingsPages, inputs: &[NavInput]) {
    let request = press(pages, inputs);
    follow(pages, request);
}

/// What the adapter does for `request`.
fn follow(pages: &mut SettingsPages, request: Option<SettingsRequest>) {
    let mut preferences = pages.preferences.clone();
    match request {
        Some(SettingsRequest::Game(scope, settings)) => {
            preferences.players.set_games(scope, settings);
        }
        Some(SettingsRequest::Emulator(emulator)) => {
            let emulators = &mut preferences.emulators;
            emulators.retain(|other| other.id != emulator.id);
            emulators.push(emulator);
        }
        Some(SettingsRequest::RemoveEmulator { id, .. }) => {
            preferences.emulators.retain(|emulator| emulator.id != id);
            preferences.players.forget_emulator(&id);
        }
        other => panic!("{other:?}"),
    }
    pages.set_preferences(preferences);
}

/// The page of emulators after adding the one at `/opt/xemu.AppImage`.
fn with_xemu() -> SettingsPages {
    let mut pages = pages(Preferences {
        consoles: vec![System::Xbox],
        ..preferences()
    });
    pages.show_emulators();
    assert_eq!(labels(&pages), ["RetroArch Built in", "Add an emulator "]);
    let browse = press(&mut pages, &[Down, Confirm]);
    assert_eq!(browse, Some(SettingsRequest::Browse(Files::Programs, None)));
    pages.set_listing(Listing {
        path: "/opt".into(),
        files: vec!["/opt/xemu.AppImage".into()],
        ..Listing::default()
    });
    carry_out(&mut pages, &[Confirm]);
    pages
}

fn plays(pages: &SettingsPages, system: System) -> Option<String> {
    let scope = Scope::Group(Group::System(system.label().into()));
    pages.preferences.players.games(&scope).emulator
}

#[test]
fn an_emulator_is_added_and_set_up() {
    let mut pages = with_xemu();
    assert_eq!(pages.view().page, "Emulator(\"1\")");
    assert_eq!(
        labels(&pages),
        [
            "Consoles Not set",
            "Open ",
            "Name xemu",
            "Program /opt/xemu.AppImage",
            "Arguments \"{game}\"",
            "Script before the start Not set",
            "Script after the start Not set",
            "Script after the end Not set",
            "Remove ",
        ]
    );
    let open = press(&mut pages, &[Down, Confirm]);
    assert_eq!(open, Some(SettingsRequest::OpenEmulator("1".into())));

    // What is there is gone on with.
    press(&mut pages, &[Down, Down, Down, Confirm]);
    assert_eq!(pages.typing().unwrap().text.0, "\"{game}\"");
    let request = pages.submit("-dvd_path {game}");
    follow(&mut pages, request);
    assert_eq!(labels(&pages)[4], "Arguments -dvd_path {game}");
    press(&mut pages, &[Down, Confirm]);
    let request = pages.submit("mount /games");
    follow(&mut pages, request);
    let scripts = &pages.preferences.emulators[0].scripts;
    assert_eq!(scripts.before.as_deref(), Some("mount /games"));
    press(&mut pages, &[Confirm]);
    let request = pages.submit(" ");
    follow(&mut pages, request);
    assert_eq!(labels(&pages)[5], "Script before the start Not set");

    // It cannot be without a name.
    press(&mut pages, &[Up, Up, Up, Confirm]);
    assert_eq!(pages.submit(""), None);
    assert_eq!(labels(&pages)[2], "Name xemu");

    press(&mut pages, &[Down, Confirm]);
    pages.set_listing(Listing {
        files: vec!["/new/xemu".into()],
        ..Listing::default()
    });
    carry_out(&mut pages, &[Confirm]);
    assert_eq!(labels(&pages)[3], "Program /new/xemu");
    assert_eq!(pages.preferences.emulators.len(), 1);
}

#[test]
fn a_console_is_played_by_one_emulator() {
    let mut pages = with_xemu();
    press(&mut pages, &[Confirm]);
    let consoles = labels(&pages);
    assert_eq!(consoles.len(), System::ALL.len());
    assert_eq!(consoles[0], "Xbox Off", "it has games");
    carry_out(&mut pages, &[Confirm]);
    assert_eq!(labels(&pages)[0], "Xbox On");
    assert_eq!(plays(&pages, System::Xbox).as_deref(), Some("1"));
    press(&mut pages, &[Back]);
    assert_eq!(labels(&pages)[0], "Consoles Xbox");

    // A second one takes it from the first.
    press(&mut pages, &[Back, Down, Down, Confirm]);
    pages.set_listing(Listing {
        files: vec!["/opt/other".into()],
        ..Listing::default()
    });
    carry_out(&mut pages, &[Confirm]);
    press(&mut pages, &[Confirm]);
    assert_eq!(labels(&pages)[0], "Xbox Off");
    carry_out(&mut pages, &[Right]);
    assert_eq!(plays(&pages, System::Xbox).as_deref(), Some("2"));

    // What is removed plays nothing, and its page is gone.
    press(&mut pages, &[Back]);
    press(&mut pages, &[Down; 8]);
    carry_out(&mut pages, &[Confirm]);
    assert_eq!(pages.view().page, "Emulators");
    assert_eq!(plays(&pages, System::Xbox), None);
    assert_eq!(
        labels(&pages),
        ["RetroArch Built in", "xemu ", "Add an emulator "]
    );
}

#[test]
fn a_popular_emulator_is_installed_and_removed() {
    let offer = |progress| Offer {
        id: "xemu".into(),
        name: "xemu".into(),
        systems: vec![System::Xbox],
        graphics: Graphics::PLAIN,
        upkeep: Upkeep {
            lacks_bios: true,
            progress,
        },
    };
    let install = Some(SettingsRequest::UpdateEmulator("xemu".into()));
    let mut preferences = Preferences {
        offers: vec![offer(None)],
        ..preferences()
    };
    let mut pages = pages(preferences.clone());
    pages.show_emulators();
    assert_eq!(
        labels(&pages)[1..],
        ["xemu Not installed", "Add an emulator "]
    );
    assert_eq!(press(&mut pages, &[Down, Confirm]), install);

    preferences.offers = vec![offer(Some(42))];
    pages.set_preferences(preferences.clone());
    assert_eq!(labels(&pages)[1], "xemu 42%");
    let again = press(&mut pages, &[Confirm]);
    assert_eq!(again, Some(SettingsRequest::Refresh), "it goes on");

    preferences.offers = vec![offer(None)];
    preferences.emulators = vec![Emulator {
        id: "xemu".into(),
        version: Some("0.8".into()),
        ..Emulator::new("/x/AppRun".as_ref(), &[])
    }];
    pages.set_preferences(preferences);
    assert_eq!(labels(&pages).len(), 3, "it is there once");
    press(&mut pages, &[Confirm]);
    assert_eq!(
        labels(&pages),
        [
            "Plays Xbox Off",
            "Open ",
            "Update BIOS missing",
            "Arguments \"{game}\"",
            "Script before the start Not set",
            "Script after the start Not set",
            "Script after the end Not set",
            "Remove ",
        ]
    );
    carry_out(&mut pages, &[Confirm]);
    assert_eq!(plays(&pages, System::Xbox).as_deref(), Some("xemu"));
    assert_eq!(press(&mut pages, &[Down, Down, Confirm]), install);
    press(&mut pages, &[Down; 5]);
    press(&mut pages, &[Confirm]);
    let remove = |with_saves| {
        let id = "xemu".into();
        Some(SettingsRequest::RemoveEmulator { id, with_saves })
    };
    assert_eq!(press(&mut pages, &[Confirm]), remove(false));
    assert_eq!(press(&mut pages, &[Down, Confirm]), remove(true));
    carry_out(&mut pages, &[Confirm]);
    assert_eq!(pages.view().page, "Emulators");
    assert_eq!(labels(&pages)[1], "xemu Not installed");
}

#[test]
fn focus_stays_on_what_was_installed_or_removed() {
    let offers = ["a", "b", "c"].map(|id| Offer {
        id: id.into(),
        name: id.into(),
        systems: Vec::new(),
        graphics: Graphics::PLAIN,
        upkeep: Upkeep::default(),
    });
    let without = Preferences {
        offers: offers.into(),
        ..preferences()
    };
    let with = Preferences {
        emulators: vec![Emulator {
            id: "c".into(),
            name: "c".into(),
            version: Some("1".into()),
            ..Emulator::new("/c".as_ref(), &[])
        }],
        ..without.clone()
    };
    let mut pages = pages(without.clone());
    pages.show_emulators();
    press(&mut pages, &[Down, Down, Down]);
    pages.set_preferences(with);
    assert_eq!(labels(&pages)[pages.focused()], "c ");
    // It is removed on a page above this one.
    press(&mut pages, &[Confirm]);
    pages.set_preferences(without);
    assert_eq!(pages.view().page, "Emulators");
    assert_eq!(labels(&pages)[pages.focused()], "c Not installed");
}

#[test]
fn a_name_is_not_an_id() {
    assert_eq!(pages(preferences()).emulator_name(RETROARCH), "RetroArch");
}

#[test]
fn one_row_says_and_does_what_an_emulator_lacks() {
    let mut pages = pages(preferences());
    pages.show_emulators();
    press(&mut pages, &[Confirm]);
    let update = Some(SettingsRequest::UpdateEmulator(RETROARCH.into()));
    for (lacks_bios, progress, shown, does) in [
        (false, None, "Update ", update.clone()),
        (true, None, "Update BIOS missing", update),
        (true, Some(45), "Update 45%", Some(SettingsRequest::Refresh)),
    ] {
        pages.set_preferences(Preferences {
            retroarch: Upkeep {
                lacks_bios,
                progress,
            },
            ..preferences()
        });
        assert_eq!(labels(&pages).last().unwrap(), shown);
        press(&mut pages, &[Down; 20]);
        assert_eq!(press(&mut pages, &[Confirm]), does);
    }
}
