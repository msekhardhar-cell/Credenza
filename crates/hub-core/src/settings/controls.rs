//! What is pressed for the buttons of each console (ADR-0051, ADR-0065).

use hub_traits::{Device, NavInput, Pressed, Way};

use crate::controls::{Buttons, Drawing, Keys, can_be_assigned, symbol};
use crate::player::{GameSettings, Scope};
use crate::system::System;
use crate::view::ViewCell;

use super::{Action, Outcome, Page, Row, SettingsPages, SettingsRequest};

/// What is shown and reset for each device, left to right.
pub(super) const COLUMNS: [Device; 2] = [Device::Keyboard, Device::Gamepad];

impl SettingsPages {
    /// The consoles there are games for.
    pub(super) fn consoles_with_games(&self) -> Vec<Row> {
        let mut consoles = self.preferences.consoles.clone();
        consoles.retain(|system| system.has_buttons());
        consoles.sort_unstable_by_key(|system| system.label());
        let row = |system: System| self.controls_row(system.label(), system);
        consoles.into_iter().map(row).collect()
    }

    /// Leads to the buttons of `system`, and says whether the user assigned any.
    pub(super) fn controls_row(&self, label: &str, system: System) -> Row {
        let own = self.own_controls(system);
        let is_set = own.buttons.is_some() || own.keys.is_some();
        let value = if is_set {
            self.texts().settings.assigned
        } else {
            ""
        };
        Row::new(label, Action::Open(Page::Buttons(system))).value(value)
    }

    /// Where the column with focus is among the [`COLUMNS`].
    pub(super) fn column(&self) -> usize {
        let at = COLUMNS.iter().position(|column| *column == self.column);
        at.unwrap_or(0)
    }

    fn has_gamepad(&self) -> bool {
        let mut gamepads = self.preferences.gamepads.iter();
        gamepads.any(|gamepad| gamepad.usable)
    }

    /// The buttons of `system`, each with what is pressed for it.
    pub(super) fn button_rows(&self, system: System) -> Vec<Row> {
        let texts = &self.texts().settings;
        let counts = self.counting_controls(system);
        let buttons = counts.buttons.unwrap_or_default();
        let keys = counts.keys.unwrap_or_else(|| Keys::usual(system));
        let has_gamepad = self.has_gamepad();
        let drawing = Drawing::of(system);
        let rows = system.controls().into_iter().enumerate();
        let mut rows: Vec<_> = rows
            .map(|(index, (place, name))| {
                let in_focus = self.hearing && index == self.focused();
                let cell = |device| ViewCell {
                    value: match device {
                        _ if in_focus => texts.press.into(),
                        Device::Keyboard => (texts.key)(keys.of(place)),
                        Device::Gamepad => (texts.control)(buttons.of(place)).into(),
                    },
                    enabled: device == Device::Keyboard || has_gamepad,
                };
                let action = Action::Request(SettingsRequest::Hear);
                let mut row = Row::new(name.unwrap_or((texts.control)(place)), action);
                row.shown.symbol = symbol(place, name).unwrap_or("");
                row.shown.spot = drawing.spot(place);
                row.shown.cells = COLUMNS.map(cell).into();
                row
            })
            .collect();

        let own = self.own_controls(system);
        let is_set = |device| match device {
            Device::Keyboard => own.keys.is_some(),
            Device::Gamepad => own.buttons.is_some(),
        };
        if COLUMNS.into_iter().any(is_set) {
            let cell = |device| ViewCell {
                value: texts.reset_buttons.into(),
                enabled: is_set(device),
            };
            let cells = COLUMNS.map(cell).into();
            let action = if is_set(self.column) {
                let mut without = own.clone();
                match self.column {
                    Device::Keyboard => without.keys = None,
                    Device::Gamepad => without.buttons = None,
                }
                let scope = self.controls_for(system).swap_remove(0);
                Action::Request(SettingsRequest::Game(scope, without))
            } else {
                Action::Nothing
            };
            let mut row = Row::new("", action);
            row.shown.cells = cells;
            rows.push(row);
        }
        rows
    }

    /// Moves focus over the drawing of a gamepad, if that is what shows. What `input` does
    /// besides is as everywhere.
    pub(super) fn move_on_drawing(&mut self, input: NavInput) -> Option<Outcome> {
        let way = match input {
            NavInput::Up => Way::Up,
            NavInput::Down => Way::Down,
            NavInput::Left => Way::Left,
            NavInput::Right => Way::Right,
            _ => return None,
        };
        let Page::Buttons(system) = *self.page() else {
            return None;
        };
        let drawing = Drawing::of(system);
        let controls = system.controls();
        let row_of = |place| controls.iter().position(|(other, _)| *other == place);
        let last = self.button_rows(system).len() - 1;
        let focused = controls.get(self.focused());
        let from = match focused.and_then(|(place, _)| drawing.spot(*place)) {
            Some(spot) => spot.at,
            // What resets them is below.
            None => match way {
                Way::Up => (Drawing::WIDTH / 2, Drawing::HEIGHT),
                _ => return None,
            },
        };
        match drawing.next(from, way).and_then(row_of) {
            Some(row) => self.focus(row),
            None if matches!(way, Way::Up) => return Some(Outcome::Above),
            None if matches!(way, Way::Down) && last == controls.len() => {
                self.focus(last);
                // Where there is something to reset.
                let own = self.own_controls(system);
                self.column = match own.keys {
                    Some(_) => Device::Keyboard,
                    None => Device::Gamepad,
                };
            }
            None => {}
        }
        Some(Outcome::Handled)
    }

    /// Shows whether something is to be pressed for the button in focus.
    pub(crate) fn set_hearing(&mut self, hearing: bool) {
        self.hearing = hearing;
    }

    /// Takes what was `pressed` for the button in focus, if that is where the user still is.
    pub(crate) fn heard(&self, pressed: Pressed) -> Option<SettingsRequest> {
        let Page::Buttons(system) = *self.page() else {
            return None;
        };
        let (place, _) = *system.controls().get(self.focused())?;
        let mut scopes = self.controls_for(system);
        let own = self.own_controls(system);
        let counts = self.counting_controls(system);
        let scope = scopes.remove(0);
        // What is as it would be anyway is not set.
        let (above, _) = self.preferences.players.games_in(&scopes, |_| true);
        let settings = match pressed {
            Pressed::Control(control) => {
                let buttons = counts.buttons.unwrap_or_default().with(place, control);
                let is_other = buttons != above.buttons.unwrap_or_else(Buttons::default);
                GameSettings {
                    buttons: is_other.then_some(buttons),
                    ..own
                }
            }
            Pressed::Key(key) if can_be_assigned(key) => {
                let usual = || Keys::usual(system);
                let keys = counts.keys.unwrap_or_else(usual).with(place, key);
                let is_other = keys != above.keys.unwrap_or_else(usual);
                GameSettings {
                    keys: is_other.then_some(keys),
                    ..own
                }
            }
            Pressed::Key(_) => return None,
        };
        Some(SettingsRequest::Game(scope, settings))
    }

    /// What the buttons of `system` on the open page are for, and what else counts for that; the
    /// closest first.
    fn controls_for(&self, system: System) -> Vec<Scope> {
        match self.subject {
            Some(_) => self.scopes().to_vec(),
            None => vec![Scope::all_of(system)],
        }
    }

    fn own_controls(&self, system: System) -> GameSettings {
        let scope = &self.controls_for(system)[0];
        self.preferences.players.games(scope)
    }

    fn counting_controls(&self, system: System) -> GameSettings {
        let scopes = self.controls_for(system);
        self.preferences.players.games_in(&scopes, |_| true).0
    }
}
