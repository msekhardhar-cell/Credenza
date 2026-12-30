//! Gamepads that are spoken to as those of the Xbox, which is no HID.

use hub_traits::Control::{self, *};

use crate::model::{Held, Model, Press};

/// The generations, which have nothing in common.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// That of 2001.
    First,
    /// The Xbox 360, wired. Also what most gamepads for a PC do.
    Of360,
    /// Its receiver, with one gamepad that is turned on.
    Wireless360,
    One,
    /// As the one before, with another button and longer reports.
    Series,
}

impl Kind {
    /// The interface by which the driver knows it.
    pub fn interface(self) -> [u8; 3] {
        match self {
            Self::First => [b'X', b'B', 0],
            Self::Of360 => [0xff, 0x5d, 0x01],
            Self::Wireless360 => [0xff, 0x5d, 0x81],
            Self::One | Self::Series => [0xff, 0x47, 0xd0],
        }
    }

    /// What the device as such says that it is. The first leaves that to its interface, which else does not count.
    pub fn device_class(self) -> [u8; 3] {
        if self == Self::First {
            [0; 3]
        } else {
            [0xff; 3]
        }
    }

    pub fn presses(self) -> impl Iterator<Item = Press> {
        Press::all().filter(move |press| self != Self::First || *press != Press::Guide)
    }

    pub fn model(self) -> Box<dyn Model> {
        match self {
            Self::First => Box::new(First),
            Self::Of360 => Box::new(Xbox360 { wireless: false }),
            Self::Wireless360 => Box::new(Xbox360 { wireless: true }),
            Self::One => Box::new(XboxOne::new(18)),
            Self::Series => Box::new(XboxOne::new(48)),
        }
    }
}

struct First;

impl Model for First {
    fn report(&mut self, held: &Held) -> Vec<u8> {
        let mut report = vec![0, 20, bits(held, FIRST.map(Some)), 0];
        // The last two are the small ones, black and white, which are where others have shoulders.
        let hard = [
            South,
            East,
            West,
            North,
            RightShoulder,
            LeftShoulder,
            LeftTrigger,
            RightTrigger,
        ];
        report.extend(hard.map(|control| pulled(held, control)));
        report.extend(sticks(held).into_iter().flat_map(i16::to_le_bytes));
        report
    }
}

struct Xbox360 {
    wireless: bool,
}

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
        // That something is pressed on a gamepad which is turned on.
        let mut report = if self.wireless {
            vec![0, 1, 0, 0xf0]
        } else {
            Vec::new()
        };
        let size = report.len() + 20;
        report.extend([0, 20, bits(held, FIRST.map(Some)), bits(held, SECOND)]);
        report.extend([LeftTrigger, RightTrigger].map(|control| pulled(held, control)));
        report.extend(sticks(held).into_iter().flat_map(i16::to_le_bytes));
        report.resize(size, 0);
        report
    }

    fn told(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        // The receiver is asked whether there is a gamepad, and says that there is.
        let asked = self.wireless && data.starts_with(&[8, 0, 0x0f, 0xc0]);
        if asked {
            vec![vec![8, 0x80]]
        } else {
            Vec::new()
        }
    }
}

/// The Xbox One and Series, which are spoken to by a protocol of their own (GIP).
struct XboxOne {
    /// How long its report is.
    size: usize,
    /// Whether it was turned on: before that it says nothing.
    on: bool,
    number: u8,
    /// Whether the button in the middle was pressed at last, and the number of the report about it that was not
    /// heard yet. Until then there is no other.
    guide: bool,
    unheard: Option<u8>,
}

const ACK: u8 = 0x01;
const ANNOUNCE: u8 = 0x02;
const POWER: u8 = 0x05;
const GUIDE: u8 = 0x07;
const INPUT: u8 = 0x20;
/// That it is about the gamepad itself, and that an answer is wanted.
const INTERNAL: u8 = 0x20;
const ANSWER: u8 = 0x10;

impl XboxOne {
    fn new(size: usize) -> Self {
        Self {
            size,
            on: false,
            number: 0,
            guide: false,
            unheard: None,
        }
    }

    fn packet(&mut self, command: u8, about: u8, data: &[u8]) -> Vec<u8> {
        self.number = self.number.checked_add(1).unwrap_or(1);
        let mut packet = vec![
            command,
            about,
            self.number,
            u8::try_from(data.len()).unwrap_or(0),
        ];
        packet.extend(data);
        packet
    }
}

impl Model for XboxOne {
    fn report(&mut self, held: &Held) -> Vec<u8> {
        let [first, second] = [
            [
                None,
                None,
                Some(Start),
                Some(Select),
                Some(South),
                Some(East),
                Some(West),
                Some(North),
            ],
            [
                Up,
                Down,
                Left,
                Right,
                LeftShoulder,
                RightShoulder,
                LeftStick,
                RightStick,
            ]
            .map(Some),
        ];
        let bits =
            [first, second].map(|byte| bits(held, byte.map(|control| control.map(Press::Control))));
        let mut data = bits.to_vec();
        for trigger in [LeftTrigger, RightTrigger] {
            // Of ten bits.
            let at: u16 = if held.has(trigger) { 1023 } else { 0 };
            data.extend(at.to_le_bytes());
        }
        data.extend(sticks(held).into_iter().flat_map(i16::to_le_bytes));
        data.resize(self.size - 4, 0);
        self.packet(INPUT, 0, &data)
    }

    fn changed(&mut self, held: &Held) -> Vec<Vec<u8>> {
        if !self.on {
            return Vec::new();
        }
        let guide = held.presses(Press::Guide);
        if guide == self.guide {
            return vec![self.report(held)];
        }
        if self.unheard.is_some() {
            return Vec::new();
        }
        self.guide = guide;
        let packet = self.packet(GUIDE, ANSWER | INTERNAL, &[u8::from(guide), 0x5b]);
        self.unheard = Some(self.number);
        vec![packet]
    }

    fn told(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        match *data {
            [POWER, INTERNAL, _, 1, 0, ..] => self.on = true,
            [ACK, INTERNAL, number, _, _, GUIDE, ..] if self.unheard == Some(number) => {
                self.unheard = None
            }
            _ => {}
        }
        Vec::new()
    }

    fn connected(&mut self) -> Vec<Vec<u8>> {
        vec![self.packet(ANNOUNCE, INTERNAL, &[0; 28])]
    }
}

/// The `presses` that are held, from the lowest bit on.
pub fn bits(held: &Held, presses: [Option<Press>; 8]) -> u8 {
    let pressed = presses.map(|press| press.is_some_and(|press| held.presses(press)));
    pressed
        .iter()
        .rev()
        .fold(0, |bits, pressed| bits << 1 | u8::from(*pressed))
}

pub fn pulled(held: &Held, trigger: Control) -> u8 {
    if held.has(trigger) { u8::MAX } else { 0 }
}

/// Both sticks: across, and up.
pub fn sticks(held: &Held) -> [i16; 4] {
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

    fn held(names: &str) -> Held {
        names.parse().unwrap()
    }

    #[test]
    fn what_is_held_is_where_the_driver_looks() {
        let mut pad = Xbox360 { wireless: false };
        assert_eq!(
            pad.report(&held(""))[..],
            [[0, 20].as_slice(), &[0; 18]].concat()
        );
        assert_eq!(pad.report(&held("up,rightstick"))[2], 0x81);
        assert_eq!(pad.report(&held("leftshoulder,guide,north"))[3], 0x85);
        assert_eq!(pad.report(&held("righttrigger"))[4..6], [0, 0xff]);
        assert_eq!(
            pad.report(&held("leftstickup,leftstickleft"))[6..10],
            [0, 0x80, 0xff, 0x7f]
        );
        assert_eq!(
            First.report(&held("west,lefttrigger"))[4..12],
            [0, 0, 0xff, 0, 0, 0, 0xff, 0]
        );
        assert_eq!(First.report(&held("")).len(), 20);
    }

    #[test]
    fn an_xbox_one_waits_to_be_turned_on_and_heard() {
        let mut pad = XboxOne::new(18);
        assert!(pad.changed(&held("south")).is_empty());
        pad.told(&[POWER, INTERNAL, 1, 1, 0]);
        let report = &pad.changed(&held("south"))[0];
        assert_eq!((report[0], report.len(), report[4]), (INPUT, 18, 0x10));

        let pressed = pad.changed(&held("guide"));
        assert_eq!(pressed[0][..2], [GUIDE, ANSWER | INTERNAL]);
        assert!(
            pad.changed(&held("")).is_empty(),
            "nobody heard of the first"
        );
        pad.told(&[ACK, INTERNAL, pressed[0][2], 9, 0, GUIDE, INTERNAL, 2]);
        assert_eq!(pad.changed(&held(""))[0][4], 0);
    }

    #[test]
    fn a_receiver_says_that_there_is_a_gamepad() {
        let mut pad = Xbox360 { wireless: true };
        assert_eq!(pad.told(&[8, 0, 0x0f, 0xc0, 0]), [[8, 0x80]]);
        assert_eq!(pad.report(&held("up"))[..7], [0, 1, 0, 0xf0, 0, 20, 1]);
    }
}
