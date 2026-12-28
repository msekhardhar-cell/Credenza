use super::*;
use crate::browser::Browser;

fn with(browser: Option<Browser>) -> SettingsPages {
    pages(Preferences {
        browser,
        ..preferences()
    })
}

#[test]
fn the_browser_is_installed_and_then_opened() {
    for (browser, row, request) in [
        (
            Browser::NotInstalled,
            "Browser Not installed",
            SettingsRequest::InstallBrowser,
        ),
        (
            Browser::Installing(40),
            "Browser 40%",
            SettingsRequest::Refresh,
        ),
    ] {
        let mut pages = with(Some(browser));
        open(&mut pages, &["Utilities"]);
        assert_eq!(labels(&pages), [row, "Files "]);
        assert_eq!(press(&mut pages, &[Confirm]), Some(request));
    }
    let mut pages = with(Some(Browser::Ready));
    open(&mut pages, &["Utilities"]);
    assert_eq!(labels(&pages), ["Browser ", "Files ", "Remove browser "]);
    let asked = press(&mut pages, &[Confirm]);
    assert_eq!(asked, Some(SettingsRequest::OpenBrowser));
}

#[test]
fn what_the_browser_keeps_goes_only_if_that_is_wanted() {
    let mut pages = with(Some(Browser::Ready));
    open(&mut pages, &["Utilities", "Remove browser"]);
    let with_data = |with_data| Some(SettingsRequest::RemoveBrowser { with_data });
    assert_eq!(press(&mut pages, &[Confirm]), with_data(false));
    assert_eq!(press(&mut pages, &[Down, Confirm]), with_data(true));
    // Its page goes with it.
    pages.set_preferences(Preferences {
        browser: Some(Browser::NotInstalled),
        ..preferences()
    });
    assert_eq!(pages.view().page, "Utilities");
}

#[test]
fn files_are_looked_after_by_another_program() {
    // Not every machine can have the browser.
    let mut pages = with(None);
    open(&mut pages, &["Utilities"]);
    assert_eq!(labels(&pages), ["Files "]);
    let asked = press(&mut pages, &[Confirm]);
    assert_eq!(asked, Some(SettingsRequest::OpenFiles));
}
