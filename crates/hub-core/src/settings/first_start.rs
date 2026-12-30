//! What can be set up before anything else, where Hub is all there is (ADR-0099).

use crate::display::Displays;
use crate::language::Language;
use crate::network::{Link, Network};

use super::{Action, Outcome, Page, Row, SettingsPages, SettingsRequest, ViewIcon};

impl SettingsPages {
    /// Shows what there is to set up at the first start, as a menu of its own. All of it can be left
    /// as it is.
    pub(crate) fn open_first_start(&mut self) {
        self.reset();
        self.is_first_start = true;
    }

    /// Goes on to Hub itself, for good.
    pub(crate) fn end_first_start(&mut self) -> Outcome {
        self.reset();
        Outcome::Request(SettingsRequest::EndFirstStart)
    }

    /// Whether that is showing.
    pub(crate) fn is_first_start(&self) -> bool {
        self.is_first_start
    }

    /// Only what this machine has, each with how it is now.
    pub(super) fn first_start_sections(&self) -> Vec<Row> {
        let texts = self.texts();
        let preferences = &self.preferences;
        let mut rows = Vec::new();
        if Language::ALL.len() > 1 {
            rows.push(self.languages().icon(ViewIcon::Interface));
        }
        if let Some(keyboard) = &preferences.input.keyboard {
            let open = Action::Open(Page::KeyLayouts);
            let layout = self.layout_name(keyboard.layout.as_ref());
            let row = Row::new(texts.settings.keyboard, open).value(layout);
            rows.push(row.icon(ViewIcon::Keyboard));
        }
        if let Some(network) = &preferences.network {
            let row = Row::new(texts.network.network, Action::Open(Page::Network));
            rows.push(
                row.value(self.connected_to(network))
                    .icon(ViewIcon::Network),
            );
        }
        rows.push(self.zone_setting().icon(ViewIcon::Time));
        if !self.display().is_empty() {
            let shown = preferences.displays.as_ref().and_then(Displays::shown);
            let size = shown.map(|(_, mode)| mode.size());
            let size = size.map(|(width, height)| format!("{width} × {height}"));
            let row = Row::new(texts.settings.display, Action::Open(Page::Display));
            rows.push(row.value(size.unwrap_or_default()).icon(ViewIcon::Display));
        }
        rows.push(self.output_row().icon(ViewIcon::Sound));
        rows.extend(self.drivers_row().map(|row| row.icon(ViewIcon::Utilities)));
        let end = Row::new(texts.settings.first_start_over, Action::EndFirstStart);
        rows.push(end.icon(ViewIcon::Play));
        rows
    }

    fn connected_to(&self, network: &Network) -> String {
        let texts = &self.texts().network;
        let mut wifi = network.wifi.iter().flat_map(|wifi| &wifi.networks);
        match wifi.find(|one| one.link == Link::Connected) {
            Some(one) if network.cable != Some(true) => one.id.title(),
            _ if network.is_connected() => texts.connected.into(),
            _ => texts.not_connected.into(),
        }
    }
}
