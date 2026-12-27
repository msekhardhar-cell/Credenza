//! A layout for gamepads that no database has.

/// The buttons of a joystick with their names in SDL's mappings, by how most of those like
/// it are laid out: of the Linux entries in the community database with triggers that are
/// buttons 4 or 6, half have the four main ones like this, and most have the rest.
const LAYOUT: [(&str, u32); 10] = [
    ("a", 1),
    ("b", 2),
    ("x", 0),
    ("y", 3),
    ("leftshoulder", 4),
    ("rightshoulder", 5),
    ("lefttrigger", 6),
    ("righttrigger", 7),
    ("back", 8),
    ("start", 9),
];

/// The D-pad, if it is a hat.
const HAT: &str = "dpup:h0.1,dpright:h0.2,dpdown:h0.4,dpleft:h0.8";
/// The left stick, or a D-pad that is a pair of axes.
const STICK: &str = "leftx:a0,lefty:a1";

/// The part of an SDL mapping that says what is where, for a joystick with so many
/// `buttons`, `axes` and `hats`. Nothing if Hub cannot be used with it: that takes
/// directions and two buttons.
pub(crate) fn guess(buttons: u32, axes: u32, hats: u32) -> Option<String> {
    let mut parts = Vec::new();
    if hats > 0 {
        parts.push(HAT.to_string());
    }
    if axes >= 2 {
        parts.push(STICK.to_string());
    }
    if parts.is_empty() || buttons < 2 {
        return None;
    }
    if buttons < 4 {
        // Those of a NES: B at the left, A at the right.
        parts.push("a:b1,b:b0".into());
    } else {
        let there = LAYOUT.iter().filter(|(_, button)| *button < buttons);
        parts.extend(there.map(|(name, button)| format!("{name}:b{button}")));
    }
    Some(parts.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_joystick_has_is_mapped() {
        let full = guess(12, 5, 1).unwrap();
        assert!(full.starts_with("dpup:h0.1,"));
        assert!(full.contains("leftx:a0") && full.ends_with("back:b8,start:b9"));

        let without_hat = guess(8, 2, 0).unwrap();
        assert!(!without_hat.contains("dpup") && !without_hat.contains("back"));
        assert!(without_hat.contains("lefttrigger:b6"));

        assert!(guess(2, 2, 0).unwrap().ends_with("a:b1,b:b0"));
    }

    #[test]
    fn what_cannot_steer_or_press_is_no_gamepad() {
        assert_eq!(guess(12, 0, 0), None);
        assert_eq!(guess(1, 2, 1), None);
    }
}
