use super::menu::{enter, menu_title};
use super::*;

fn said(title: Option<&str>, description: &str, cover: &str) -> Metadata {
    Metadata {
        title: title.map(String::from),
        description: Some(description.into()),
        cover: Some(cover.into()),
        ..Metadata::default()
    }
}

fn console(name: &str) -> Group {
    Group::System(name.into())
}

fn to_tab(app: &mut AppState, kind: ContentKind) {
    for _ in 0..8 {
        if app.tab_kind() == Some(kind) {
            return;
        }
        press(app, &[NextTab]);
    }
    panic!("there is no such tab");
}

/// The rows of the page of the menu that is open.
fn rows(app: &AppState) -> Vec<String> {
    let rows = app.view().settings.unwrap().rows.into_iter();
    rows.map(|row| format!("{}: {}", row.label, row.value))
        .collect()
}

#[test]
fn a_console_is_what_its_files_say_until_the_user_says_otherwise() {
    let snes = Metadata {
        year: Some(1990),
        publisher: Some("Nintendo".into()),
        ..said(Some("Famicom Super"), "Sixteen bits", "/snes.png")
    };
    let library = library().with_about([(console("SNES"), snes)].into());
    let mut app = AppState::new(Library::new());
    app.replace_library(library);
    let mut edits = Edits::default();
    to_tab(&mut app, ContentKind::Game);
    // In order by what they are called.
    assert_eq!(titles(&app), ["All Games", "Famicom Super", "NES"]);
    press(&mut app, &[Right]);
    let detail = app.view().detail.unwrap();
    assert_eq!(detail.description, "Sixteen bits");
    assert!(detail.facts.contains("1990") && detail.facts.contains("Nintendo"));
    assert_eq!(detail.cover, Some("/snes.png".into()));
    press(&mut app, &[Confirm]);
    assert_eq!(app.view().heading, "Games · Famicom Super");
    assert_eq!(app.view().entries.len(), 4, "its games are still of it");
    press(&mut app, &[Back, Menu]);
    assert_eq!(menu_title(&app), "Famicom Super");
    press(&mut app, &[Down, Confirm]);
    let found = [
        "Title: Famicom Super",
        "Year: 1990",
        "Publisher: Nintendo",
        "Description: Sixteen bits",
        "Cover: Found",
        "Background: ",
    ];
    assert_eq!(rows(&app), found);

    // The user has the last word, and can take it back.
    enter(&mut app, &mut edits, &[Confirm, Confirm], Some("Zuper"));
    enter(
        &mut app,
        &mut edits,
        &[Down, Confirm, Confirm],
        Some("1991"),
    );
    enter(
        &mut app,
        &mut edits,
        &[Down, Down, Confirm, Down, Confirm],
        None,
    );
    assert_eq!(rows(&app)[..2], ["Title: ✎ Zuper", "Year: ✎ 1991"]);
    assert_eq!(rows(&app)[3], "Description: ✎ ");
    press(&mut app, &[Up, Up, Up, Confirm]);
    assert_eq!(rows(&app).last().unwrap(), "As found: Famicom Super");
    press(&mut app, &[Menu]);
    assert_eq!(titles(&app), ["All Games", "NES", "Zuper"]);
    app.set_edits(Edits::default());
    assert_eq!(titles(&app), ["All Games", "Famicom Super", "NES"]);
}

#[test]
fn a_show_with_a_name_from_a_file_keeps_what_was_there_for_it() {
    let details = ItemDetails::Video {
        show: Some("Firefly".into()),
        season: Some(1),
        episode: Some(1),
    };
    let pilot = LibraryItem::new("Pilot", "/v/Pilot", None, details);
    let firefly = Group::Show("Firefly".into());
    let plain = Library::from_items(vec![pilot, movie("Akira")]);
    let mut app = AppState::new(plain.clone());
    let mut layout = Layout::default();
    layout.toggle_shelf(&firefly);
    app.set_layout(layout.clone());
    to_tab(&mut app, ContentKind::Video);
    press(&mut app, &[Right, Right, Confirm]);
    assert_eq!(app.view().heading, "Video · Firefly");

    // A scan finds the files while it is open.
    let movies = Metadata {
        year: Some(1999),
        ..said(Some("Phim"), "All of them", "/m.png")
    };
    let about = [
        (firefly, said(Some("Serenity"), "In space", "/s.png")),
        (Group::Movies, movies),
    ];
    app.replace_library(plain.with_about(about.into()));
    assert_eq!(app.view().heading, "Video · Serenity");
    assert_eq!(titles(&app), ["Pilot"]);
    press(&mut app, &[Back]);
    assert_eq!(titles(&app), ["All Video", "Phim", "Serenity"]);
    assert_eq!(focused_title(&app), "Serenity");
    assert_eq!(app.view().detail.unwrap().description, "In space");
    press(&mut app, &[Left]);
    let detail = app.view().detail.unwrap();
    assert_eq!(detail.description, "All of them");
    assert_eq!(detail.facts, "", "a year is only for consoles");
    app.set_layout(layout);
    let shelves = app.view().shelves.into_iter();
    let shelves: Vec<_> = shelves.map(|shelf| shelf.title).collect();
    assert!(shelves.contains(&"Serenity".into()), "{shelves:?}");
}

#[test]
fn an_artist_is_called_what_the_tracks_say() {
    let library = Library::from_items(vec![song("a", "Queen", None, 1)]);
    let queen = Group::Artist("Queen".into());
    let about = [(queen, said(Some("KWEEN"), "A band", "/q.png"))];
    let mut app = AppState::new(Library::new());
    app.replace_library(library.with_about(about.into()));
    to_tab(&mut app, ContentKind::Music);
    press(&mut app, &[Right]);
    let detail = app.view().detail.unwrap();
    assert_eq!((&*detail.title, &*detail.description), ("Queen", "A band"));
}

#[test]
fn a_service_is_credited_for_images_that_are_shown() {
    let credit_with = |cover: &str, background: Option<&str>| {
        let game = game("Zelda", "SNES").with(&Metadata {
            cover: Some("/zelda.png".into()),
            background: background.map(Into::into),
            credit: Some("Service".into()),
            ..Metadata::default()
        });
        let about = Metadata {
            cover: (!cover.is_empty()).then(|| cover.into()),
            description: Some("Sixteen bits".into()),
            ..Metadata::default()
        };
        let library = Library::from_items(vec![game]);
        let mut app = AppState::new(Library::new());
        app.replace_library(library.with_about([(console("SNES"), about)].into()));
        to_tab(&mut app, ContentKind::Game);
        press(&mut app, &[Right]);
        app.view().detail.unwrap().credit
    };
    assert_eq!(credit_with("", None), "Service");
    assert_eq!(credit_with("/snes.png", Some("/castle.png")), "Service");
    assert_eq!(credit_with("/snes.png", None), "");
}
