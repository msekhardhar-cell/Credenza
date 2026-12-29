use super::*;
use crate::network::{Network, NetworkRequest};

fn preferences(sign_in: Option<&str>) -> Preferences {
    Preferences {
        network: Some(Network {
            cable: Some(true),
            wifi: None,
            sign_in: sign_in.map(Into::into),
        }),
        browser: Some(Browser::Ready),
        ..Preferences::default()
    }
}

#[test]
fn signing_in_is_asked_for_once() {
    let mut app = AppState::new(library());
    app.set_preferences(preferences(None));
    assert!(app.view().dialog.is_none());
    app.set_preferences(preferences(Some("http://example")));
    assert!(app.view().dialog.is_some());
    let open = press(&mut app, &[Right, Confirm]);
    let sign_in = SettingsRequest::Network(NetworkRequest::SignIn);
    assert_eq!(open, Some(Effect::Settings(sign_in)));
    assert!(app.view().dialog.is_none());
    app.set_preferences(preferences(Some("http://example")));
    assert!(app.view().dialog.is_none(), "it was asked");

    // It is gone with the reason, and does not come over what plays.
    app.set_preferences(preferences(None));
    app.set_preferences(preferences(Some("http://example")));
    assert!(app.view().dialog.is_some());
    app.set_preferences(preferences(None));
    assert!(app.view().dialog.is_none());
    app.set_playing("Game".into(), None);
    app.set_preferences(preferences(Some("http://example")));
    app.end_playing();
    assert!(app.view().dialog.is_none());
}

#[test]
fn networks_are_looked_for_while_their_page_is_open() {
    let mut app = AppState::new(library());
    app.set_preferences(preferences(None));
    assert_eq!(app.looking(), None);
    assert!(app.open_tab(Tab::Settings));
    let sections = app.view().settings.map(|settings| settings.sections);
    let mut sections = sections.unwrap_or_default().into_iter();
    let network = sections.position(|row| row.label == "Network").unwrap();
    press(&mut app, &vec![Down; network]);
    assert_eq!(app.looking(), None, "it is only shown beside");
    press(&mut app, &[Confirm]);
    assert_eq!(app.looking(), Some(Looking::Networks));
    press(&mut app, &[Back]);
    assert_eq!(app.looking(), None);
}
