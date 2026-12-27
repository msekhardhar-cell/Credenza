use super::menu::{carry_out, choose, menu_rows};
use super::*;
use crate::collections::{Contents, Own, Playlist};
use crate::edits::{Edit, Field};
use crate::layout::{Places, Which};

/// Makes a collection of what the menu is about.
fn collect(app: &mut AppState, name: &str) {
    choose(app, "Add to collection");
    choose(app, "New collection");
    let request = app.submit_text(name).expect("a collection is made");
    carry_out(app, Some(Effect::Settings(request)));
}

/// The cards, each with the line below its title.
fn cards(app: &AppState) -> Vec<String> {
    let entries = app.view().entries;
    let entries = entries.iter();
    let cards = entries.map(|card| format!("{} {}", card.title, card.subtitle));
    cards.collect()
}

fn shelves(app: &AppState) -> Vec<String> {
    let shelves = app.view().shelves.into_iter().map(|shelf| {
        let titles = shelf.entries.iter().map(|card| card.title.clone());
        format!("{}: {}", shelf.title, titles.collect::<Vec<_>>().join(", "))
    });
    shelves.collect()
}

pub(super) fn own(name: &str) -> Group {
    Group::Own(name.into())
}

fn picked(name: &str, members: Vec<Member>) -> Own {
    Own {
        name: name.into(),
        contents: Contents::Picked(members),
    }
}

fn songs() -> [LibraryItem; 3] {
    [
        song("a", "Q", Some("One"), 1),
        song("b", "Q", Some("One"), 2),
        song("c", "Z", Some("Two"), 1),
    ]
}

#[test]
fn playlists_are_made_and_changed_in_menus() {
    let songs = songs();
    let mut app = AppState::new(Library::from_items(songs.to_vec()));
    // The artist Z, and then the album One, of which nothing is in it yet.
    press(&mut app, &[NextTab, NextTab, Right, Right, Menu]);
    choose(&mut app, "Add to collection");
    assert_eq!(menu_rows(&app), ["New collection"]);
    choose(&mut app, "New collection");
    let request = app.submit_text(" Mix ").unwrap();
    carry_out(&mut app, Some(Effect::Settings(request)));
    assert_eq!(menu_rows(&app), ["New collection", "Mix Added"]);
    press(&mut app, &[Back, Back]);
    let all = ["All Music", "Mix", "Q", "Z", "One — Q", "Two — Z"];
    assert_eq!(titles(&app), all, "before what was found");
    press(&mut app, &[Right, Menu]);
    choose(&mut app, "Add to collection");
    choose(&mut app, "Mix");
    assert_eq!(menu_rows(&app), ["New collection", "Mix Added"]);
    press(&mut app, &[Back, Back]);
    press(&mut app, &[Left, Left, Left, Confirm]);
    assert_eq!(cards(&app), ["Z 1 item", "One — Q 2 items"]);
    press(&mut app, &[Back]);

    // They are played in this order, and can be put into another.
    let badge = app.view().entries[1].badge;
    assert_eq!(badge, "Playlist", "all of it is music");
    let track = |app: &AppState| {
        let target = Target::Groups(vec![own("Mix")]);
        let tracks = app.tracks_of(&target).into_iter();
        tracks.map(|track| track.title.clone()).collect::<String>()
    };
    assert_eq!(track(&app), "cab");
    press(&mut app, &[Menu]);
    let expected = [
        "Play",
        "Play next",
        "Add to queue",
        "Contents",
        "Details",
        "Favorite Off",
        "Add to collection",
        "Show in tab On",
        "On Home Off",
        "Delete collection",
    ];
    assert_eq!(menu_rows(&app), expected);
    choose(&mut app, "Contents");
    assert_eq!(menu_rows(&app), ["Z", "One — Q"]);
    let effect = press(&mut app, &[Right]);
    carry_out(&mut app, effect);
    assert_eq!(menu_rows(&app), ["One — Q", "Z"]);
    assert_eq!(app.view().settings.unwrap().focused, 1, "it stays on Z");
    assert_eq!(track(&app), "abc");

    // An album opened from it goes on with the rest of it.
    press(&mut app, &[Back, Back, Confirm, Left, Confirm]);
    assert_eq!(titles(&app), ["a", "b"]);
    let (tracks, place) = app.tracks_around(songs[1].id);
    let titles_of: Vec<_> = tracks.iter().map(|track| &*track.title).collect();
    assert_eq!((titles_of, place), (vec!["a", "b", "c"], 1));
    press(&mut app, &[Back]);

    // One is taken out, and its menu goes on without that row.
    press(&mut app, &[Right, Menu]);
    choose(&mut app, "Remove from collection");
    assert!(!menu_rows(&app).iter().any(|row| row.starts_with("Remove")));
    press(&mut app, &[Back]);
    assert_eq!(titles(&app), ["One — Q"]);

    // It is kept through a scan, with files that are gone for a while.
    app.replace_library(Library::from_items(vec![songs[2].clone()]));
    assert!(titles(&app).is_empty());
    app.replace_library(Library::from_items(songs.to_vec()));
    assert_eq!(cards(&app), ["One — Q 2 items"]);

    press(&mut app, &[Back]);
    assert_eq!(focused_title(&app), "Z", "the other was gone for a while");
    press(&mut app, &[Left, Left, Menu]);
    choose(&mut app, "Delete collection");
    assert_eq!(menu_rows(&app), ["Keep it", "Delete collection"]);
    choose(&mut app, "Keep it");
    choose(&mut app, "Delete collection");
    choose(&mut app, "Delete collection");
    assert!(!app.view().menu.is_some());
    assert_eq!(titles(&app)[1], "Q");
    assert_eq!(*app.own(), Collections::default());
}

#[test]
fn names_are_kept_apart() {
    let songs = songs();
    let [a, b, _] = songs.each_ref();
    let file = Playlist {
        name: "Mix".into(),
        file: "/m/Mix.m3u".into(),
        tracks: vec![b.kept(), a.kept()],
    };
    let library = Library::from_items(songs.to_vec()).with_playlists(vec![file]);
    let mut app = AppState::new(library);
    app.set_own(Collections::new(vec![
        picked("Mix", vec![Member::Item(a.kept())]),
        picked("New", vec![Member::Item(b.kept())]),
    ]));
    press(&mut app, &[NextTab, NextTab]);
    let shown = cards(&app);
    assert_eq!(shown[1..4], ["Mix 1 item", "New 1 item", "Mix 2 items"]);
    // The one in a file is listened to, but not changed.
    press(&mut app, &[Right, Right, Right, Menu]);
    let rows = menu_rows(&app);
    assert!(!rows.iter().any(|row| row.starts_with("Contents")));
    assert!(!rows.iter().any(|row| row.starts_with("Delete")));
    press(&mut app, &[Back, Confirm]);
    assert_eq!(titles(&app), ["b", "a"]);
    press(&mut app, &[Menu]);
    assert!(!menu_rows(&app).iter().any(|row| row.starts_with("Remove")));
    press(&mut app, &[Back, Back]);

    // The name it was made with stays taken, and one that shows leads to what has it.
    let mut edits = Edits::default();
    let target = Target::Groups(vec![own("Mix")]);
    edits.set(&target, Field::Title, Some(Edit::Text("Old".into())));
    app.set_edits(edits);
    app.open_query(Query::kind(Some(ContentKind::Music)));
    press(&mut app, &[Right, Menu]);
    collect(&mut app, "Mix");
    choose(&mut app, "New collection");
    let request = app.submit_text("Old").unwrap();
    let add = CollectionChange::Add("Mix".into(), Target::Item(b.id));
    assert_eq!(request, SettingsRequest::Collection(add));
    let names = app.own().as_slice().iter().map(|own| own.name.as_str());
    assert_eq!(names.collect::<Vec<_>>(), ["Mix", "New", "Mix (2)"]);

    // Nor can one be given the name of another.
    press(&mut app, &[Back, Back, Back, Left, Left, Menu]);
    assert_eq!(app.view().menu.unwrap().title, "New");
    choose(&mut app, "Details");
    choose(&mut app, "Title");
    choose(&mut app, "Change");
    assert_eq!(app.submit_text("Old"), None);
    let note = app.view().settings.unwrap().note;
    assert_eq!(note, "Another collection has this name.");
    assert!(app.submit_text("Other").is_some());
}

/// The library of [`mixed`], with everything called `A` in "Alpha", which is in "Outer" as well.
fn nested() -> AppState {
    let library = mixed();
    let item = |title: &str| {
        let mut items = library.items().iter();
        Member::Item(items.find(|item| item.title == title).unwrap().kept())
    };
    let console = Member::Collection(Group::System("A".into()));
    let album = Member::Collection(Group::Album {
        artist: Some("Q".into()),
        album: "L".into(),
    });
    let mut app = AppState::new(library.clone());
    app.set_own(Collections::new(vec![
        picked("Outer", vec![Member::Collection(own("Alpha")), item("b1")]),
        picked("Alpha", vec![item("m"), console, album, item("a2")]),
    ]));
    app
}

#[test]
fn a_collection_can_have_anything_in_it() {
    let mut app = nested();
    // On a tab there is what is of its type, at every level.
    let tab = ["All Games 3 items", "Alpha 2 items", "Outer 3 items"];
    assert_eq!(cards(&app)[..3], tab);
    press(&mut app, &[Right, Right, Confirm]);
    assert_eq!(app.view().heading, "Games · Outer");
    assert_eq!(cards(&app), ["Alpha 2 items", "b1 B"]);
    press(&mut app, &[Confirm]);
    assert_eq!(cards(&app), ["A 2 items", "a2 A"]);
    press(&mut app, &[Confirm]);
    assert_eq!(titles(&app), ["a1", "a2"]);
    assert_eq!(cues(&mut app, &[Back]), [Some(Cue::Back)]);
    press(&mut app, &[Back, Back]);
    assert_eq!(focused_title(&app), "Outer");
    press(&mut app, &[NextTab]);
    assert_eq!(
        titles(&app),
        ["All Video", "Alpha", "Outer", "Movies"],
        "a movie is in it"
    );

    // As a whole, each item counts once.
    app.open_query(Query::group(own("Outer")));
    assert_eq!(cards(&app), ["Alpha 4 items", "b1 B"]);
    assert_eq!(app.view().entries[0].badge, "Collection");
    press(&mut app, &[Confirm]);
    let all = ["m ", "A 2 items", "L — Q 1 item", "a2 A"];
    assert_eq!(cards(&app), all);
    let items = Query::group(own("Outer")).run(app.library());
    let items = items.iter().map(|item| item.title.as_str());
    assert_eq!(items.collect::<Vec<_>>(), ["m", "a1", "a2", "t", "b1"]);

    // It is in the order it was put in, or in another.
    app.open_query(Query::group(own("Alpha")).sorted(Sort::TitleDesc));
    assert_eq!(titles(&app), ["m", "L — Q", "a2", "A"]);
    press(&mut app, &[NavInput::NextSection]);
    assert_eq!(app.view().jump.unwrap().label, "L");
}

#[test]
fn a_collection_is_not_offered_to_what_is_in_it() {
    let mut app = nested();
    press(&mut app, &[Right, Right, Menu]);
    assert_eq!(app.view().menu.unwrap().title, "Outer");
    choose(&mut app, "Add to collection");
    assert_eq!(menu_rows(&app), ["New collection"], "it has the other");
    press(&mut app, &[Back, Back, Left, Menu]);
    choose(&mut app, "Add to collection");
    assert_eq!(menu_rows(&app), ["New collection", "Outer Added"]);

    // Deleting one leaves what was in it, and the others without it.
    press(&mut app, &[Back]);
    choose(&mut app, "Delete collection");
    choose(&mut app, "Delete collection");
    let left = ["All Games 3 items", "Outer 1 item", "A 2 items", "B 1 item"];
    assert_eq!(cards(&app), left);
}

#[test]
fn cards_are_where_the_user_wants_them() {
    let mut app = nested();
    let layout = Layout::standard();
    carry_out(
        &mut app,
        Some(Effect::Settings(SettingsRequest::Layout(layout))),
    );
    app.switch_tab(0);
    assert_eq!(shelves(&app), ["Consoles: A, B", "Albums: L — Q"]);
    press(&mut app, &[NextTab, Right, Menu]);
    let step = |app: &mut AppState, row: &str, expected: &str| {
        choose(app, row);
        let rows = menu_rows(app);
        assert!(rows.iter().any(|row| row == expected), "{rows:?}");
    };
    step(&mut app, "On Home", "On Home Card");
    // As it says, left and right do it, too.
    for (way, expected) in [
        (Right, "Own shelf"),
        (Left, "Card"),
        (Left, "Off"),
        (Right, "Card"),
    ] {
        let effect = press(&mut app, &[way]);
        carry_out(&mut app, effect);
        let rows = menu_rows(&app);
        assert!(rows.contains(&format!("On Home {expected}")), "{rows:?}");
    }
    let has = |app: &mut AppState, shelf: &str| {
        press(app, &[PrevTab]);
        assert_eq!(shelves(app).last().unwrap(), shelf);
        press(app, &[NextTab]);
    };
    has(&mut app, "Collections: Alpha");
    press(&mut app, &[Menu]);
    step(&mut app, "On Home", "On Home Own shelf");
    has(&mut app, "Alpha: m, A, L — Q, a2");

    // Without a card, what is in it is still there.
    press(&mut app, &[Menu]);
    assert!(app.view().menu.unwrap().of_card);
    step(&mut app, "Show in tab", "Show in tab Off");
    assert!(
        !app.view().menu.unwrap().of_card,
        "the focused card is another"
    );
    step(&mut app, "Show in tab", "Show in tab On");
    assert!(app.view().menu.unwrap().of_card, "it has focus again");
    step(&mut app, "Show in tab", "Show in tab Off");
    step(&mut app, "On Home", "On Home Off");
    press(&mut app, &[Back]);
    assert_eq!(titles(&app), ["All Games", "Outer", "A", "B"]);
    press(&mut app, &[Confirm]);
    assert_eq!(titles(&app), ["Alpha", "b1"], "it is in this one");
    // A console, and everything.
    press(&mut app, &[Back, Right, Menu]);
    step(&mut app, "Show in tab", "Show in tab Off");
    step(&mut app, "On Home", "On Home Own shelf");
    step(&mut app, "On Home", "On Home Off");
    press(&mut app, &[Back, Left, Left, Menu]);
    assert_eq!(menu_rows(&app), ["Show in tab On"]);
    step(&mut app, "Show in tab", "Show in tab Off");
    press(&mut app, &[Back]);
    assert_eq!(titles(&app), ["Outer", "B"]);
    app.handle_input(NavInput::Search);
    app.edit_text("a1");
    assert_eq!(titles(&app), ["a1"]);
    press(&mut app, &[Back, PrevTab]);
    assert_eq!(shelves(&app), ["Consoles: B", "Albums: L — Q"]);

    // The settings have them all, to show them again.
    press(&mut app, &[PrevTab, Down, Down, Down, Confirm]);
    choose(&mut app, "Hidden collections");
    let hidden = ["A Show", "All Games Show", "Alpha Show"];
    assert_eq!(menu_rows(&app), hidden);
    for _ in hidden {
        let effect = press(&mut app, &[Confirm]);
        carry_out(&mut app, effect);
    }
    assert_eq!(app.view().settings.unwrap().page, "Library");
    press(&mut app, &[NextTab, NextTab]);
    assert_eq!(titles(&app), ["All Games", "Alpha", "Outer", "A", "B"]);
}

#[test]
fn a_filter_is_a_collection() {
    let mut app = AppState::new(library());
    let save = [Filter, Down, Right, Down, Down, Down, Down, Confirm];
    press(&mut app, &save);
    let request = app.submit_text("Games · NES").unwrap();
    carry_out(&mut app, Some(Effect::Settings(request)));
    press(&mut app, &[Back]);
    let tab = [
        "All Games 5 items",
        "Games · NES 1 item",
        "NES 1 item",
        "SNES 4 items",
    ];
    assert_eq!(cards(&app), tab);
    press(&mut app, &[Right, Confirm]);
    assert_eq!(titles(&app), ["E"]);
    // It follows the library, and is still there when nothing is found.
    app.replace_library(Library::from_items(vec![game("A", "SNES")]));
    assert!(titles(&app).is_empty());
    press(&mut app, &[Back]);
    let tab = ["All Games 1 item", "Games · NES 0 items", "SNES 1 item"];
    assert_eq!(cards(&app), tab);
    press(&mut app, &[Menu]);
    let rows = menu_rows(&app);
    assert!(!rows.iter().any(|row| row.starts_with("Contents")));
    choose(&mut app, "Delete collection");
    choose(&mut app, "Delete collection");
    assert_eq!(titles(&app), ["All Games", "SNES"]);
}

/// Run by hand, with optimization: how long the user waits in a large library.
#[test]
#[ignore = "measures"]
fn measure_a_large_library() {
    let genres = [
        "Sci-Fi, Drama",
        "Comedy",
        "RPG",
        "Action/Adventure",
        "Rock",
        "Jazz",
    ];
    let items = (0..20_000_u32).map(|n| {
        let mut item = match n % 4 {
            0 => game(&format!("g{n}"), &format!("Console {}", n % 20)),
            1 => LibraryItem::new(
                format!("e{n}"),
                format!("/v/{n}"),
                None,
                ItemDetails::Video {
                    show: Some(format!("Show {}", n % 500)),
                    season: Some(1),
                    episode: Some(n),
                },
            ),
            _ => song(
                &format!("s{n}"),
                &format!("Artist {}", n % 700),
                Some(&format!("Album {}", n % 1400)),
                n,
            ),
        };
        item.metadata.genre = Some(genres[n as usize % 6].into());
        item.metadata.year = Some(1970 + n % 55);
        item
    });
    let mut app = AppState::new(Library::from_items(items.collect()));
    let time = |what: &str, run: &mut dyn FnMut()| {
        let mut times: Vec<_> = (0..9)
            .map(|_| {
                let start = std::time::Instant::now();
                run();
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{what}: {:.1} ms, at most {:.1}", times[4], times[8]);
    };
    for filters in [0, 30] {
        let own = (0..filters).map(|n| {
            let conditions = crate::Conditions {
                genre: crate::Genre::new(["Sci-fi", "Comedy", "RPG"][n % 3]),
                decade: Some(1970 + 10 * (n as u32 % 5)),
                ..crate::Conditions::default()
            };
            let kind = [None, Some(ContentKind::Music), Some(ContentKind::Video)][n % 3];
            Own {
                name: format!("Filter {n}"),
                contents: Contents::Filter(
                    Query::kind(kind).having(conditions).in_works(n % 2 == 0),
                ),
            }
        });
        app.set_own(Collections::new(own.collect()));
        app.set_layout(Layout::standard());
        println!("{filters} filters");
        press(&mut app, &[NextTab, NextTab, NextTab, Right, Right]);
        time("mark", &mut || {
            assert_eq!(press(&mut app, &[Favorite]), Some(Effect::SaveFavorites));
        });
        time("open and close", &mut || {
            press(&mut app, &[Confirm, Back]);
        });
        time("filter panel and a step", &mut || {
            press(&mut app, &[Filter, Down, Down, Right]);
            app.view();
            press(&mut app, &[Back, Back]);
        });
        time("change tabs", &mut || {
            press(&mut app, &[NextTab, PrevTab]);
        });
        time("move", &mut || {
            press(&mut app, &[Right, Left]);
        });
        if filters > 0 {
            let marked = Own {
                name: "Marked".into(),
                contents: Contents::Filter(Query::kind(None).only_favorites(true)),
            };
            let own = app.layers.own.as_slice().iter().cloned();
            app.set_own(Collections::new(own.chain([marked]).collect()));
            press(&mut app, &[Right, Right]);
            time("mark with a filter by favorites", &mut || {
                assert_eq!(press(&mut app, &[Favorite]), Some(Effect::SaveFavorites));
            });
        }
        let library = app.layers.scanned.clone();
        time("a finished scan", &mut || {
            app.replace_library(library.clone())
        });
    }
}

#[test]
fn home_begins_at_the_top_once_there_is_a_library() {
    let mut app = AppState::new(Library::new());
    let mut layout = Layout::standard();
    let places = Places {
        tab: true,
        home: true,
    };
    layout.set_places(Which::One(own("Weekend")), places);
    app.set_layout(layout);
    app.set_own(Collections::new(vec![picked("Weekend", Vec::new())]));
    assert_eq!(shelves(&app), ["Collections: Weekend"]);
    app.replace_library(library());
    assert_eq!(shelves(&app).len(), 2, "consoles are above it");
    assert_eq!(focused_title(&app), "NES");
}
