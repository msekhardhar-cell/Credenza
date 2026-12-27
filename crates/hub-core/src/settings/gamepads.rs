//! The gamepads that are connected, and assigning their buttons.

use hub_traits::{Control, Gamepad};

use super::{Action, Page, Row, SettingsPages, SettingsRequest};

impl SettingsPages {
    pub(super) fn gamepads(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let row = |gamepad: &Gamepad| {
            let value = match gamepad {
                Gamepad { assigned: true, .. } => texts.assigned,
                Gamepad { usable: false, .. } => texts.not_recognized,
                _ => "",
            };
            Row::new(&*gamepad.name, Action::Open(Page::Gamepad(gamepad.id))).value(value)
        };
        self.preferences.gamepads.iter().map(row).collect()
    }

    /// What can be done about the gamepad with this id.
    pub(super) fn gamepad(&self, id: u32) -> Vec<Row> {
        let texts = &self.texts().settings;
        let mut gamepads = self.preferences.gamepads.iter();
        let Some(gamepad) = gamepads.find(|gamepad| gamepad.id == id) else {
            return Vec::new();
        };
        let request = |label, request| Row::new(label, Action::Request(request));
        let reset = request(texts.reset_buttons, SettingsRequest::ResetButtons(id));
        let assign = request(texts.assign_buttons, SettingsRequest::AssignButtons(id));
        let reset = gamepad.assigned.then_some(reset);
        std::iter::once(assign).chain(reset).collect()
    }

    /// The buttons that are asked for, with focus on the one whose turn it is.
    pub(super) fn controls(&self) -> Vec<Row> {
        let texts = &self.texts().settings;
        let row = |(index, control): (usize, Control)| {
            let value = match self.assigning.get(index) {
                Some(true) => texts.has_button,
                Some(false) => texts.lacks_button,
                None if index == self.assigning.len() => texts.press,
                None => "",
            };
            let nothing = Action::Request(SettingsRequest::Refresh);
            Row::new((texts.control)(control), nothing).value(value)
        };
        Control::ASKED.into_iter().enumerate().map(row).collect()
    }
}
