//! What is pressed in RetroArch, for a game and for RetroArch itself (ADR-0051).

use hub_core::{Buttons, GameSettings, Keys, System};
use hub_traits::{Control, Key};

/// For how many players there are buttons.
const PLAYERS: usize = 8;

/// What RetroArch calls what does nothing.
const NOTHING: &str = "nul";

/// What RetroArch does itself: with this key, and with this on a gamepad while Select is held.
/// Ending and restarting take a second press. Select with West and with North is Hub's, for
/// pictures and videos of the screen (ADR-0064).
///
/// No key here can be assigned to a console, and everything else that RetroArch has a key for
/// by default is in [`UNUSED`].
const OWN: &[(&str, &str, Option<Control>)] = &[
    ("exit_emulator", "escape", Some(Control::Start)),
    ("pause_toggle", "f1", Some(Control::South)),
    ("save_state", "f2", Some(Control::RightShoulder)),
    ("load_state", "f4", Some(Control::LeftShoulder)),
    ("reset", "f5", Some(Control::East)),
    ("screenshot", "f8", None),
    ("rewind", "f9", Some(Control::LeftTrigger)),
    ("hold_fast_forward", "f10", Some(Control::RightTrigger)),
    ("disk_next", "f11", Some(Control::Right)),
    // Keys need none.
    ("enable_hotkey", NOTHING, Some(Control::Select)),
];

/// What would have a key otherwise.
const UNUSED: &[&str] = &[
    "menu_toggle",
    "close_content",
    "toggle_fast_forward",
    "toggle_slowmotion",
    "hold_slowmotion",
    "frame_advance",
    "audio_mute",
    "volume_up",
    "volume_down",
    "state_slot_increase",
    "state_slot_decrease",
    "play_replay",
    "record_replay",
    "halt_replay",
    "save_replay_checkpoint",
    "prev_replay_checkpoint",
    "next_replay_checkpoint",
    "replay_slot_increase",
    "replay_slot_decrease",
    "disk_eject_toggle",
    "disk_prev",
    "shader_toggle",
    "shader_hold",
    "shader_next",
    "shader_prev",
    "cheat_toggle",
    "cheat_index_plus",
    "cheat_index_minus",
    "recording_toggle",
    "streaming_toggle",
    "turbo_fire_toggle",
    "grab_mouse_toggle",
    "game_focus_toggle",
    "toggle_fullscreen",
    "desktop_menu_toggle",
    "toggle_vrr_runloop",
    "runahead_toggle",
    "preempt_toggle",
    "fps_toggle",
    "toggle_statistics",
    "ai_service",
    "netplay_ping_toggle",
    "netplay_host_toggle",
    "netplay_game_watch",
    "netplay_player_chat",
    "netplay_fade_chat_toggle",
    "overlay_next",
    "osk_toggle",
];

/// What is pressed, as lines of a configuration, in a game for `system`. The keys are for the
/// first player.
pub(super) fn lines(settings: &GameSettings, system: System) -> Vec<(String, String)> {
    let buttons = settings.buttons.clone().unwrap_or_default();
    let keys = settings.keys.clone();
    let keys = keys.unwrap_or_else(|| Keys::usual(system));
    let mut lines = Vec::new();
    for (name, key, control) in OWN {
        let name = format!("input_{name}");
        lines.push((name.clone(), key.to_string()));
        if let Some(control) = control {
            let (kind, value) = on_gamepad(*control);
            lines.push((format!("{name}_{kind}"), value));
        }
    }
    let unused = UNUSED.iter();
    lines.extend(unused.map(|name| (format!("input_{name}"), NOTHING.into())));
    for player in 1..=PLAYERS {
        lines.extend(player_lines(
            player,
            &buttons,
            (player == 1).then_some(&keys),
        ));
    }
    lines
}

fn player_lines(player: usize, buttons: &Buttons, keys: Option<&Keys>) -> Vec<(String, String)> {
    let mut lines = vec![
        // For the left stick, and only as long as the game does not read it as one.
        (format!("input_player{player}_analog_dpad_mode"), "1".into()),
    ];
    for (place, control) in buttons.iter() {
        let name = format!("input_player{player}_{}", on_console(place));
        let key = keys.map_or(NOTHING.into(), |keys| key_name(keys.of(place)));
        let (kind, value) = on_gamepad(control);
        let other = if kind == "btn" { "axis" } else { "btn" };
        lines.extend([
            (format!("{name}_{kind}"), value),
            (format!("{name}_{other}"), NOTHING.into()),
            (name, key),
        ]);
    }
    lines
}

/// What RetroArch calls this place on the gamepad of a console, which is one of Nintendo.
fn on_console(place: Control) -> &'static str {
    match place {
        Control::Up => "up",
        Control::Down => "down",
        Control::Left => "left",
        Control::Right => "right",
        Control::South => "b",
        Control::East => "a",
        Control::West => "y",
        Control::North => "x",
        Control::LeftShoulder => "l",
        Control::RightShoulder => "r",
        Control::LeftTrigger => "l2",
        Control::RightTrigger => "r2",
        Control::Start => "start",
        Control::Select => "select",
        Control::LeftStick => "l3",
        Control::RightStick => "r3",
        Control::LeftStickUp => "l_y_minus",
        Control::LeftStickDown => "l_y_plus",
        Control::LeftStickLeft => "l_x_minus",
        Control::LeftStickRight => "l_x_plus",
        Control::RightStickUp => "r_y_minus",
        Control::RightStickDown => "r_y_plus",
        Control::RightStickLeft => "r_x_minus",
        Control::RightStickRight => "r_x_plus",
    }
}

/// The button (`btn`) or `axis` that this is among the game controllers of SDL2, and its number.
fn on_gamepad(control: Control) -> (&'static str, String) {
    let (kind, value) = match control {
        Control::South => ("btn", "0"),
        Control::East => ("btn", "1"),
        Control::West => ("btn", "2"),
        Control::North => ("btn", "3"),
        Control::Select => ("btn", "4"),
        Control::Start => ("btn", "6"),
        Control::LeftStick => ("btn", "7"),
        Control::RightStick => ("btn", "8"),
        Control::LeftShoulder => ("btn", "9"),
        Control::RightShoulder => ("btn", "10"),
        Control::Up => ("btn", "11"),
        Control::Down => ("btn", "12"),
        Control::Left => ("btn", "13"),
        Control::Right => ("btn", "14"),
        Control::LeftStickLeft => ("axis", "-0"),
        Control::LeftStickRight => ("axis", "+0"),
        Control::LeftStickUp => ("axis", "-1"),
        Control::LeftStickDown => ("axis", "+1"),
        Control::RightStickLeft => ("axis", "-2"),
        Control::RightStickRight => ("axis", "+2"),
        Control::RightStickUp => ("axis", "-3"),
        Control::RightStickDown => ("axis", "+3"),
        Control::LeftTrigger => ("axis", "+4"),
        Control::RightTrigger => ("axis", "+5"),
    };
    (kind, value.into())
}

/// What RetroArch calls `key`.
fn key_name(key: Key) -> String {
    let name = match key {
        Key::Up => "up",
        Key::Down => "down",
        Key::Left => "left",
        Key::Right => "right",
        Key::Enter => "enter",
        Key::Escape => "escape",
        Key::PageUp => "pageup",
        Key::PageDown => "pagedown",
        Key::Home => "home",
        Key::End => "end",
        Key::Insert => "insert",
        Key::Delete => "del",
        Key::Backspace => "backspace",
        Key::Tab => "tab",
        Key::Space => "space",
        Key::Shift => "shift",
        Key::RightShift => "rshift",
        Key::Ctrl => "ctrl",
        Key::RightCtrl => "rctrl",
        Key::Char('`') => "backquote",
        Key::Char('-') => "minus",
        Key::Char('=') => "equals",
        Key::Char('[') => "leftbracket",
        Key::Char(']') => "rightbracket",
        Key::Char('\\') => "backslash",
        Key::Char(';') => "semicolon",
        Key::Char('\'') => "quote",
        Key::Char(',') => "comma",
        Key::Char('.') => "period",
        Key::Char('/') => "slash",
        Key::Char(char) if char.is_ascii_digit() => return format!("num{char}"),
        Key::Char(char) => return char.into(),
    };
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(lines: &[(String, String)], name: &str) -> String {
        let mut found = lines.iter().filter(|(other, _)| other == name);
        let (_, value) = found.next().expect(name);
        assert_eq!(found.next(), None, "{name} is there once");
        value.clone()
    }

    #[test]
    fn what_is_assigned_is_pressed_for_the_console() {
        let settings = GameSettings {
            // The bottom button and the right trigger change places, as do up and the stick.
            buttons: Some(
                Buttons::default()
                    .with(Control::South, Control::RightTrigger)
                    .with(Control::Up, Control::LeftStickUp),
            ),
            keys: Some(Keys::usual(System::Snes).with(Control::Start, Key::Char('1'))),
            ..GameSettings::default()
        };
        let lines = lines(&settings, System::Snes);
        for (name, expected) in [
            ("b_axis", "+5"),
            ("b_btn", "nul"),
            ("r2_btn", "0"),
            ("r2_axis", "nul"),
            ("up_axis", "-1"),
            ("l_y_minus_btn", "11"),
            ("a_btn", "1"),
        ] {
            for player in [1, 8] {
                let name = format!("input_player{player}_{name}");
                assert_eq!(value(&lines, &name), expected, "{name}");
            }
        }
        assert_eq!(value(&lines, "input_player1_start"), "num1");
        assert_eq!(value(&lines, "input_player1_l3"), "enter");
        assert_eq!(value(&lines, "input_player2_start"), "nul");
        // These are the same whatever is assigned.
        assert_eq!(value(&lines, "input_pause_toggle_btn"), "0");
        assert_eq!(value(&lines, "input_hold_fast_forward_axis"), "+5");
    }

    #[test]
    fn no_key_does_two_things() {
        for system in System::ALL {
            let lines = lines(&GameSettings::default(), system);
            let is_key = |name: &str| {
                let kind = name.rsplit('_').next();
                !matches!(kind, Some("btn" | "axis" | "mode"))
            };
            let keys = lines.iter().filter(|(name, _)| is_key(name));
            let mut keys: Vec<_> = keys.map(|(_, key)| key).collect();
            keys.retain(|key| *key != NOTHING);
            let all = keys.len();
            assert_eq!(all, OWN.len() - 1 + Control::ALL.len());
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), all, "{system:?}");
        }
    }
}
