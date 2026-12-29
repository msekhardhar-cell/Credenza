//! Programs that are of use beside the content: the browser and the file explorer.

use crate::browser::Browser;
use crate::hardware::PartState;

use super::{Action, Page, Row, SettingsPages, SettingsRequest};

impl SettingsPages {
    /// What there is to open.
    pub(super) fn utilities(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let browser = self.preferences.browser.map(|browser| {
            let (request, value) = match browser {
                Browser::Ready => (SettingsRequest::OpenBrowser, String::new()),
                Browser::NotInstalled => {
                    let value = self.texts().player.not_there;
                    (SettingsRequest::InstallBrowser, value.into())
                }
                Browser::Installing(percent) => {
                    let value = (self.texts().player.installing)(percent);
                    (SettingsRequest::Refresh, value)
                }
            };
            Row::new(texts.browser, Action::Request(request)).value(value)
        });
        let files = Row::new(texts.files, Action::Request(SettingsRequest::OpenFiles));
        let remove = self.has_browser().then(|| {
            let open = Action::Open(Page::RemoveBrowser);
            Row::new(texts.remove_browser, open)
        });
        let drives = self.preferences.drives.iter().map(|drive| {
            let (request, value) = match drive.is_leaving {
                false => (SettingsRequest::TakeOut(drive.id.clone()), ""),
                true => (SettingsRequest::Refresh, texts.drive_leaving),
            };
            let label = (texts.take_out)(&drive.name);
            Row::new(label, Action::Request(request)).value(value)
        });
        let hardware = &self.preferences.hardware;
        let lacking = hardware
            .iter()
            .filter(|part| part.state != PartState::Works);
        let hardware = (!hardware.is_empty()).then(|| {
            let value = match lacking.count() {
                0 => String::new(),
                count => (texts.lacking)(count),
            };
            Row::new(texts.hardware, Action::Open(Page::Hardware)).value(value)
        });
        let rows = browser.into_iter().chain([files]).chain(drives);
        rows.chain(hardware).chain(remove).collect()
    }

    /// What there is, and what is wrong with it if anything is.
    pub(super) fn hardware(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let rows = self.preferences.hardware.iter().map(|part| {
            let state = (texts.part_state)(part.state);
            let words = [state, &*part.name].into_iter();
            let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
            Row::new((texts.part)(part.kind), Action::Nothing).value(words.join(" · "))
        });
        rows.collect()
    }

    /// Whether there is a browser to open or to remove.
    pub(super) fn has_browser(&self) -> bool {
        self.preferences.browser == Some(Browser::Ready)
    }

    /// The choice there is when removing the browser.
    pub(super) fn remove_browser(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let remove = |label: &str, with_data| {
            let request = SettingsRequest::RemoveBrowser { with_data };
            Row::new(label, Action::Request(request))
        };
        vec![
            remove(texts.keep_browsing, false),
            remove(texts.delete_browsing, true),
        ]
    }
}
