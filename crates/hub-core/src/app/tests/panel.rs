use super::collections::own;
use super::menu::{carry_out, menu_rows};
use super::*;
use crate::collections::Contents;
use crate::conditions::{Conditions, Status};
use crate::genres::Genre;

#[test]
fn the_filter_panel_arranges_one_collection() {
    let mut app = AppState::new(library());
    // As the adapter does.
    let step = |app: &mut AppState, input| {
        let Some(Effect::Settings(SettingsRequest::Layout(layout))) = app.handle_input(input)
        else {
            panic!("no layout asked for");
        };
        app.rearrange(layout);
    };
    // The second collection is one console, the first all games.
    press(&mut app, &[Right, Confirm, Filter, Down, Down, Down, Down]);
    step(&mut app, Right);
    assert_eq!(app.view().view_type, ViewType::List);
    assert_eq!(app.view().zone, Zone::Panel);
    assert_eq!(app.view().panel.unwrap().rows[ROW_LAYOUT].value, "List");
    press(&mut app, &[Back, Back, Right, Confirm]);
    assert_eq!(app.view().view_type, ViewType::Grid, "another console");
    press(&mut app, &[Back, Left, Left, Confirm]);
    assert_eq!(app.view().view_type, ViewType::Grid, "all games");
    press(&mut app, &[Filter, Down, Down, Down, Down]);
    step(&mut app, Left);
    assert_eq!(app.layout.everything, Some(ViewType::Carousel));
    assert_eq!(app.layout.collections.len(), 1);
}

#[test]
fn the_filter_panel_edits_the_open_list() {
    let mut app = AppState::new(library());
    press(&mut app, &[Filter]);
    assert_eq!(app.view().panel.unwrap().rows[0].value, "Games");
    press(&mut app, &[Down, Right]);
    assert_eq!(app.view().heading, "Games · NES");
    assert_eq!(titles(&app), ["E"]);
    press(&mut app, &[Left, Left]); // wraps from Any to the last group
    assert_eq!(app.view().heading, "Games · SNES");
    press(&mut app, &[Down, Down, Right, Right]);
    assert_eq!(titles(&app), ["D", "C", "B", "A"]);

    // Changing the type drops a group that no longer applies.
    press(&mut app, &[Up, Up, Up, Right]);
    assert_eq!(app.view().heading, "Video · Z–A");

    press(&mut app, &[Back]);
    assert!(app.view().panel.is_none());
    assert_eq!(titles(&app), ["Akira"], "closing keeps the result");
}

#[test]
fn the_themes_view_type_yields_to_the_users() {
    use NavInput::Search;

    let mut app = AppState::new(mixed());
    let types = |app: &mut AppState, layout: &Layout| {
        app.set_layout(layout.clone());
        let tab = app.view().view_type;
        press(app, &[Right, Confirm]);
        (tab, app.view().view_type)
    };
    let mut layout = Layout {
        ..Layout::default()
    };
    let views = |usual, allowed: &[ViewType]| Views {
        usual,
        allowed: allowed.into(),
    };
    layout.themes[ContentKind::Game as usize] = ThemeViews {
        collections: views(ViewType::List, &ViewType::ALL),
        items: views(ViewType::Shelf, &ViewType::ALL),
    };
    assert_eq!(types(&mut app, &layout), (ViewType::List, ViewType::Shelf));
    // Choosing the grid, which is what there is without a theme, counts.
    layout.set_tab(ContentKind::Game, ViewType::Grid);
    let system = Selector::All(GroupKind::System);
    layout.collections = vec![(system, ViewType::Grid)];
    assert_eq!(types(&mut app, &layout), (ViewType::Grid, ViewType::Grid));

    // Each tab has the view types, as it has the theme, of its type.
    press(&mut app, &[NextTab]);
    let view = app.view();
    assert_eq!(view.theme, Some(ContentKind::Video));
    assert_eq!(view.view_type, ViewType::Grid);
    // A menu leaves it as it is, but what is Hub's own has neither.
    press(&mut app, &[Right, Menu]);
    assert_eq!(app.view().theme, Some(ContentKind::Video));
    press(&mut app, &[Back, Search]);
    app.edit_text("a");
    let view = app.view();
    assert_eq!((view.theme, view.view_type), (None, ViewType::List));
    press(&mut app, &[Back, PrevTab, PrevTab]);
    assert_eq!(app.view().theme, None);
}

#[test]
fn a_theme_can_keep_its_view_type() {
    let mut app = AppState::new(library());
    let mut layout = Layout {
        tabs: vec![(ContentKind::Game, ViewType::Grid)],
        everything: Some(ViewType::Grid),
        ..Layout::default()
    };
    let only = |view| Views {
        usual: view,
        allowed: vec![view],
    };
    layout.themes[ContentKind::Game as usize] = ThemeViews {
        collections: only(ViewType::Shelf),
        items: only(ViewType::List),
    };
    app.set_layout(layout);
    assert_eq!(app.view().view_type, ViewType::Shelf);
    press(&mut app, &[Right, Confirm, Filter]);
    let view = app.view();
    assert_eq!(view.view_type, ViewType::List);
    let labels = |view: &crate::View| -> Vec<_> {
        let rows = &view.panel.as_ref().unwrap().rows;
        rows.iter().map(|row| row.label.clone()).collect()
    };
    // There is nothing to choose, so the row for it is not there.
    assert!(!labels(&view).contains(&"Layout".to_string()));
    let save = labels(&view)
        .iter()
        .position(|label| *label == "Save as collection");
    press(&mut app, &vec![Down; save.unwrap()]);
    assert_eq!(press(&mut app, &[Confirm]), None, "it needs a name");
    assert_eq!(app.view().menu.unwrap().title, "New collection");
}

/// The rows of the panel, each with its value, or the values to choose from.
fn panel(app: &AppState) -> Vec<String> {
    let rows = app.view().panel.unwrap().rows.into_iter();
    let rows = rows.map(|row| {
        let chosen = if row.chosen { "✓" } else { "" };
        format!("{} {}{chosen}", row.label, row.value)
    });
    rows.map(|row| row.trim_end().to_string()).collect()
}

/// Goes to the row of the panel that begins with `label`, and confirms it.
fn set(app: &mut AppState, label: &str) -> Option<Effect> {
    let rows = panel(app);
    let row = rows.iter().position(|row| row.starts_with(label));
    let row = row.unwrap_or_else(|| panic!("no {label} in {rows:?}"));
    let focused = app.view().panel.unwrap().focused;
    press(app, &vec![Up; focused.saturating_sub(row)]);
    press(app, &vec![Down; row.saturating_sub(focused)]);
    let effect = press(app, &[Confirm]);
    carry_out(app, effect)
}

/// Two shows, a movie and an album, with what is known about them.
fn known() -> AppState {
    let episode = |show: &str, number: u32, year: u32, genre: &str| {
        let details = ItemDetails::Video {
            show: Some(show.into()),
            season: Some(1),
            episode: Some(number),
        };
        let path = format!("/v/{show}/{number}");
        let mut item = LibraryItem::new(format!("{show} {number}"), path, Some(year), details);
        item.metadata.genre = Some(genre.into());
        item.metadata.series_rating = Rating::new(8.0, 10.0, None, None);
        item
    };
    let mut film = movie("Alien");
    film.metadata.genre = Some("Science Fiction, Horror".into());
    film.metadata.year = Some(1979);
    film.metadata.rating = Rating::new(8.5, 10.0, None, None);
    let mut track = song("t", "Q", Some("L"), 1);
    track.metadata.genre = Some("Sci-Fi".into());
    AppState::new(Library::from_items(vec![
        episode("Firefly", 1, 2002, "Sci-Fi, Western"),
        episode("Firefly", 2, 2003, "Sci-Fi, Western"),
        episode("Cheers", 1, 1989, "Comedy"),
        episode("Cheers", 2, 1990, "Comedy"),
        film,
        track,
        song("u", "Q", Some("L"), 2),
    ]))
}

#[test]
fn conditions_find_whole_works() {
    let mut app = known();
    press(&mut app, &[NextTab, Filter]);
    let rows = [
        "Type Video",
        "Collection Any",
        "Genre Any",
        "Year Any",
        "Rating Any",
        "Favorites Any",
        "Show Shows and movies",
        "Sort Default",
        "Layout Grid",
        "Save as collection",
    ];
    assert_eq!(panel(&app), rows);
    assert_eq!(titles(&app), ["Alien", "Cheers", "Firefly"]);

    // Many values are in a list, where the one that is set has focus.
    set(&mut app, "Genre");
    assert_eq!(app.view().panel.unwrap().title, "Genre");
    let genres = ["Any ✓", "Comedy", "Horror", "Sci-fi", "Western"];
    assert_eq!(panel(&app), genres);
    set(&mut app, "Sci-fi");
    assert_eq!(titles(&app), ["Alien", "Firefly"]);
    let view = app.view();
    assert_eq!(view.heading, "Video · Sci-fi");
    assert_eq!(
        view.panel.as_ref().unwrap().focused,
        2,
        "it stays on the row"
    );
    press(&mut app, &[Confirm]);
    assert_eq!(panel(&app)[3], "Sci-fi ✓");
    assert_eq!(app.view().panel.unwrap().focused, 3);
    press(&mut app, &[Down, Back]);
    assert_eq!(panel(&app)[2], "Genre Sci-fi", "nothing was chosen");

    // All of them have to hold.
    set(&mut app, "Year");
    assert_eq!(panel(&app), ["Any ✓", "2000s", "1990s", "1980s", "1970s"]);
    set(&mut app, "2000s");
    assert_eq!(titles(&app), ["Firefly"]);
    // Two values are stepped through.
    set(&mut app, "Show");
    assert_eq!(panel(&app)[6], "Show Single items");
    assert_eq!(titles(&app), ["Firefly 1", "Firefly 2"]);
    set(&mut app, "Favorites");
    assert!(titles(&app).is_empty());
    set(&mut app, "Favorites");

    // What is set stays to be seen where there is nothing to choose.
    set(&mut app, "Type");
    set(&mut app, "Music");
    assert_eq!(titles(&app), [""; 0]);
    assert_eq!(panel(&app)[2..4], ["Genre Sci-fi", "Year 2000s"]);
    set(&mut app, "Year");
    set(&mut app, "Show");
    assert_eq!(titles(&app), ["L — Q"]);
    // A work is sorted by what it is, not by what is in it.
    app.open_query(
        Query::kind(Some(ContentKind::Video))
            .in_works(true)
            .sorted(Sort::YearDesc),
    );
    assert_eq!(titles(&app), ["Firefly", "Cheers", "Alien"]);
    assert_eq!(app.view().entries[0].subtitle, "2 items");
}

#[test]
fn what_was_begun_can_be_filtered() {
    let watch = |app: &mut AppState, id, finished| {
        app.note(id, ContentKind::Video, Reached::at(900, 1800, finished), 1)
    };
    let mut app = known();
    let ids: Vec<_> = app.library().items().iter().map(|item| item.id).collect();
    watch(&mut app, ids[0], true);
    watch(&mut app, ids[2], false);
    press(&mut app, &[NextTab, Filter]);
    set(&mut app, "Status");
    let all = ["Any ✓", "Not started", "In progress", "Finished"];
    assert_eq!(panel(&app), all);
    set(&mut app, "In progress");
    assert_eq!(titles(&app), ["Cheers"]);
    watch(&mut app, ids[2], true);
    assert!(titles(&app).is_empty(), "it follows");

    let mut app = AppState::new(library());
    press(&mut app, &[Filter]);
    assert!(!panel(&app).iter().any(|row| row.starts_with("Status")));
    let e = app.library().items()[4].id;
    app.count(e, 1);
    set(&mut app, "Status");
    assert_eq!(panel(&app), ["Any ✓", "Not played", "Played"]);
    set(&mut app, "Played");
    assert_eq!(titles(&app), ["E"]);
}

#[test]
fn a_filter_is_named_changed_and_kept() {
    let mut app = known();
    press(&mut app, &[NextTab, Filter]);
    set(&mut app, "Genre");
    set(&mut app, "Sci-fi");
    set(&mut app, "Save");
    let typing = app.view().typing.unwrap();
    assert_eq!(typing.text.0, "Video · Sci-fi", "a suggestion");
    let menu = app.view().menu.unwrap();
    assert_eq!((&*menu.title, &*menu.page), ("New collection", "Name"));
    let request = app.submit_text("Space").unwrap();
    carry_out(&mut app, Some(Effect::Settings(request)));
    assert!(!app.view().menu.is_some());
    assert_eq!(app.view().heading, "Video · Space");
    assert_eq!(titles(&app), ["Alien", "Firefly"]);
    let conditions = Conditions {
        genre: Genre::new("Sci-fi"),
        ..Conditions::default()
    };
    let video = Query::kind(Some(ContentKind::Video)).in_works(true);
    let query = video.clone().having(conditions.clone());
    let kept = |app: &AppState| app.own().get("Space").unwrap().contents.clone();
    assert_eq!(kept(&app), Contents::Filter(query.clone()));
    press(&mut app, &[Back]);
    assert_eq!(titles(&app)[1], "Space");
    let whole = Query::group(own("Space")).run(app.library());
    assert_eq!(whole.len(), 3, "all episodes are in it");

    // Its filter is there to be changed, and closing it without a change is no more than that.
    press(&mut app, &[Right, Confirm, Filter]);
    assert_eq!(app.view().heading, "Video · Space");
    assert_eq!(panel(&app)[2], "Genre Sci-fi");
    assert!(!panel(&app).contains(&"Save changes".to_string()));
    set(&mut app, "Collection");
    let own_row = "Space (Collection)".to_string();
    assert!(!panel(&app).contains(&own_row), "it cannot be in itself");
    press(&mut app, &[Back, Back, Filter]);
    set(&mut app, "Rating");
    set(&mut app, "★ 8+");
    set(&mut app, "Year");
    set(&mut app, "1970s");
    assert_eq!(titles(&app), ["Alien"]);
    assert_eq!(app.view().heading, "Video · Space");
    // Not before it is said.
    press(&mut app, &[Back]);
    assert_eq!(kept(&app), Contents::Filter(query));
    press(&mut app, &[Filter]);
    set(&mut app, "Save changes");
    assert_eq!(app.view().zone, Zone::Grid);
    let conditions = Conditions {
        decade: Some(1970),
        rating: Some(80),
        ..conditions
    };
    assert_eq!(kept(&app), Contents::Filter(video.having(conditions)));
    assert_eq!(app.view().heading, "Video · Space");
    press(&mut app, &[Back]);
    assert_eq!(app.view().entries[1].subtitle, "1 item");

    // Another cannot have its name, and without one nothing is kept.
    press(&mut app, &[Filter]);
    set(&mut app, "Save");
    assert_eq!(app.submit_text("Space"), None);
    assert!(app.view().menu.is_some());
    assert_eq!(app.submit_text(" "), None);
    assert!(!app.view().menu.is_some());
    press(&mut app, &[Filter]);
    set(&mut app, "Save");
    press(&mut app, &[Back]);
    assert!(!app.view().menu.is_some());
    assert_eq!(app.own().as_slice().len(), 1);
}

#[test]
fn a_filter_for_favorites_has_the_collections_among_them() {
    let mut app = known();
    press(&mut app, &[NextTab, Right, Right, Favorite, Filter]);
    set(&mut app, "Favorites");
    set(&mut app, "Save");
    let request = app.submit_text("Best").unwrap();
    carry_out(&mut app, Some(Effect::Settings(request)));
    assert_eq!(titles(&app), ["Cheers"]);
    press(&mut app, &[Back]);
    let best = &app.view().entries[2];
    assert_eq!((&*best.title, &*best.subtitle), ("Best", "2 items"));
    // It can be a favorite as well, and is not in itself then.
    press(&mut app, &[Left, Left, Favorite, Confirm]);
    assert_eq!(titles(&app), ["Cheers"]);
    press(&mut app, &[Menu]);
    let rows = menu_rows(&app);
    assert!(rows.contains(&"Favorite On".to_string()), "{rows:?}");
}

#[test]
fn statuses_are_named_by_what_there_is_to_do() {
    let texts = Language::English.texts();
    let name = |kind, status| (texts.filter.is_status)(kind, status);
    assert_eq!(name(Some(ContentKind::Music), Status::Begun), "Played");
    assert_eq!(name(Some(ContentKind::Comic), Status::Begun), "In progress");
}

#[test]
fn a_heading_names_the_type_once() {
    let texts = Language::English.texts();
    let own =
        |name: &str| Query::group(Group::Own(name.into())).within_kind(Some(ContentKind::Video));
    assert_eq!(
        own("Video · Sci-fi").name(&Names::default(), texts),
        "Video · Sci-fi"
    );
    assert_eq!(
        own("Video nights").name(&Names::default(), texts),
        "Video · Video nights"
    );
}

#[test]
fn a_tab_is_opened_whatever_the_user_was_doing() {
    let mut app = AppState::new(library());
    press(&mut app, &[Right, Confirm, Filter, Down]);
    assert!(app.view().panel.is_some());
    assert!(app.open_tab(Tab::Settings));
    assert_eq!(app.tab(), Tab::Settings);
    assert!(app.view().panel.is_none());
    assert!(!app.open_tab(Tab::Captures), "there are none");
    assert_eq!(app.tab(), Tab::Settings);
}
