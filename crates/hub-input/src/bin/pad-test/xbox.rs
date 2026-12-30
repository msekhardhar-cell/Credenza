//! Gamepads that are spoken to as those of the Xbox, which is no HID.

use hub_traits::Control;

use crate::model::{Held, Model, Press};

/// The Xbox 360, wired. Also what most gamepads for a PC do.
pub struct Xbox360;

/// The interface by which its driver knows one.
pub const XBOX_360: [u8; 3] = [0xff, 0x5d, 0x01];

const FIRST: [Press; 8] = [
    Press::Control(Control::Up),
    Press::Control(Control::Down),
    Press::Control(Control::Left),
    Press::Control(Control::Right),
    Press::Control(Control::Start),
    Press::Control(Control::Select),
    Press::Control(Control::LeftStick),
    Press::Control(Control::RightStick),
];
const SECOND: [Option<Press>; 8] = [
    Some(Press::Control(Control::LeftShoulder)),
    Some(Press::Control(Control::RightShoulder)),
    Some(Press::Guide),
    None,
    Some(Press::Control(Control::South)),
    Some(Press::Control(Control::East)),
    Some(Press::Control(Control::West)),
    Some(Press::Control(Control::North)),
];

impl Model for Xbox360 {
    fn report(&mut self, held: &Held) -> Vec<u8> {
        let mut report = vec![0, 20, bits(held, FIRST.map(Some)), bits(held, SECOND)];
        report.extend(
            [Control::LeftTrigger, Control::RightTrigger].map(|control| pulled(held, control)),
        );
        report.extend(sticks(held).into_iter().flat_map(i16::to_le_bytes));
        report.resize(20, 0);
        report
    }
}

/// The `presses` that are held, from the lowest bit on.
fn bits(held: &Held, presses: [Option<Press>; 8]) -> u8 {
    let pressed = presses.map(|press| press.is_some_and(|press| held.presses(press)));
    pressed
        .iter()
        .rev()
        .fold(0, |bits, pressed| bits << 1 | u8::from(*pressed))
}

fn pulled(held: &Held, trigger: Control) -> u8 {
    if held.has(trigger) { u8::MAX } else { 0 }
}

/// Both sticks: across, and up.
fn sticks(held: &Held) -> [i16; 4] {
    let axis = |back, forth| match (held.has(back), held.has(forth)) {
        (true, _) => i16::MIN,
        (_, true) => i16::MAX,
        _ => 0,
    };
    [
        axis(Control::LeftStickLeft, Control::LeftStickRight),
        axis(Control::LeftStickDown, Control::LeftStickUp),
        axis(Control::RightStickLeft, Control::RightStickRight),
        axis(Control::RightStickDown, Control::RightStickUp),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_held_is_where_the_driver_looks() {
        let report = |held: &str| Xbox360.report(&held.parse().unwrap());
        assert_eq!(report("")[..], [[0, 20].as_slice(), &[0; 18]].concat());
        assert_eq!(report("up,rightstick")[2], 0x81);
        assert_eq!(report("leftshoulder,guide,north")[3], 0x85);
        assert_eq!(report("righttrigger")[4..6], [0, 0xff]);
        assert_eq!(
            report("leftstickup,leftstickleft")[6..10],
            [0, 0x80, 0xff, 0x7f]
        );
    }
}
