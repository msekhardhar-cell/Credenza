//! What is pressed in emulators besides RetroArch (ADR-0051).
//!
//! On gamepads they all go by where SDL says that the buttons are, so changing places there is
//! enough. For the keyboard each has a file of its own kind. Some have more in it, which stays as
//! it is.

use std::collections::BTreeMap;
use std::path::Path;

use hub_core::{Buttons, Keys};
use hub_traits::{Control, Key};

use super::files::{Files, with_lines};
use super::keys::{Named, named};
use super::known::{DUCKSTATION, PCSX2, XEMU};

/// Has the emulator with this `id`, one that Hub can install, take `keys` and the connected
/// `gamepads`, by their names: changes its `files`, and returns what it is started with besides.
/// It keeps everything in the folder `own` and is started with `arguments`.
pub(super) fn press(
    id: &str,
    (own, arguments): (&Path, &[String]),
    keys: &Keys,
    gamepads: &[String],
    files: &mut Files<'_>,
) -> Vec<String> {
    match id {
        "duckstation" => files.change(own.join(DUCKSTATION), |was| {
            sony(was, keys, duckstation_key)
        }),
        "pcsx2" => files.change(own.join(PCSX2), |was| sony(was, keys, |_, key| key.qt)),
        "xemu" => files.change(own.join(XEMU), |was| xemu(was, keys)),
        // Hub's alone, but it has to be called this.
        "flycast" => files.write(
            own.join("config/flycast/mappings/SDL_Keyboard.cfg"),
            flycast(keys),
        ),
        "ppsspp" => {
            let file = own.join("hub-controls.ini");
            let arguments = vec![format!("--controlconfig={}", file.display())];
            files.write(file, ppsspp(keys));
            return arguments;
        }
        // It does not start with a configuration of this kind and its window.
        "rpcs3" if arguments.iter().any(|argument| argument == "--no-gui") => {
            let file = own.join("config/rpcs3/input_configs/global/hub.yml");
            files.write(file, rpcs3(keys, gamepads));
            return vec!["--input-config".into(), "hub".into()];
        }
        _ => {}
    }
    Vec::new()
}

/// For each place that has a name in `names` the key, as `code` has it.
fn each<'a, T>(
    names: &'a [(Control, &'static str)],
    keys: &'a Keys,
    code: impl Fn(Key, Named) -> T + 'a,
) -> impl Iterator<Item = (&'static str, T)> + 'a {
    names.iter().filter_map(move |(place, name)| {
        let key = keys.of(*place);
        Some((*name, code(key, named(key)?)))
    })
}

/// What DuckStation and PCSX2 call what is on the gamepad of a PlayStation.
const SONY: [(Control, &str); 24] = [
    (Control::Up, "Up"),
    (Control::Down, "Down"),
    (Control::Left, "Left"),
    (Control::Right, "Right"),
    (Control::South, "Cross"),
    (Control::East, "Circle"),
    (Control::West, "Square"),
    (Control::North, "Triangle"),
    (Control::LeftShoulder, "L1"),
    (Control::RightShoulder, "R1"),
    (Control::LeftTrigger, "L2"),
    (Control::RightTrigger, "R2"),
    (Control::Start, "Start"),
    (Control::Select, "Select"),
    (Control::LeftStick, "L3"),
    (Control::RightStick, "R3"),
    (Control::LeftStickUp, "LUp"),
    (Control::LeftStickDown, "LDown"),
    (Control::LeftStickLeft, "LLeft"),
    (Control::LeftStickRight, "LRight"),
    (Control::RightStickUp, "RUp"),
    (Control::RightStickDown, "RDown"),
    (Control::RightStickLeft, "RLeft"),
    (Control::RightStickRight, "RRight"),
];

/// The settings of DuckStation or PCSX2 as they `were`, but with these `keys` for the first
/// player. A button can have several lines, of which only those with a key are replaced.
///
/// `code` is what it calls them.
fn sony(were: &str, keys: &Keys, code: fn(Key, Named) -> String) -> String {
    let section = "[Pad1]";
    let replaced = |line: &str| {
        let (name, value) = line.split_once('=').unwrap_or_default();
        let mut names = SONY.iter();
        value.trim_start().starts_with("Keyboard/")
            && names.any(|(_, control)| *control == name.trim())
    };
    let ours = each(&SONY, keys, code);
    let ours = ours.map(|(name, key)| format!("{name} = Keyboard/{key}\n"));
    with_lines(were, section, replaced, &ours.collect::<String>())
}

/// What DuckStation calls a key: as Qt does, but it knows right from left.
fn duckstation_key(key: Key, named: Named) -> String {
    match key {
        Key::RightShift => "RightShift".into(),
        Key::RightCtrl => "RightControl".into(),
        _ => named.qt,
    }
}

/// What xemu calls what is on the gamepad of an Xbox.
const XBOX: [(Control, &str); 24] = [
    (Control::Up, "dpad_up"),
    (Control::Down, "dpad_down"),
    (Control::Left, "dpad_left"),
    (Control::Right, "dpad_right"),
    (Control::South, "a"),
    (Control::East, "b"),
    (Control::West, "x"),
    (Control::North, "y"),
    (Control::LeftShoulder, "white"),
    (Control::RightShoulder, "black"),
    (Control::LeftTrigger, "ltrigger"),
    (Control::RightTrigger, "rtrigger"),
    (Control::Start, "start"),
    (Control::Select, "back"),
    (Control::LeftStick, "lstick_btn"),
    (Control::RightStick, "rstick_btn"),
    (Control::LeftStickUp, "lstick_up"),
    (Control::LeftStickDown, "lstick_down"),
    (Control::LeftStickLeft, "lstick_left"),
    (Control::LeftStickRight, "lstick_right"),
    (Control::RightStickUp, "rstick_up"),
    (Control::RightStickDown, "rstick_down"),
    (Control::RightStickLeft, "rstick_left"),
    (Control::RightStickRight, "rstick_right"),
];

/// The settings of xemu as they `were`, but with these `keys`.
fn xemu(were: &str, keys: &Keys) -> String {
    let ours = each(&XBOX, keys, |_, key| key.scancode);
    let mut ours: String = ours
        .map(|(name, key)| format!("{name} = {key}\n"))
        .collect();
    // The middle button has a digit otherwise, which can be one of these. This is no key.
    ours += "guide = 0\n";
    let section = "[input.keyboard_controller_scancode_map]";
    with_lines(were, section, |line| line.contains('='), &ours)
}

/// What Flycast calls what is on the gamepad of a Dreamcast.
const DREAMCAST: [(Control, &str); 15] = [
    (Control::Up, "btn_dpad1_up"),
    (Control::Down, "btn_dpad1_down"),
    (Control::Left, "btn_dpad1_left"),
    (Control::Right, "btn_dpad1_right"),
    (Control::South, "btn_a"),
    (Control::East, "btn_b"),
    (Control::West, "btn_x"),
    (Control::North, "btn_y"),
    (Control::LeftTrigger, "btn_trigger_left"),
    (Control::RightTrigger, "btn_trigger_right"),
    (Control::Start, "btn_start"),
    (Control::LeftStickUp, "btn_analog_up"),
    (Control::LeftStickDown, "btn_analog_down"),
    (Control::LeftStickLeft, "btn_analog_left"),
    (Control::LeftStickRight, "btn_analog_right"),
];

/// What Flycast does itself, with the same keys as RetroArch where that does it too: Escape, F2,
/// F4, F8 and F10.
const OF_FLYCAST: [(u16, &str); 5] = [
    (41, "btn_menu"),
    (59, "btn_quick_save"),
    (61, "btn_jump_state"),
    (65, "btn_screenshot"),
    (67, "btn_fforward"),
];

/// The file of Flycast for the keyboard.
fn flycast(keys: &Keys) -> String {
    let ours = each(&DREAMCAST, keys, |_, key| key.scancode);
    let all = ours.map(|(name, key)| (key, name)).chain(OF_FLYCAST);
    let mut file = String::from("[digital]\n");
    for (index, (key, name)) in all.enumerate() {
        file += &format!("bind{index} = {key}:{name}\n");
    }
    file + "\n[emulator]\nmapping_name = Keyboard\nversion = 3\n"
}

/// What PPSSPP calls what is on a PSP, and what it is on a gamepad there: the code of a button,
/// or that of an axis and its direction.
const PSP: [(Control, &str, u16); 16] = [
    (Control::Up, "Up", 19),
    (Control::Down, "Down", 20),
    (Control::Left, "Left", 21),
    (Control::Right, "Right", 22),
    (Control::South, "Cross", 189),
    (Control::East, "Circle", 190),
    (Control::West, "Square", 191),
    (Control::North, "Triangle", 188),
    (Control::LeftShoulder, "L", 193),
    (Control::RightShoulder, "R", 192),
    (Control::Start, "Start", 197),
    (Control::Select, "Select", 196),
    (Control::LeftStickUp, "An.Up", 4003),
    (Control::LeftStickDown, "An.Down", 4002),
    (Control::LeftStickLeft, "An.Left", 4001),
    (Control::LeftStickRight, "An.Right", 4000),
];

/// What PPSSPP does itself, with the same keys as RetroArch: Escape, F2, F4, F8, F9 and F10. On
/// a gamepad the left trigger opens its menu, as it does by default.
const OF_PPSSPP: [(&str, &str); 6] = [
    ("Pause", "1-111,10-4034"),
    ("Save State", "1-132"),
    ("Load State", "1-134"),
    ("Screenshot", "1-138"),
    ("Rewind", "1-139"),
    ("Fast-forward", "1-140,10-4036"),
];

/// The file of PPSSPP for what is pressed, which is for gamepads too.
fn ppsspp(keys: &Keys) -> String {
    let mut file = String::from("[ControlMapping]\n");
    for (place, name, button) in PSP {
        let key = named(keys.of(place)).map(|key| format!("1-{},", key.android));
        file += &format!("{name} = {}10-{button}\n", key.unwrap_or_default());
    }
    let own = OF_PPSSPP.iter();
    file + &own
        .map(|(name, keys)| format!("{name} = {keys}\n"))
        .collect::<String>()
}

/// What RPCS3 calls what is on the gamepad of a PlayStation 3.
const PLAYSTATION_3: [(Control, &str); 24] = [
    (Control::Up, "Up"),
    (Control::Down, "Down"),
    (Control::Left, "Left"),
    (Control::Right, "Right"),
    (Control::South, "Cross"),
    (Control::East, "Circle"),
    (Control::West, "Square"),
    (Control::North, "Triangle"),
    (Control::LeftShoulder, "L1"),
    (Control::RightShoulder, "R1"),
    (Control::LeftTrigger, "L2"),
    (Control::RightTrigger, "R2"),
    (Control::Start, "Start"),
    (Control::Select, "Select"),
    (Control::LeftStick, "L3"),
    (Control::RightStick, "R3"),
    (Control::LeftStickUp, "Left Stick Up"),
    (Control::LeftStickDown, "Left Stick Down"),
    (Control::LeftStickLeft, "Left Stick Left"),
    (Control::LeftStickRight, "Left Stick Right"),
    (Control::RightStickUp, "Right Stick Up"),
    (Control::RightStickDown, "Right Stick Down"),
    (Control::RightStickLeft, "Right Stick Left"),
    (Control::RightStickRight, "Right Stick Right"),
];

/// How many players RPCS3 has.
const PLAYERS_OF_RPCS3: usize = 7;

/// The file of RPCS3 for what is pressed. A player has one device there, so the keyboard is for
/// when there is no gamepad.
fn rpcs3(keys: &Keys, gamepads: &[String]) -> String {
    // As a text of YAML, which JSON's are too.
    let text = |text: &str| serde_json::Value::from(text).to_string();
    if gamepads.is_empty() {
        let ours = each(&PLAYSTATION_3, keys, |_, key| key.shortcut);
        let ours = ours.map(|(name, key)| format!("    {name}: {}\n", text(&key)));
        return format!(
            "Player 1 Input:\n  Handler: Keyboard\n  Device: Keyboard\n  Config:\n{}\
             \x20   PS Button: \"\"\n  Buddy Device: \"\"\n",
            ours.collect::<String>()
        );
    }
    let mut seen = BTreeMap::new();
    let mut file = String::new();
    for (index, name) in gamepads.iter().take(PLAYERS_OF_RPCS3).enumerate() {
        // Those of the same name are told apart by a number.
        let number = seen
            .entry(name)
            .and_modify(|count| *count += 1)
            .or_insert(1);
        let device = text(&format!("{name} {number}"));
        file += &format!(
            "Player {} Input:\n  Handler: SDL\n  Device: {device}\n  Buddy Device: \"\"\n",
            index + 1
        );
    }
    file
}

/// What SDL calls the places in a mapping, besides sticks.
const FIELDS: [(Control, &str); 16] = [
    (Control::Up, "dpup"),
    (Control::Down, "dpdown"),
    (Control::Left, "dpleft"),
    (Control::Right, "dpright"),
    (Control::South, "a"),
    (Control::East, "b"),
    (Control::West, "x"),
    (Control::North, "y"),
    (Control::LeftShoulder, "leftshoulder"),
    (Control::RightShoulder, "rightshoulder"),
    (Control::LeftTrigger, "lefttrigger"),
    (Control::RightTrigger, "righttrigger"),
    (Control::Start, "start"),
    (Control::Select, "back"),
    (Control::LeftStick, "leftstick"),
    (Control::RightStick, "rightstick"),
];

/// What it calls the axes of sticks, with what moving them back and forth is.
const STICKS: [(&str, Control, Control); 4] = [
    ("leftx", Control::LeftStickLeft, Control::LeftStickRight),
    ("lefty", Control::LeftStickUp, Control::LeftStickDown),
    ("rightx", Control::RightStickLeft, Control::RightStickRight),
    ("righty", Control::RightStickUp, Control::RightStickDown),
];

/// The `mappings` of SDL, but with every place where `buttons` has it. There can be several in
/// one, on lines of their own.
pub(super) fn assigned(mappings: &[String], buttons: &Buttons) -> Vec<String> {
    if *buttons == Buttons::default() {
        return mappings.into();
    }
    let mappings = mappings.iter().flat_map(|mapping| mapping.lines());
    mappings
        .map(|mapping| assigned_in(mapping, buttons))
        .collect()
}

fn assigned_in(mapping: &str, buttons: &Buttons) -> String {
    let mut parts = mapping.splitn(3, ',');
    let (Some(guid), Some(name), Some(fields)) = (parts.next(), parts.next(), parts.next()) else {
        return mapping.into();
    };
    // Where the gamepad itself has each, and what is none of these.
    let mut places: BTreeMap<Control, String> = BTreeMap::new();
    let mut fields_kept = Vec::new();
    for field in fields.split(',').filter(|field| !field.is_empty()) {
        let (to, from) = field.split_once(':').unwrap_or((field, ""));
        let stick = to.trim_start_matches(['-', '+']);
        if let Some((place, _)) = FIELDS.iter().find(|(_, name)| *name == to) {
            places.insert(*place, from.into());
        } else if let Some((_, back, forth)) = STICKS.iter().find(|(name, ..)| *name == stick) {
            match to.chars().next() {
                Some('-') => {
                    places.insert(*back, from.into());
                }
                Some('+') => {
                    places.insert(*forth, from.into());
                }
                _ => {
                    // The whole axis: each direction is half of it, turned around with a `~`.
                    let (axis, signs) = match from.strip_suffix('~') {
                        Some(axis) => (axis, ['+', '-']),
                        None => (from, ['-', '+']),
                    };
                    for (place, sign) in [back, forth].into_iter().zip(signs) {
                        places.insert(*place, format!("{sign}{axis}"));
                    }
                }
            }
        } else {
            fields_kept.push(field.to_string());
        }
    }
    let from = |place: Control| places.get(&buttons.of(place));
    let mut fields = Vec::new();
    for (place, name) in FIELDS {
        fields.extend(from(place).map(|from| format!("{name}:{from}")));
    }
    for (name, back, forth) in STICKS {
        let halves = (from(back), from(forth));
        if let (Some(back), Some(forth)) = halves
            && let Some(axis) = whole(back, forth)
        {
            fields.push(format!("{name}:{axis}"));
            continue;
        }
        fields.extend(halves.0.map(|from| format!("-{name}:{from}")));
        fields.extend(halves.1.map(|from| format!("+{name}:{from}")));
    }
    fields.extend(fields_kept);
    format!("{guid},{name},{},", fields.join(","))
}

/// The whole axis of which these are the halves, if they are.
fn whole(back: &str, forth: &str) -> Option<String> {
    match (back.split_at_checked(1)?, forth.split_at_checked(1)?) {
        (("-", axis), ("+", other)) if axis == other => Some(axis.into()),
        (("+", axis), ("-", other)) if axis == other => Some(format!("{axis}~")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind};
    use std::path::PathBuf;

    use hub_core::System;

    use super::*;

    fn keys(system: System) -> Keys {
        // This and Start change places.
        Keys::usual(system).with(Control::South, Key::Enter)
    }

    /// What is written for the emulator with this `id`, where there `was` something.
    fn written(id: &str, system: System, was: &str, gamepads: &[String]) -> (PathBuf, String) {
        let arguments = ["--no-gui".to_string()];
        let read = |_: &Path| Ok(was.to_string());
        let mut files = Files::new(&read, None);
        let about = (Path::new("/own"), &arguments[..]);
        press(id, about, &keys(system), gamepads, &mut files);
        files.changed().next().unwrap()
    }

    #[test]
    fn only_the_keys_of_the_first_player_are_replaced() {
        let was = "[Main]\nCross = Keyboard/A\n[Pad1]\nType = DualShock2\nCross = SDL-0/A\n\
                   Cross = Keyboard/K\nMacro1 = Keyboard/M\n\n[Pad2]\nCross = Keyboard/B\n";
        for id in ["duckstation", "pcsx2"] {
            let (_, now) = written(id, System::PlayStation2, was, &[]);
            let kept = now.replace(&sony_lines(&now), "");
            assert_eq!(kept, was.replace("Cross = Keyboard/K\n", ""));
            assert!(now.contains("[Pad1]\nUp = Keyboard/T\n"));
            assert!(now.contains("\nCross = Keyboard/Return\n"));
            assert!(now.contains("\nStart = Keyboard/Z\n"));
            // Once more is the same, and what cannot be read is left alone.
            for there in [Some(now), None] {
                let there = |_: &Path| {
                    let there = there.clone();
                    there.ok_or(Error::from(ErrorKind::PermissionDenied))
                };
                let mut files = Files::new(&there, None);
                let about = (Path::new("/own"), &[][..]);
                let keys = keys(System::PlayStation2);
                press(id, about, &keys, &[], &mut files);
                assert_eq!(files.changed().next(), None);
            }
        }
        // Only one of them tells left and right apart.
        let keys = Keys::usual(System::PlayStation).with(Control::Select, Key::RightShift);
        assert!(sony("", &keys, duckstation_key).contains("[Pad1]\nUp ="));
        assert!(sony("", &keys, duckstation_key).contains("Select = Keyboard/RightShift\n"));
        assert!(sony("", &keys, |_, key| key.qt).contains("Select = Keyboard/Shift\n"));
    }

    /// The lines that are Hub's.
    fn sony_lines(file: &str) -> String {
        let (_, after) = file.split_once("DualShock2\n").unwrap_or(("", ""));
        assert!(!after.is_empty());
        let start = file.find("Up = Keyboard/").unwrap();
        let end = file.find("RRight = Keyboard/L\n").unwrap() + "RRight = Keyboard/L\n".len();
        file[start..end].into()
    }

    #[test]
    fn xemu_keeps_the_rest_of_its_settings() {
        let was = "[general]\nshow_welcome = false\n\n\
                   [input.keyboard_controller_scancode_map]\na = 5\n\n[sys]\nmem = 64\n";
        let (path, now) = written("xemu", System::Xbox, was, &[]);
        assert_eq!(path, Path::new("/own/data/xemu/xemu/xemu.toml"));
        assert!(now.starts_with("[general]\nshow_welcome = false\n\n[input."));
        assert!(now.ends_with("guide = 0\n\n[sys]\nmem = 64\n"), "{now}");
        assert!(now.contains("\na = 40\n") && now.contains("\nstart = 29\n"));
        assert!(now.contains("\nlstick_up = 82\n") && !now.contains("a = 5\n"));
        let without = xemu("", &Keys::usual(System::Xbox));
        assert!(
            without.contains(
                "scancode_map]
a = "
            ) || without.contains(
                "scancode_map]
dpad_up = "
            )
        );
        assert!(without.contains(
            "
a = 29
"
        ));
    }

    #[test]
    fn flycast_and_ppsspp_have_each_key_once() {
        let (_, flycast) = written("flycast", System::Dreamcast, "", &[]);
        assert!(flycast.contains(" = 40:btn_a\n"));
        assert!(flycast.contains("bind19 = ") && !flycast.contains("bind20"));
        let codes = flycast.lines().filter(|line| line.starts_with("bind"));
        let mut codes: Vec<_> = codes
            .filter_map(|line| line.split([' ', ':']).nth(2))
            .collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 20);

        let (path, ppsspp) = written("ppsspp", System::PlayStationPortable, "", &[]);
        assert_eq!(path, Path::new("/own/hub-controls.ini"));
        assert!(ppsspp.contains("\nCross = 1-66,10-189\n"));
        assert!(ppsspp.contains("\nPause = 1-111,10-4034\n"));
    }

    #[test]
    fn rpcs3_takes_the_keyboard_only_without_gamepads() {
        let (path, keyboard) = written("rpcs3", System::PlayStation3, "", &[]);
        assert!(path.ends_with("input_configs/global/hub.yml"));
        assert!(keyboard.contains("  Handler: Keyboard\n"));
        assert!(keyboard.contains("    Cross: \"Return\"\n"));
        assert!(keyboard.contains("    PS Button: \"\"\n"));

        let pads = ["A Pad", "B: \"Pad\"", "A Pad"].map(String::from);
        let (_, gamepads) = written("rpcs3", System::PlayStation3, "", &pads);
        assert!(!gamepads.contains("Keyboard"));
        for (player, device) in [(1, "A Pad 1"), (2, "B: \\\"Pad\\\" 1"), (3, "A Pad 2")] {
            let expected =
                format!("Player {player} Input:\n  Handler: SDL\n  Device: \"{device}\"\n");
            assert!(gamepads.contains(&expected), "{gamepads}");
        }
        // With its window it takes no other configuration.
        let about = (Path::new("/own"), &[][..]);
        let nothing = |_: &Path| Err(ErrorKind::NotFound.into());
        let mut files = Files::new(&nothing, None);
        let keys = keys(System::PlayStation3);
        let with_window = press("rpcs3", about, &keys, &[], &mut files);
        assert!(with_window.is_empty() && files.changed().next().is_none());
    }

    #[test]
    fn places_change_in_a_mapping() {
        let mapping = "0300,A Pad,a:b0,b:b1,x:b2,back:b6,start:b7,guide:b8,dpup:h0.1,leftx:a0,\
                       lefty:a1~,righttrigger:a5,platform:Linux,";
        let mappings = [mapping.to_string()];
        assert_eq!(assigned(&mappings, &Buttons::default()), mappings);
        let change = |buttons: Buttons| assigned(&mappings, &buttons).remove(0);
        // The face buttons turn around, and what is no place stays.
        let turned = change(Buttons::default().with(Control::South, Control::East));
        assert!(turned.starts_with("0300,A Pad,dpup:h0.1,a:b1,b:b0,x:b2,"));
        assert!(turned.ends_with(",leftx:a0,lefty:a1~,guide:b8,platform:Linux,"));
        // One half of a stick, which is upside down, and the other stays.
        let up = change(Buttons::default().with(Control::Up, Control::LeftStickUp));
        assert!(up.contains(",dpup:+a1,"), "{up}");
        assert!(up.contains(",-lefty:h0.1,+lefty:-a1,"));
        let trigger = change(Buttons::default().with(Control::South, Control::RightTrigger));
        assert!(trigger.contains(",a:a5,") && trigger.contains(",righttrigger:b0,"));
        // The one that has no button for something passes that on.
        let lacking = change(Buttons::default().with(Control::North, Control::West));
        assert!(lacking.contains(",y:b2,") && !lacking.contains(",x:"));
        // Changing halves back gives the axis again.
        let twice = Buttons::default()
            .with(Control::LeftStickLeft, Control::LeftStickRight)
            .with(Control::Up, Control::Up);
        assert!(change(twice).contains(",leftx:a0~,"));
    }
}
