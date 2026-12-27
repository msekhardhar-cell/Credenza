use super::*;

#[test]
fn artwork_and_facts_reach_the_view() {
    let metadata = Metadata {
        year: Some(1995),
        genre: Some("RPG".into()),
        description: Some("Time travel.".into()),
        cover: Some("/art/b.png".into()),
        ..Metadata::default()
    };
    let items = vec![game("A", "SNES"), game("B", "SNES").with(&metadata)];
    let mut app = AppState::new(Library::from_items(items));
    // A collection is represented by the first member with a cover.
    assert_eq!(app.view().entries[0].cover, metadata.cover);

    press(&mut app, &[Confirm, Right]);
    let view = app.view();
    assert_eq!(view.entries[0].cover, None);
    let detail = view.detail.unwrap();
    assert_eq!(detail.facts, "1995 · RPG");
    assert_eq!(detail.description, "Time travel.");
    assert_eq!(detail.backdrop, metadata.cover, "no background: the cover");
    assert!(!view.square_covers);
    press(&mut app, &[NextTab, NextTab]);
    assert!(app.view().square_covers);
}

#[test]
fn a_show_is_described_by_its_collection() {
    let episode = |title: &str, year| {
        let details = ItemDetails::Video {
            show: Some("S".into()),
            season: Some(1),
            episode: Some(1),
        };
        LibraryItem::new(title, format!("/v/{title}"), Some(year), details).with(&Metadata {
            genre: Some("Drama".into()),
            publisher: Some("HBO".into()),
            description: (title == "a").then(|| "This episode.".into()),
            series_description: Some("The show.".into()),
            rating: Rating::new(7.0, 10.0, None, None),
            series_rating: Rating::new(9.0, 10.0, None, None),
            credit: Some("Service".into()),
            ..Metadata::default()
        })
    };
    let items = vec![episode("a", 2008), episode("b", 2010)];
    let mut app = AppState::new(Library::from_items(items));
    press(&mut app, &[NextTab]);
    let all = app.view().detail.unwrap();
    assert_eq!((all.facts.as_str(), all.description.as_str()), ("", ""));

    press(&mut app, &[Right]);
    let show = app.view().detail.unwrap();
    assert_eq!(show.facts, "★ 9.0/10\n2008–2010 · Drama\nHBO");
    assert_eq!(show.description, "The show.");
    assert_eq!(show.credit, "Service");

    press(&mut app, &[Confirm]);
    let first = app.view().detail.unwrap();
    assert_eq!(first.description, "This episode.");
    assert!(first.facts.starts_with("★ 7.0/10\n"));
    press(&mut app, &[Right]);
    assert_eq!(app.view().detail.unwrap().description, "The show.");
}

#[test]
fn the_language_changes_everywhere_at_once() {
    let mut app = home();
    let speak = |app: &mut AppState, language| {
        app.set_preferences(Preferences {
            language,
            ..Preferences::default()
        });
    };
    press(&mut app, &[Down]);
    let before = app.view();
    speak(&mut app, Language::Bracketed);
    let view = app.view();
    assert_eq!(view.tabs[0].title, "[Home]");
    assert_eq!(view.language, Language::Bracketed);
    assert_eq!(view.focused_shelf, before.focused_shelf);
    assert_ne!(view.shelves, before.shelves, "cards say how much they have");
    press(&mut app, &[NextTab]);
    assert_eq!(app.view().entries[0].title, "[All Games]");
    speak(&mut app, Language::English);
    assert_eq!(app.view().entries[0].title, "All Games");
}

#[test]
fn facts_are_laid_out_without_repetition() {
    let some = |text: &str| Some(text.to_string());
    let texts = Language::English.texts();
    assert_eq!(
        facts(
            Rating::new(4.5, 5.0, Some(20), Some("RAWG")),
            [some("1995"), some("RPG")],
            [some("Square"), some("Square")],
            Some(1),
            texts
        ),
        "★ 9.0/10 · 20 ratings · RAWG\n1995 · RPG\nSquare\n1 player"
    );
    assert_eq!(
        facts(None, [None, None], [None, some("Sega")], Some(4), texts),
        "Sega\n1–4 players"
    );
    assert_eq!(facts(None, [None, None], [None, None], None, texts), "");
}
