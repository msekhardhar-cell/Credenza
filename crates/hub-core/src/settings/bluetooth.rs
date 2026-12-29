//! What is connected by Bluetooth (ADR-0095).

use crate::bluetooth::{BluetoothDevice, BluetoothKind, BluetoothRequest, PairingCode};
use crate::network::Link;

use super::{Action, Page, Row, SettingsPages, SettingsRequest, ViewControl, ViewIcon};

fn request(request: BluetoothRequest) -> Action {
    Action::Request(SettingsRequest::Bluetooth(request))
}

impl SettingsPages {
    pub(super) fn bluetooth(&self) -> Vec<Row> {
        let texts = &self.texts().network;
        let Some(bluetooth) = &self.preferences.bluetooth else {
            return Vec::new();
        };
        let switch = match bluetooth.is_blocked {
            true => Action::Refuse(texts.blocked.into()),
            false => request(BluetoothRequest::On(!bluetooth.is_on)),
        };
        let is_on = bluetooth.is_on && !bluetooth.is_blocked;
        let mut rows = vec![Row::new(texts.bluetooth, switch).control(ViewControl::Switch(is_on))];
        if is_on {
            rows.extend(
                bluetooth
                    .devices
                    .iter()
                    .map(|device| self.device_row(device)),
            );
        }
        rows
    }

    fn device_row(&self, device: &BluetoothDevice) -> Row {
        let texts = &self.texts().network;
        let action = match device.is_paired {
            true => Action::Open(Page::BluetoothDevice(device.id.clone())),
            false => request(BluetoothRequest::Pair(device.id.clone())),
        };
        let value = match (device.link, device.battery) {
            (Link::Connected, Some(battery)) => format!("{battery}%"),
            (Link::Connected, None) => texts.connected.into(),
            (Link::Connecting, _) => texts.connecting.into(),
            (Link::Apart, _) if device.is_paired => texts.not_connected.into(),
            (Link::Apart, _) => String::new(),
        };
        let icon = match device.kind {
            BluetoothKind::Gamepad => ViewIcon::Gamepads,
            BluetoothKind::Keyboard => ViewIcon::Keyboard,
            BluetoothKind::Sound => ViewIcon::Sound,
            BluetoothKind::Other => ViewIcon::Bluetooth,
        };
        Row::new(&device.name, action).value(value).icon(icon)
    }

    /// What can be done about one that is paired.
    pub(super) fn device_rows(&self, id: &str) -> Vec<Row> {
        let texts = &self.texts().network;
        let bluetooth = self.preferences.bluetooth.iter();
        let mut devices = bluetooth.flat_map(|bluetooth| &bluetooth.devices);
        let Some(device) = devices.find(|device| device.id == id) else {
            return Vec::new();
        };
        let connect = || request(BluetoothRequest::Connect(id.into()));
        let first = match device.link {
            Link::Connected => {
                let disconnect = request(BluetoothRequest::Disconnect(id.into()));
                Row::new(texts.disconnect, disconnect)
            }
            Link::Connecting => Row::new(texts.connect, Action::Nothing).value(texts.connecting),
            Link::Apart => Row::new(texts.connect, connect()),
        };
        let forget = SettingsRequest::Bluetooth(BluetoothRequest::Forget(id.into()));
        vec![first, Row::new(texts.forget, Action::Finish(forget))]
    }

    /// The answers to what is asked before a device can be used.
    pub(super) fn pairing_rows(&self) -> Vec<Row> {
        let texts = &self.texts().network;
        let bluetooth = self.preferences.bluetooth.as_ref();
        let Some(question) = bluetooth.and_then(|bluetooth| bluetooth.question.as_ref()) else {
            return Vec::new();
        };
        let answer = |label: &str, yes| Row::new(label, request(BluetoothRequest::Answer(yes)));
        let no = answer(texts.cancel, false);
        match question.code {
            PairingCode::Compare(_) => vec![answer(texts.pair, true), no],
            PairingCode::Type(_) => vec![no],
        }
    }

    /// The question itself.
    pub(super) fn pairing_note(&self) -> String {
        let texts = &self.texts().network;
        let bluetooth = self.preferences.bluetooth.as_ref();
        let Some(question) = bluetooth.and_then(|bluetooth| bluetooth.question.as_ref()) else {
            return String::new();
        };
        match &question.code {
            PairingCode::Compare(code) => (texts.compare_code)(&question.device, code),
            PairingCode::Type(code) => (texts.type_code)(&question.device, code),
        }
    }

    /// Opens the page with the question over the page with the devices, once there is one.
    pub(super) fn show_question(&mut self) {
        let is_open = self.is_open(&Page::Bluetooth) && !self.is_open(&Page::Pairing);
        if is_open && !self.pairing_rows().is_empty() {
            self.pages.push((Page::Pairing, 0));
        }
    }

    /// The id of the device that has focus on the page with them, if that is open.
    pub(super) fn focused_device(&self) -> Option<String> {
        let mut pages = self.pages.iter();
        let (_, focused) = pages.find(|(page, _)| *page == Page::Bluetooth)?;
        let devices = &self.preferences.bluetooth.as_ref()?.devices;
        let device = devices.get(focused.checked_sub(1)?)?;
        Some(device.id.clone())
    }

    /// Keeps focus there on the one with this `id`, as others are found all the time.
    pub(super) fn follow_device(&mut self, id: &str) {
        let bluetooth = self.preferences.bluetooth.as_ref();
        let mut devices = bluetooth
            .into_iter()
            .flat_map(|bluetooth| &bluetooth.devices);
        let row = devices.position(|device| device.id == id);
        let mut pages = self.pages.iter_mut();
        let page = pages.find(|(page, _)| *page == Page::Bluetooth);
        if let (Some(row), Some((_, focused))) = (row, page) {
            *focused = row + 1;
        }
    }
}
