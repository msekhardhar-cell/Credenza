//! The gamepads that are connected, how they are set up, and assigning their buttons.

use hub_traits::{Control, Gamepad};

use crate::input::{DEAD_ZONES, GamepadStyle, Vibration};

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
        let style = &self.preferences.input.gamepads;
        let vibration = self.choice(
            texts.vibration,
            &Vibration::ALL,
            style.vibration,
            |vibration| (texts.vibrates)(vibration).into(),
            |vibration| {
                let dead_zones = style.dead_zones.clone();
                SettingsRequest::Gamepads(GamepadStyle {
                    vibration,
                    dead_zones,
                })
            },
        );
        let gamepads = self.preferences.gamepads.iter().map(row);
        gamepads.chain([vibration]).collect()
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
        let style = &self.preferences.input.gamepads;
        let dead_zone = self.choice(
            texts.dead_zone,
            &DEAD_ZONES,
            style.dead_zone(&gamepad.model),
            |percent| format!("{percent}%"),
            |percent| {
                let mut style = style.clone();
                style.dead_zones.insert(gamepad.model.clone(), percent);
                // Which is what it has without being there.
                style.dead_zones.retain(|_, percent| *percent > 0);
                SettingsRequest::Gamepads(style)
            },
        );
        let battery = gamepad.battery;
        let battery = battery
            .map(|percent| Row::new(texts.battery, Action::Nothing).value(format!("{percent}%")));
        let rows = [Some(assign), reset, Some(dead_zone), battery];
        rows.into_iter().flatten().collect()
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
