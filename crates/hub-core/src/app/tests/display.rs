use super::*;
use crate::display::{DisplayRequest, Displays};

fn preferences(is_on_trial: bool) -> Preferences {
    Preferences {
        displays: Some(Displays {
            is_on_trial,
            ..Displays::default()
        }),
        ..Preferences::default()
    }
}

#[test]
fn a_trial_is_asked_about_until_it_is_over() {
    let ask = |request| Some(Effect::Settings(SettingsRequest::Display(request)));
    let mut app = AppState::new(library());
    app.set_preferences(preferences(false));
    assert!(app.view().dialog.is_none());

    app.set_preferences(preferences(true));
    let dialog = app.view().dialog.unwrap();
    assert_eq!(
        (dialog.options, dialog.focused),
        (&["Go back", "Keep"][..], 0)
    );
    // It does not come again while the answer is on its way.
    let kept = press(&mut app, &[Right, Confirm]);
    assert_eq!(kept, ask(DisplayRequest::Keep));
    app.set_preferences(preferences(true));
    assert!(app.view().dialog.is_none());

    app.set_preferences(preferences(false));
    app.set_preferences(preferences(true));
    assert_eq!(press(&mut app, &[Confirm]), ask(DisplayRequest::Back));
    app.set_preferences(preferences(false));
    app.set_preferences(preferences(true));
    assert_eq!(press(&mut app, &[Back]), ask(DisplayRequest::Back));

    // Nobody answers.
    app.set_preferences(preferences(false));
    app.set_preferences(preferences(true));
    assert!(app.view().dialog.is_some());
    app.set_preferences(preferences(false));
    assert!(app.view().dialog.is_none());
}
