use super::*;

#[test]
fn a_search_lists_matches_from_every_type_and_returns() {
    use NavInput::Search;
    let named = |title: &str, system: &str| game(title, system);
    let mut app = AppState::new(Library::from_items(vec![
        named("Super Metroid", "SNES"),
        named("Metroid Prime", "GameCube"),
        named("Hypermetroidvania", "PC"),
        named("Pokémon", "Game Boy"),
        movie("Đất rừng"),
    ]));
    press(&mut app, &[Confirm, Right, Right]);
    let before = focused_title(&app);

    press(&mut app, &[Search]);
    let view = app.view();
    assert_eq!(
        (view.zone, view.empty),
        (Zone::Typing, Some(Empty::NoQuery))
    );
    assert_eq!(view.heading, "Search");
    for (text, expected) in [
        (
            "metroid",
            &["Metroid Prime", "Super Metroid", "Hypermetroidvania"][..],
        ),
        ("METROID sn", &["Super Metroid"]),
        ("pokemon", &["Pokémon"]),
        ("dat ru", &["Đất rừng"]),
        (" ", &[]),
        ("nothing", &[]),
    ] {
        app.edit_text(text);
        assert_eq!(titles(&app), expected, "for {text:?}");
    }
    // Without results there is no use in leaving the text.
    assert_eq!(app.submit_text("nothing"), None);
    assert_eq!(app.view().zone, Zone::Typing);
    app.submit_text("metroid");
    assert_eq!(app.view().zone, Zone::Grid);
    assert!(app.view().typing.is_none());

    // Filters narrow the results; another search text keeps them.
    press(&mut app, &[Filter, Right, Down, Right, Right, Back]);
    assert_eq!(app.view().heading, "Games · GameCube · “metroid”");
    assert_eq!(titles(&app), ["Metroid Prime"]);
    press(&mut app, &[Search]);
    assert_eq!(app.view().typing.unwrap().text.0, "metroid");
    press(&mut app, &[NavInput::Favorite]); // deletes, while typing
    assert_eq!(app.view().heading, "Games · GameCube · “metroi”");
    press(&mut app, &[Search, Back]);
    assert_eq!(app.view().heading, "Games");
    assert_eq!(focused_title(&app), before);

    // Finishing without text is going back, too.
    press(&mut app, &[Search, Search]);
    assert_eq!(
        (app.view().heading.as_str(), app.view().zone),
        ("Games", Zone::Grid)
    );
}

#[test]
fn a_search_can_start_anywhere_and_be_saved() {
    use NavInput::Search;
    let mut app = home();
    press(&mut app, &[PrevTab, Search]);
    app.submit_text("a1");
    assert!(app.view().settings.is_none());
    let save = [Filter, Down, Down, Down, Down, Down, Down, Confirm];
    press(&mut app, &save);
    let suggested = app.view().typing.unwrap().text.0;
    let Some(SettingsRequest::Collection(change)) = app.submit_text(&suggested) else {
        panic!("nothing is saved");
    };
    let query = Query::default().matching("a1");
    assert_eq!(
        change,
        CollectionChange::Save("Everything · “a1”".into(), query)
    );
    press(&mut app, &[Back]);
    assert!(app.view().settings.is_some());
    press(&mut app, &[Search, NextTab]);
    assert_eq!(app.view().zone, Zone::Typing, "tabs wait");
    press(&mut app, &[Back, NextTab]);
    assert_eq!(app.view().heading, "Home");
}
