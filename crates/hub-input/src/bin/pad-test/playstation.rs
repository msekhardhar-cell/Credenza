//! Gamepads of Sony. Their drivers ask them for more than HID has, such as how their sensors are set.

use hub_traits::Control;

use crate::layout::{
    Calls, Layout, Other, POINTER, Part, RX, RY, RZ, X, Y, Z, left_stick, right_stick, trigger,
};
use crate::model::{Held, Model, Press};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    DualShock3,
    DualShock4,
    DualSense,
}

pub struct PlayStation {
    kind: Kind,
    wireless: bool,
    layout: Layout,
    address: [u8; 6],
}

impl PlayStation {
    /// The one with this number among those that are connected.
    pub fn new(kind: Kind, wireless: bool, number: u8) -> Self {
        let layout = layout(kind, wireless);
        Self {
            kind,
            wireless,
            layout,
            address: address(number),
        }
    }
}

/// An address for a radio that no maker has.
pub fn address(number: u8) -> [u8; 6] {
    [2, 0, 0, 0, 0, number]
}

/// The same as BlueZ writes it.
pub fn address_text(number: u8) -> String {
    address(number).map(|byte| format!("{byte:02x}")).join(":")
}

fn control(control: Control) -> Option<Press> {
    Some(Press::Control(control))
}

pub fn layout(kind: Kind, wireless: bool) -> Layout {
    use Control::*;
    // The one of the DualShock 3 has other numbers.
    let buttons = Part::Buttons(vec![
        control(West),
        control(South),
        control(East),
        control(North),
        control(LeftShoulder),
        control(RightShoulder),
        control(LeftTrigger),
        control(RightTrigger),
        control(Select),
        control(Start),
        control(LeftStick),
        control(RightStick),
        Some(Press::Guide),
        // The touchpad.
        None,
    ]);
    let hat = Part::Hat { first: 0, rest: 8 };
    let sticks = [left_stick(X, Y, 8), right_stick(Z, RZ, 8)].concat();
    let triggers = [trigger(RX, 8, LeftTrigger), trigger(RY, 8, RightTrigger)];
    let feature = |id, bytes| Other::Feature { id, bytes };
    let nothing = |bytes| Part::Fixed(vec![0; bytes]);
    // A finger that does not touch.
    let finger = [0x80, 0, 0, 0];

    let (id, parts, others) = match kind {
        Kind::DualShock3 => {
            let buttons = Part::Buttons(vec![
                control(Select),
                control(LeftStick),
                control(RightStick),
                control(Start),
                control(Up),
                control(Right),
                control(Down),
                control(Left),
                control(LeftTrigger),
                control(RightTrigger),
                control(LeftShoulder),
                control(RightShoulder),
                control(North),
                control(East),
                control(South),
                control(West),
                Some(Press::Guide),
            ]);
            let mut parts = vec![Part::Gap(8), buttons, Part::Gap(7), Part::Gap(8)];
            parts.extend(sticks);
            // How hard buttons are pressed, of which the triggers matter, that it is charged and
            // has a cable, and sensors that lie still.
            let mut bytes = vec![0; 39];
            bytes[19..22].copy_from_slice(&[2, 5, 0x10]);
            let pressed = vec![(8, LeftTrigger), (9, RightTrigger)];
            parts.push(Part::Pressures {
                usage: POINTER,
                bytes,
                pressed,
            });
            (
                1,
                parts,
                vec![
                    Other::Output { id: 1, bytes: 48 },
                    feature(0xf2, 16),
                    feature(0xf5, 7),
                ],
            )
        }
        Kind::DualShock4 => {
            let common = [sticks, vec![hat, buttons, Part::Gap(6)], triggers.to_vec()].concat();
            // The time, sensors and a full battery with a cable, then that nothing is touched.
            let mut state = vec![0; 23];
            state[20] = 0x1b;
            if wireless {
                let parts = [
                    vec![Part::Fixed(vec![0xc0, 0])],
                    common,
                    vec![Part::Fixed(state), nothing(43)],
                ];
                let others = vec![
                    Other::Output {
                        id: 0x11,
                        bytes: 77,
                    },
                    feature(0x05, 40),
                    feature(0xa3, 48),
                ];
                (0x11, parts.concat(), others)
            } else {
                let parts = [common, vec![Part::Fixed(state), nothing(31)]];
                let others = vec![
                    Other::Output {
                        id: 0x05,
                        bytes: 31,
                    },
                    feature(0x02, 36),
                    feature(0x12, 15),
                    feature(0xa3, 48),
                ];
                (0x01, parts.concat(), others)
            }
        }
        Kind::DualSense => {
            let mut state = vec![0; 53];
            state[22..26].copy_from_slice(&finger);
            state[26..30].copy_from_slice(&finger);
            // Charging, and full.
            state[42] = 0x2a;
            let tail = vec![nothing(1), hat, buttons, Part::Gap(6), Part::Fixed(state)];
            let common = [sticks, triggers.to_vec(), tail].concat();
            let features = [feature(0x05, 40), feature(0x09, 19), feature(0x20, 63)];
            if wireless {
                let parts = [vec![nothing(1)], common, vec![nothing(13)]];
                let others = [
                    vec![Other::Output {
                        id: 0x31,
                        bytes: 77,
                    }],
                    features.to_vec(),
                ];
                (0x31, parts.concat(), others.concat())
            } else {
                let others = [
                    vec![Other::Output {
                        id: 0x02,
                        bytes: 62,
                    }],
                    features.to_vec(),
                ];
                (0x01, common, others.concat())
            }
        }
    };
    Layout {
        calls_itself: Calls::Gamepad,
        id: Some(id),
        parts,
        others,
    }
}

impl Model for PlayStation {
    fn report(&mut self, held: &Held) -> Vec<u8> {
        let report = self.layout.report(held);
        if self.wireless {
            signed(0xa1, report)
        } else {
            report
        }
    }

    fn feature(&mut self, id: u8) -> Option<Vec<u8>> {
        let size = self.layout.others.iter().find_map(|other| match other {
            Other::Feature { id: known, bytes } if *known == id => Some(usize::from(*bytes)),
            _ => None,
        })?;
        let mut feature = vec![0; size + 1];
        feature[0] = id;
        match (self.kind, id) {
            // The address, from the front or from the back.
            (Kind::DualShock3, 0xf2) => feature[4..10].copy_from_slice(&self.address),
            (Kind::DualShock4, 0x12) | (Kind::DualSense, 0x09) => {
                let mut address = self.address;
                address.reverse();
                feature[1..7].copy_from_slice(&address);
            }
            (Kind::DualShock4, 0x02 | 0x05) | (Kind::DualSense, 0x05) => {
                self.calibration(&mut feature)
            }
            // Versions, which only have to be some.
            (Kind::DualShock4, 0xa3) => {
                feature[35..37].copy_from_slice(&0x4300_u16.to_le_bytes());
                feature[41..43].copy_from_slice(&0x0051_u16.to_le_bytes());
            }
            (Kind::DualSense, 0x20) => {
                feature[24..28].copy_from_slice(&0x0313_u32.to_le_bytes());
                feature[28..32].copy_from_slice(&0x0100_001e_u32.to_le_bytes());
                feature[44..46].copy_from_slice(&0x0224_u16.to_le_bytes());
            }
            _ => {}
        }
        let is_signed = self.wireless && id != 0xa3;
        Some(if is_signed {
            signed(0xa3, feature)
        } else {
            feature
        })
    }
}

impl PlayStation {
    /// What the sensors say when turned at a known speed, and lying on each side.
    fn calibration(&self, feature: &mut [u8]) {
        const TURNED: i16 = 8000;
        const SPEED: i16 = 540;
        const LYING: i16 = 8192;
        // First one way for all three and then the other, or both ways for each.
        let first_one_way = self.kind == Kind::DualShock4 && self.wireless;
        let turned = if first_one_way {
            [1, 1, 1, -1, -1, -1]
        } else {
            [1, -1, 1, -1, 1, -1]
        };
        let numbers = [0; 3].into_iter().chain(turned.map(|way| way * TURNED));
        let numbers = numbers
            .chain([SPEED; 2])
            .chain([1, -1, 1, -1, 1, -1].map(|way| way * LYING));
        for (at, number) in numbers.enumerate() {
            feature[1 + 2 * at..][..2].copy_from_slice(&number.to_le_bytes());
        }
    }
}

/// `data` with its last four bytes telling whether it arrived whole, for a message that begins with `kind`.
fn signed(kind: u8, mut data: Vec<u8>) -> Vec<u8> {
    let end = data.len() - 4;
    let sum = crc32(std::iter::once(kind).chain(data[..end].iter().copied()));
    data[end..].copy_from_slice(&sum.to_le_bytes());
    data
}

fn crc32(bytes: impl Iterator<Item = u8>) -> u32 {
    !bytes.fold(!0, |sum, byte| {
        (0..8).fold(sum ^ u32::from(byte), |sum, _| {
            (sum >> 1) ^ ((sum & 1) * 0xedb8_8320)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_have_the_sizes_that_the_drivers_want() {
        let size = |kind, wireless| {
            PlayStation::new(kind, wireless, 1)
                .report(&Held::default())
                .len()
        };
        assert_eq!(size(Kind::DualShock3, false), 49);
        assert_eq!(
            [false, true].map(|wireless| size(Kind::DualShock4, wireless)),
            [64, 78]
        );
        assert_eq!(
            [false, true].map(|wireless| size(Kind::DualSense, wireless)),
            [64, 78]
        );
    }

    #[test]
    fn features_are_answered_and_signed() {
        assert_eq!(crc32(b"123456789".iter().copied()), 0xcbf4_3926);
        let mut wired = PlayStation::new(Kind::DualSense, false, 7);
        assert_eq!(wired.feature(0x09).unwrap()[..7], [9, 7, 0, 0, 0, 0, 2]);
        assert_eq!(wired.feature(0x33), None);
        let mut wireless = PlayStation::new(Kind::DualShock4, true, 1);
        assert_eq!(wireless.feature(0x05).unwrap().len(), 41);
        assert_ne!(wireless.feature(0x05).unwrap()[37..], [0; 4]);
    }

    #[test]
    fn the_buttons_are_where_the_drivers_look() {
        let mut pad = PlayStation::new(Kind::DualSense, false, 1);
        let mut report = |held: &str| pad.report(&held.parse().unwrap());
        assert_eq!(report("right,south")[8], 0x22);
        assert_eq!(report("select,rightstick")[9], 0x90);
        assert_eq!(report("guide")[10], 1);
        assert_eq!(report("lefttrigger")[5], 0xff);
        let mut old = PlayStation::new(Kind::DualShock3, false, 1);
        let report = old.report(&"left,righttrigger,guide".parse().unwrap());
        assert_eq!(report[2..5], [0x80, 0x02, 0x01]);
        assert_eq!((report[6], report[18], report[19]), (0x80, 0, 0xff));
    }
}
