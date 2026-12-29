//! What BlueZ says, and what that means.

use std::cmp::Reverse;

use hub_core::{Bluetooth, BluetoothDevice, BluetoothKind, Link, PairingQuestion};
use zbus::zvariant::OwnedObjectPath;

use crate::bus::{Objects, Properties, get};

use super::{ADAPTER, BATTERY, DEVICE};

/// The radio that is used: the first, as BlueZ counts them.
pub(super) fn adapter(objects: &Objects) -> Option<(&OwnedObjectPath, &Properties)> {
    let adapters = objects
        .iter()
        .filter_map(|(path, object)| Some((path, object.get(ADAPTER)?)));
    adapters.min_by_key(|(path, _)| path.to_string())
}

/// What the device at `path` is called.
pub(super) fn name(objects: &Objects, path: &OwnedObjectPath) -> String {
    let device = objects.get(path).and_then(|object| object.get(DEVICE));
    let name = device.and_then(|device| get::<&str>(device, "Alias"));
    name.unwrap_or_default().into()
}

fn kind(icon: Option<&str>) -> BluetoothKind {
    match icon {
        Some("input-gaming") => BluetoothKind::Gamepad,
        Some("input-keyboard") => BluetoothKind::Keyboard,
        Some(icon) if icon.starts_with("audio-") => BluetoothKind::Sound,
        _ => BluetoothKind::Other,
    }
}

/// All of it, as it is shown. Something was begun with the devices for which `is_busy`
/// says so.
pub(super) fn bluetooth(
    objects: &Objects,
    is_busy: impl Fn(&OwnedObjectPath) -> bool,
    is_locked: bool,
    question: Option<PairingQuestion>,
) -> Option<Bluetooth> {
    let (path, adapter) = adapter(objects)?;
    let mut devices: Vec<_> = objects
        .iter()
        .filter_map(|(device, object)| {
            let properties = object.get(DEVICE)?;
            let of: &zbus::zvariant::ObjectPath<'_> = get(properties, "Adapter")?;
            if of.as_str() != path.as_str() {
                return None;
            }
            let is_paired = get(properties, "Paired").unwrap_or(false);
            // Many around say nothing but a number.
            if !is_paired && !properties.contains_key("Name") {
                return None;
            }
            let link = match get(properties, "Connected") {
                _ if is_busy(device) => Link::Connecting,
                Some(true) => Link::Connected,
                _ => Link::Apart,
            };
            let battery = object.get(BATTERY);
            Some(BluetoothDevice {
                id: device.to_string(),
                name: name(objects, device),
                kind: kind(get(properties, "Icon")),
                is_paired,
                link,
                battery: battery.and_then(|battery| get(battery, "Percentage")),
            })
        })
        .collect();
    devices.sort_by_cached_key(|device| {
        let is_connected = device.is_paired && device.link == Link::Connected;
        // What a user of Hub most likely looks for.
        let is_known = device.kind != BluetoothKind::Other;
        let first = Reverse((device.is_paired, is_connected, is_known));
        (first, device.name.to_lowercase(), device.id.clone())
    });
    Some(Bluetooth {
        is_on: get(adapter, "Powered").unwrap_or(false),
        is_blocked: is_locked,
        devices,
        question,
    })
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::{ObjectPath, Value};

    use super::*;
    use crate::bus::value;

    fn at(path: &str) -> OwnedObjectPath {
        ObjectPath::try_from(path).unwrap().into()
    }

    fn device(objects: &mut Objects, path: &str, all: &[(&str, Value<'_>)]) {
        let adapter = Value::from(at("/org/bluez/hci0").into_inner());
        let all = all.iter().map(|(name, to)| (*name, to.clone()));
        let all = all.chain([("Adapter", adapter)]);
        let properties = all.map(|(name, to)| (name.into(), value(to).unwrap()));
        let object = objects.entry(at(path)).or_default();
        object.insert(DEVICE.into(), properties.collect());
    }

    #[test]
    fn devices_are_listed_with_those_of_the_user_first() {
        let mut objects = Objects::new();
        assert_eq!(bluetooth(&objects, |_| false, false, None), None);
        for number in ["1", "0"] {
            let powered = value(number == "0").unwrap();
            let adapter = [(ADAPTER.into(), [("Powered".into(), powered)].into())];
            objects.insert(at(&format!("/org/bluez/hci{number}")), adapter.into());
        }
        let named = |name: &'static str, icon: &'static str| {
            vec![
                ("Name", name.into()),
                ("Alias", name.into()),
                ("Icon", icon.into()),
            ]
        };
        let known = |name, icon, connected: bool| {
            let paired = [("Paired", true.into()), ("Connected", connected.into())];
            [named(name, icon), paired.into()].concat()
        };
        let path = |number: u32| format!("/org/bluez/hci0/dev_{number}");
        device(
            &mut objects,
            &path(1),
            &named("Television", "video-display"),
        );
        device(&mut objects, &path(2), &named("New pad", "input-gaming"));
        let unnamed = [("Alias", "AA-BB-CC-DD-EE-FF".into())];
        device(&mut objects, &path(3), &unnamed);
        device(
            &mut objects,
            &path(4),
            &known("Buds", "audio-headset", false),
        );
        let pad = known("Pad", "input-gaming", true);
        device(&mut objects, &path(5), &pad);
        let battery = [("Percentage".into(), value(70u8).unwrap())];
        let pad = objects.get_mut(&at(&path(5))).unwrap();
        pad.insert(BATTERY.into(), battery.into());

        let is_busy = |device: &OwnedObjectPath| *device == at(&path(2));
        let shown = bluetooth(&objects, is_busy, false, None).unwrap();
        assert!(shown.is_on, "the first radio counts");
        let devices = shown.devices.iter();
        let devices: Vec<_> = devices
            .map(|of| (&*of.name, of.kind, of.is_paired, of.link, of.battery))
            .collect();
        use BluetoothKind::{Gamepad, Other, Sound};
        let expected = [
            ("Pad", Gamepad, true, Link::Connected, Some(70)),
            ("Buds", Sound, true, Link::Apart, None),
            ("New pad", Gamepad, false, Link::Connecting, None),
            ("Television", Other, false, Link::Apart, None),
        ];
        assert_eq!(devices, expected);
    }
}
