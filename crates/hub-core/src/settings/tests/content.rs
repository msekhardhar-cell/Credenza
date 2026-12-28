use super::*;

#[test]
fn a_theme_is_chosen_from_the_list() {
    let mut pages = pages(preferences());
    let games = open(&mut pages, &["Games"]);
    assert_eq!(games, Some(SettingsRequest::Refresh));
    assert_eq!(pages.view().rows[0].value, "DEFAULT");
    press(&mut pages, &[Confirm]);
    assert_eq!(pages.view().rows[0].control, ViewControl::Chosen);
    assert_eq!(
        press(&mut pages, &[Down, Down, Down, Confirm]),
        Some(SettingsRequest::Theme(ContentKind::Game, "light".into()))
    );
    press(&mut pages, &[Back, Back]);
    assert!(pages.view().in_sections);
    press(&mut pages, &[Up; 5]);
    assert!(matches!(pages.handle_input(Back), Outcome::Leave));
    assert!(matches!(pages.handle_input(Up), Outcome::Above));
}

#[test]
fn what_cannot_be_chosen_says_why() {
    let mut themes = pages(preferences());
    open(&mut themes, &["Games", "Theme"]);
    assert_eq!(press(&mut themes, &[Down, Confirm]), None);
    assert_eq!(themes.view().note, "too old");
    assert!(!themes.view().rows[1].enabled);
    press(&mut themes, &[Down]);
    assert_ne!(themes.view().note, "too old");

    let mut preferences = preferences();
    preferences.themes[0].locked = Some("line 3".into());
    let mut locked = pages(preferences);
    open(&mut locked, &["Games", "Theme"]);
    assert_eq!(press(&mut locked, &[Confirm]), None);
    assert_eq!(locked.view().note, "line 3");
}

#[test]
fn games_are_set_up_on_the_page_of_retroarch() {
    let mut pages = pages(preferences());
    open(&mut pages, &["Games", "Emulators"]);
    assert_eq!(labels(&pages)[0], "RetroArch Built in");
    press(&mut pages, &[Confirm]);
    assert_eq!(
        labels(&pages),
        [
            "Shader Not set",
            "Aspect ratio Not set",
            "Integer scaling Not set",
            "Smoothing Not set",
            "3D resolution Not set · 1×",
            "Anti-aliasing Not set · Off",
            "Save on exit, load at start Not set",
            "Rewind Not set",
            "Fast-forward speed Not set",
            "Run-ahead Not set",
            "Update ",
        ]
    );
    press(&mut pages, &[Down]);
    assert_eq!(set_up(&mut pages, &[Right]).aspect, Some(Aspect::Core));
    assert_eq!(set_up(&mut pages, &[Down, Right]).integer_scale, Some(true));
    assert_eq!(set_up(&mut pages, &[Right]).integer_scale, Some(false));
    assert_eq!(pages.view().focused, 2, "focus stays");
    assert_eq!(labels(&pages)[2], "Integer scaling Off");
    assert_eq!(set_up(&mut pages, &[Right]).integer_scale, None);
    let lag = set_up(&mut pages, &[Down, Down, Right]);
    assert_eq!(lag.scale, Some(1));
    let lag = set_up(&mut pages, &[Down, Down, Down, Down, Down, Left]);
    assert_eq!(lag.run_ahead, Some(MOST_RUN_AHEAD));
    assert_eq!(lag.aspect, Some(Aspect::Core), "the others stay");
}

#[test]
fn what_a_theme_lets_users_change_is_stepped_through() {
    let option = |value: &str| FieldOption {
        value: value.into(),
        label: value.to_uppercase(),
        color: match value {
            "red" => Some([255, 0, 0]),
            "blue" => Some([0, 0, 255]),
            _ => None,
        },
    };
    let field = |name: &str, options: &[&str], is_range, value: &str| ThemeField {
        name: name.into(),
        label: name.to_uppercase(),
        options: options.iter().copied().map(option).collect(),
        is_range,
        value: value.into(),
        original: "1".into(),
    };
    let mut preferences = preferences();
    let views = &mut preferences.layout.themes[ContentKind::Game as usize];
    views.collections.allowed.clear();
    let mut pages = pages(preferences.clone());
    open(&mut pages, &["Games"]);
    let rows = labels(&pages);
    assert_eq!(
        rows,
        ["Theme DEFAULT", "Emulators ", "PC games "],
        "nothing to change"
    );

    preferences.themes[0].fields = vec![
        field("gap", &["1", "2"], true, "1"),
        field("tint", &["blue", "red"], false, "blue"),
        field("blur", &["false", "true"], false, "true"),
    ];
    pages.set_preferences(preferences.clone());
    press(&mut pages, &[Down, Confirm]);
    assert_eq!(pages.view().page, "ThemeFields(Game)");
    assert_eq!(
        labels(&pages),
        ["GAP 1", "TINT BLUE", "BLUR On", "Reset to the theme's own "]
    );
    let to = |name: &str, value: &str| {
        let kind = ContentKind::Game;
        Some(SettingsRequest::ThemeField(kind, name.into(), value.into()))
    };
    // A range has ends, a choice goes around.
    assert_eq!(press(&mut pages, &[Left]), None);
    assert_eq!(press(&mut pages, &[Right]), to("gap", "2"));
    assert_eq!(press(&mut pages, &[Down, Left]), to("tint", "red"));

    preferences.themes[0].fields[0].value = "2".into();
    preferences.themes[0].fields[1].value = "red".into();
    pages.set_preferences(preferences);
    let controls: Vec<_> = pages
        .view()
        .rows
        .into_iter()
        .map(|row| row.control)
        .collect();
    let tints = ViewControl::Colors {
        all: vec![[0, 0, 255], [255, 0, 0]],
        at: 1,
    };
    let gap = ViewControl::Level { at: 1, last: 1 };
    let expected = [gap, tints, ViewControl::Switch(true), ViewControl::None];
    assert_eq!(controls, expected);
    assert_eq!(press(&mut pages, &[Up, Right]), None);
    let reset = press(&mut pages, &[Down, Down, Down, Confirm]);
    assert_eq!(reset, Some(SettingsRequest::ResetTheme(ContentKind::Game)));
}
