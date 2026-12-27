use super::*;

#[test]
fn the_language_is_stepped_through() {
    let mut pages = pages(preferences());
    press(&mut pages, &[Confirm]);
    assert_eq!(pages.view().rows[0].value, "English");
    let next = Some(SettingsRequest::Language(Language::Bracketed));
    for input in [Left, Right, Confirm] {
        assert_eq!(press(&mut pages, &[input]), next);
    }
}

#[test]
fn the_screen_is_filled_and_the_size_stepped_through() {
    let mut pages = pages(Preferences {
        fullscreen: true,
        size: 110,
        ..preferences()
    });
    let toggle = press(&mut pages, &[Confirm, Down, Down, Down, Confirm]);
    assert_eq!(toggle, Some(SettingsRequest::Fullscreen(false)));
    assert_eq!(pages.view().rows[3].control, ViewControl::Switch(true));
    let smaller = press(&mut pages, &[Up, Up, Left]);
    assert_eq!(smaller, Some(SettingsRequest::Size(100)));
    assert_eq!(pages.view().rows[1].value, "110%");
    // As a bar it has ends; confirming goes around.
    assert_eq!(
        press(&mut pages, &[Right]),
        Some(SettingsRequest::Size(110))
    );
    assert_eq!(
        press(&mut pages, &[Confirm]),
        Some(SettingsRequest::Size(80))
    );
}

#[test]
fn the_accent_is_one_of_several_colors() {
    let mut pages = pages(Preferences {
        accent: ACCENTS[1],
        ..preferences()
    });
    let next = press(&mut pages, &[Confirm, Down, Down, Right]);
    assert_eq!(next, Some(SettingsRequest::Accent(ACCENTS[2])));
    let all = ACCENTS.into();
    let shown = &pages.view().rows[2].control;
    assert_eq!(*shown, ViewControl::Colors { all, at: 1 });
}

#[test]
fn hub_is_started_anew_from_the_last_row() {
    let mut pages = pages(preferences());
    press(&mut pages, &[Confirm]);
    let last = pages.view().rows.len() - 1;
    assert_eq!(pages.view().rows[last].label, "Restart Credenza");
    let asked = press(&mut pages, &[&vec![Down; last][..], &[Confirm]].concat());
    assert_eq!(asked, Some(SettingsRequest::Restart));
}
