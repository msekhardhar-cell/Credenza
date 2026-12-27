//! The tab with the pictures and videos of the screen.

use std::path::Path;

use crate::captures::Capture;

use super::*;

/// One called like its file, which is a video if that ends in `.mkv`.
fn capture(name: &str) -> Capture {
    let path = Path::new("/captures").join(name);
    Capture {
        is_video: name.ends_with(".mkv"),
        title: name.into(),
        day: "2026-12-26".into(),
        time: "14:05".into(),
        cover: Some(path.clone()),
        path,
    }
}

fn captures(names: &[&str]) -> Vec<Capture> {
    names.iter().map(|name| capture(name)).collect()
}

/// The tab, with these on it.
fn on_tab(names: &[&str]) -> AppState {
    let mut app = AppState::new(library());
    app.set_captures(captures(names));
    press(&mut app, &[PrevTab, PrevTab]);
    assert_eq!(app.view().heading, "Captures");
    app
}

fn shown(app: &AppState) -> Option<String> {
    let picture = app.view().picture?;
    Some(picture.path.file_name()?.to_str()?.into())
}

#[test]
fn the_tab_is_there_while_there_is_something_on_it() {
    let mut app = AppState::new(library());
    let tabs = |app: &AppState| {
        app.view()
            .tabs
            .iter()
            .map(|tab| tab.title)
            .collect::<Vec<_>>()
    };
    assert!(!tabs(&app).contains(&"Captures"));
    press(&mut app, &[PrevTab]);
    app.set_captures(captures(&["b.png", "a.mkv"]));
    assert!(tabs(&app).ends_with(&["Captures", "Settings"]));
    assert_eq!(app.view().heading, "Settings", "the user stays there");
    press(&mut app, &[PrevTab]);
    assert_eq!(titles(&app), ["b.png", "a.mkv"], "as they were given");
    assert!(app.view().wide_covers);
    app.set_captures(Vec::new());
    assert!(!tabs(&app).contains(&"Captures"));
    assert_eq!(app.view().active_tab, 0);
}

#[test]
fn focus_stays_on_a_capture_when_there_are_more() {
    let mut app = on_tab(&["b.png", "a.png"]);
    press(&mut app, &[Right]);
    app.set_captures(captures(&["c.png", "b.png", "a.png"]));
    assert_eq!(focused_title(&app), "a.png");
    app.set_scanning(false);
    app.refresh();
    assert_eq!(focused_title(&app), "a.png");
}

#[test]
fn pictures_are_seen_one_after_the_other() {
    let mut app = on_tab(&["d.png", "c.mkv", "b.png", "a.png"]);
    assert_eq!(press(&mut app, &[Confirm]), None);
    assert_eq!(shown(&app).as_deref(), Some("d.png"));
    press(&mut app, &[Right]);
    assert_eq!(shown(&app).as_deref(), Some("b.png"), "not the video");
    let beside = app.view().picture.unwrap().beside;
    assert_eq!(
        beside,
        [Path::new("/captures/a.png"), Path::new("/captures/d.png")]
    );
    press(&mut app, &[Right, Right, NextTab, Down]);
    assert_eq!(shown(&app).as_deref(), Some("a.png"), "the last one");
    press(&mut app, &[NavInput::Scroll(Way::Up)]);
    assert_eq!(shown(&app).as_deref(), Some("b.png"), "with the wheel, too");
    press(&mut app, &[Back]);
    assert_eq!(shown(&app), None);
    assert_eq!(focused_title(&app), "b.png");
}

#[test]
fn a_video_is_for_a_player() {
    let mut app = on_tab(&["b.png", "a.mkv"]);
    let effect = press(&mut app, &[Right, Confirm]);
    assert_eq!(effect, Some(Effect::Watch(capture("a.mkv"))));
    assert_eq!(shown(&app), None);
}

#[test]
fn deleting_is_asked_about() {
    let mut app = on_tab(&["c.png", "b.png", "a.mkv"]);
    let rows = |app: &AppState| {
        let rows = app.view().settings.unwrap().rows.into_iter();
        rows.map(|row| row.label).collect::<Vec<_>>()
    };
    press(&mut app, &[Right, Confirm, Menu, Confirm]);
    assert_eq!(rows(&app), ["Keep", "Delete"]);
    press(&mut app, &[Confirm]);
    assert!(app.in_menu(), "back to the menu");
    let effect = press(&mut app, &[Confirm, Down, Confirm]);
    let path = capture("b.png").path;
    let delete = SettingsRequest::DeleteCapture(path);
    assert_eq!(effect, Some(Effect::Settings(delete)));
    // Which is done.
    app.set_captures(captures(&["c.png", "a.mkv"]));
    assert!(!app.in_menu());
    assert_eq!(shown(&app).as_deref(), Some("c.png"), "the closest picture");
    app.set_captures(captures(&["a.mkv"]));
    assert_eq!(shown(&app), None);
}

#[test]
fn there_is_nothing_to_filter_or_mark() {
    let mut app = on_tab(&["b.png", "a.mkv"]);
    assert_eq!(press(&mut app, &[Filter, Favorite]), None);
    assert_eq!(app.view().zone, Zone::Grid);
    assert_eq!(app.view().heading, "Captures");
}
