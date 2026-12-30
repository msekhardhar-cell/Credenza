//! Gamepads of Nintendo for the Switch. Their driver asks each which one it is and how its sticks are set,
//! and gives up if there is no answer.

use std::time::Duration;

use hub_traits::Control::{self, *};

use crate::model::{Held, Model, Press};
use crate::playstation::address;
use crate::xbox::sticks;

/// What there is, by the number with which it says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    JoyConLeft = 0x01,
    JoyConRight = 0x02,
    Pro = 0x03,
    /// One that another maker makes with leave of Nintendo.
    Licensed = 0x06,
    Nes = 0x09,
    Snes = 0x0b,
    N64 = 0x0c,
    MegaDrive = 0x0d,
}

/// The bits of buttons, by what is written on those of a Pro Controller.
const Y: u8 = 0;
const X: u8 = 1;
const B: u8 = 2;
const A: u8 = 3;
const SR_RIGHT: u8 = 4;
const SL_RIGHT: u8 = 5;
const R: u8 = 6;
const ZR: u8 = 7;
const MINUS: u8 = 8;
const PLUS: u8 = 9;
const RIGHT_STICK: u8 = 10;
const LEFT_STICK: u8 = 11;
const HOME: u8 = 12;
const CAPTURE: u8 = 13;
const DOWN: u8 = 16;
const UP: u8 = 17;
const RIGHT: u8 = 18;
const LEFT: u8 = 19;
const SR_LEFT: u8 = 20;
const SL_LEFT: u8 = 21;
const L: u8 = 22;
const ZL: u8 = 23;

const DPAD: [(Control, u8); 4] = [(Up, UP), (Down, DOWN), (Left, LEFT), (Right, RIGHT)];
const LEFT_WAYS: [Control; 4] = [LeftStickUp, LeftStickDown, LeftStickLeft, LeftStickRight];
const RIGHT_WAYS: [Control; 4] = [
    RightStickUp,
    RightStickDown,
    RightStickLeft,
    RightStickRight,
];

impl Kind {
    /// Which control is which of its buttons, by where they are.
    fn buttons(self) -> Vec<(Control, u8)> {
        let own: &[(Control, u8)] = match self {
            // One half alone is held on its side, with the two small buttons on top.
            Self::JoyConLeft => {
                return vec![
                    (South, LEFT),
                    (East, DOWN),
                    (West, UP),
                    (North, RIGHT),
                    (LeftShoulder, SL_LEFT),
                    (RightShoulder, SR_LEFT),
                    (LeftStick, LEFT_STICK),
                    (Start, MINUS),
                ];
            }
            Self::JoyConRight => {
                return vec![
                    (South, A),
                    (East, X),
                    (West, B),
                    (North, Y),
                    (LeftShoulder, SL_RIGHT),
                    (RightShoulder, SR_RIGHT),
                    (LeftStick, RIGHT_STICK),
                    (Start, PLUS),
                ];
            }
            Self::Pro => &[
                (South, B),
                (East, A),
                (West, Y),
                (North, X),
                (LeftShoulder, L),
                (RightShoulder, R),
                (LeftTrigger, ZL),
                (RightTrigger, ZR),
                (Start, PLUS),
                (Select, MINUS),
                (LeftStick, LEFT_STICK),
                (RightStick, RIGHT_STICK),
            ],
            // Two buttons are the other way round than on the one of Nintendo.
            Self::Licensed => &[
                (South, B),
                (East, A),
                (West, X),
                (North, Y),
                (LeftShoulder, L),
                (RightShoulder, R),
                (LeftTrigger, ZL),
                (RightTrigger, ZR),
                (Start, PLUS),
                (Select, MINUS),
                (LeftStick, LEFT_STICK),
                (RightStick, RIGHT_STICK),
            ],
            Self::Nes => &[
                (South, B),
                (East, A),
                (LeftShoulder, L),
                (RightShoulder, R),
                (Start, PLUS),
                (Select, MINUS),
            ],
            Self::Snes => &[
                (South, B),
                (East, A),
                (West, Y),
                (North, X),
                (LeftShoulder, L),
                (RightShoulder, R),
                (LeftTrigger, ZL),
                (RightTrigger, ZR),
                (Start, PLUS),
                (Select, MINUS),
            ],
            // The four yellow buttons are a second stick.
            Self::N64 => &[
                (South, A),
                (East, B),
                (LeftShoulder, L),
                (RightShoulder, R),
                (LeftTrigger, ZL),
                (RightTrigger, LEFT_STICK),
                (Start, PLUS),
                (RightStickUp, Y),
                (RightStickDown, ZR),
                (RightStickLeft, X),
                (RightStickRight, MINUS),
            ],
            // A, B and C, and above them X, Y and Z.
            Self::MegaDrive => &[
                (West, A),
                (South, B),
                (East, R),
                (LeftShoulder, X),
                (North, Y),
                (RightShoulder, L),
                (Start, PLUS),
                (Select, ZR),
            ],
        };
        [&DPAD, own].concat()
    }

    /// What of its sticks there is.
    fn ways(self) -> Vec<Control> {
        match self {
            Self::JoyConLeft | Self::JoyConRight | Self::N64 => LEFT_WAYS.to_vec(),
            Self::Pro | Self::Licensed => [LEFT_WAYS, RIGHT_WAYS].concat(),
            Self::Nes | Self::Snes | Self::MegaDrive => Vec::new(),
        }
    }

    /// The button in the middle. The left half of a pair has none, and the one that takes pictures is used for it.
    fn guide(self) -> Option<u8> {
        match self {
            Self::Nes | Self::Snes => None,
            Self::JoyConLeft => Some(CAPTURE),
            _ => Some(HOME),
        }
    }

    pub fn presses(self) -> Vec<Press> {
        let buttons = self.buttons().into_iter().map(|(control, _)| control);
        let controls = buttons.chain(self.ways()).map(Press::Control);
        controls.chain(self.guide().map(|_| Press::Guide)).collect()
    }
}

pub struct Switch {
    kind: Kind,
    wireless: bool,
    address: [u8; 6],
    held: Held,
    time: u8,
}

/// What it sends, and what it is sent.
const ANSWER: u8 = 0x21;
const STATE: u8 = 0x30;
const USB_ANSWER: u8 = 0x81;
const COMMAND: u8 = 0x01;
const RUMBLE: u8 = 0x10;
const USB_COMMAND: u8 = 0x80;

/// The commands that want more than that they were heard.
const WHO: u8 = 0x02;
const READ_MEMORY: u8 = 0x10;

impl Switch {
    pub fn new(kind: Kind, wireless: bool, number: u8) -> Self {
        Self {
            kind,
            wireless,
            address: address(number),
            held: Held::default(),
            time: 0,
        }
    }

    /// Its reports with their numbers, all of which are only bytes.
    pub fn descriptor(wireless: bool) -> Vec<u8> {
        let bytes = if wireless { 48 } else { 63 };
        // Of a page for its maker, an application.
        let mut descriptor = vec![0x06, 0x00, 0xff, 0x09, 0x01, 0xa1, 0x01];
        descriptor.extend([0x15, 0x00, 0x26, 0xff, 0x00, 0x75, 0x08]);
        let input = [ANSWER, STATE, USB_ANSWER].map(|id| (id, 0x81));
        let output = [COMMAND, RUMBLE, USB_COMMAND].map(|id| (id, 0x91));
        for (id, way) in input.into_iter().chain(output) {
            descriptor.extend([0x85, id, 0x09, id, 0x95, bytes, way, 0x02]);
        }
        descriptor.push(0xc0);
        descriptor
    }

    /// What every report begins with, then `more`.
    fn packet(&mut self, id: u8, more: &[u8]) -> Vec<u8> {
        self.time = self.time.wrapping_add(3);
        let buttons = self.kind.buttons().into_iter();
        let mut bits = buttons
            .filter(|(control, _)| self.held.has(*control))
            .fold(0_u32, |bits, (_, bit)| bits | 1 << bit);
        if let Some(bit) = self.kind.guide()
            && self.held.presses(Press::Guide)
        {
            bits |= 1 << bit;
        }
        // A full battery, and that it is no half of a Joy-Con.
        let mut packet = vec![id, self.time, 0x80];
        packet.extend(&bits.to_le_bytes()[..3]);
        let [x, y, right_x, right_y] = sticks(&self.held);
        let (left, right) = match self.kind {
            // On its side, up is to one side.
            Kind::JoyConLeft => ([y, turned(x)], [0, 0]),
            Kind::JoyConRight => ([0, 0], [turned(y), x]),
            Kind::N64 => ([x, y], [0, 0]),
            _ => ([x, y], [right_x, right_y]),
        };
        packet.extend(twelve_bits(left.map(raw)));
        packet.extend(twelve_bits(right.map(raw)));
        packet.push(0);
        packet.extend(more);
        packet.resize(if self.wireless { 49 } else { 64 }, 0);
        packet
    }

    fn answer(&mut self, command: u8, data: &[u8]) -> Vec<u8> {
        let mut answer = vec![0x80, command];
        match command {
            WHO => {
                answer.extend([4, 0x21, self.kind as u8, 2]);
                answer.extend(self.address);
                answer.extend([1, 1]);
            }
            READ_MEMORY => {
                let [a, b, _, _, size, ..] = *data else {
                    return Vec::new();
                };
                answer.extend([a, b, 0, 0, size]);
                answer.extend(memory(u16::from_le_bytes([a, b]), size.into()));
            }
            _ => {}
        }
        self.packet(ANSWER, &answer)
    }
}

/// The middle of a stick, and how far it goes.
const MIDDLE: u16 = 2048;
const REACH: u16 = 1536;

fn turned(value: i16) -> i16 {
    value.checked_neg().unwrap_or(i16::MAX)
}

fn raw(value: i16) -> u16 {
    match value {
        0 => MIDDLE,
        1.. => MIDDLE + REACH,
        _ => MIDDLE - REACH,
    }
}

fn twelve_bits([x, y]: [u16; 2]) -> [u8; 3] {
    let [low, middle, high, _] = (u32::from(x) | u32::from(y) << 12).to_le_bytes();
    [low, middle, high]
}

/// What its maker wrote down: how the sticks and sensors are set. Else there is nothing, such as from a user.
fn memory(at: u16, size: usize) -> Vec<u8> {
    let [middle, reach] = [MIDDLE, REACH].map(|value| twelve_bits([value; 2]));
    let mut data = match at {
        0x603d => [reach, middle, reach].concat(),
        0x6046 => [middle, reach, reach].concat(),
        0x6020 => {
            let sensors: [(i16, usize); 4] = [(0, 3), (0x4000, 3), (0, 3), (0x343b, 3)];
            let values = sensors.map(|(value, times)| value.to_le_bytes().repeat(times));
            values.concat()
        }
        _ => Vec::new(),
    };
    data.resize(size, 0xff);
    data
}

impl Model for Switch {
    fn report(&mut self, held: &Held) -> Vec<u8> {
        self.held = held.clone();
        self.packet(STATE, &[])
    }

    fn told(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        match *data {
            // The last of these, that it goes on for ever by USB, has no answer.
            [USB_COMMAND, command @ 1..=3, ..] if !self.wireless => {
                let mut answer = vec![USB_ANSWER, command];
                answer.resize(64, 0);
                vec![answer]
            }
            [COMMAND, _, _, _, _, _, _, _, _, _, command, ref data @ ..] => {
                vec![self.answer(command, data)]
            }
            _ => Vec::new(),
        }
    }

    /// The driver only speaks to one by Bluetooth whose reports come as slowly as those of real ones.
    fn pace(&self) -> Duration {
        Duration::from_millis(12)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_which_one_it_is_and_how_its_sticks_are_set() {
        let mut pad = Switch::new(Kind::Snes, true, 7);
        let mut command = vec![COMMAND, 0, 0, 0, 0, 0, 0, 0, 0, 0, WHO];
        let answer = &pad.told(&command)[0];
        assert_eq!((answer.len(), answer[0], answer[14]), (49, ANSWER, WHO));
        assert_eq!((answer[17], answer[24]), (0x0b, 7));

        command[10] = READ_MEMORY;
        command.extend([0x3d, 0x60, 0, 0, 9]);
        let answer = &pad.told(&command)[0];
        assert_eq!(answer[20..29], [0, 6, 0x60, 0, 8, 0x80, 0, 6, 0x60]);
    }

    #[test]
    fn half_of_a_pair_is_held_on_its_side() {
        let mut pad = Switch::new(Kind::JoyConLeft, true, 1);
        let report = pad.report(&"south,leftstickup".parse().unwrap());
        assert_eq!(report[3..6], [0, 0, 1 << 3]);
        assert_eq!(report[6..9], twelve_bits([MIDDLE + REACH, MIDDLE]));
    }
}
