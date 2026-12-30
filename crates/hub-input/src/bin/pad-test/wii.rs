//! Gamepads of the Wii and Wii U. Their driver reads from the memory of a Wii Remote what is plugged into it;
//! the one of the Wii U says that it is such a remote, with a gamepad in it for ever.

use std::time::Duration;

use hub_traits::Control::*;

use crate::model::{Held, Model, Press};
use crate::xbox::{bits, sticks};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The remote alone, held on its side or not.
    Remote,
    /// A Classic Controller, which is plugged into a remote.
    Classic,
    /// The gamepad of the Wii U.
    Pro,
}

impl Kind {
    pub fn presses(self) -> Vec<Press> {
        let missing = |press: &Press| match self {
            Self::Remote => {
                let has = [
                    Up, Down, Left, Right, South, East, West, North, Start, Select,
                ];
                *press != Press::Guide && !has.iter().any(|has| *press == Press::Control(*has))
            }
            Self::Classic => [LeftStick, RightStick]
                .iter()
                .any(|stick| *press == Press::Control(*stick)),
            Self::Pro => false,
        };
        Press::all().filter(|press| !missing(press)).collect()
    }
}

pub struct Wii {
    kind: Kind,
    /// What its reports are made of, by the number that the driver asked for.
    mode: u8,
    held: Held,
}

/// What it sends.
const STATUS: u8 = 0x20;
const DATA: u8 = 0x21;
const DONE: u8 = 0x22;
/// What it is sent.
const LEDS: u8 = 0x11;
const MODE: u8 = 0x12;
const ASK_STATUS: u8 = 0x15;
const WRITE: u8 = 0x16;
const READ: u8 = 0x17;

/// How many bytes follow the number of each report.
const SENT: [(u8, u8); 14] = [
    (STATUS, 6),
    (DATA, 21),
    (DONE, 4),
    (0x30, 2),
    (0x31, 5),
    (0x32, 10),
    (0x33, 17),
    (0x34, 21),
    (0x35, 21),
    (0x36, 21),
    (0x37, 21),
    (0x3d, 21),
    (0x3e, 21),
    (0x3f, 21),
];
/// Where it is in the memory what is plugged in.
const PLUGGED_IN: [u8; 3] = [0xa4, 0x00, 0xfa];
const NOTHING_THERE: u8 = 7;

impl Wii {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            mode: 0x30,
            held: Held::default(),
        }
    }

    pub fn descriptor() -> Vec<u8> {
        // As the real ones: a gamepad whose reports are only bytes.
        let mut descriptor = vec![0x05, 0x01, 0x09, 0x05, 0xa1, 0x01];
        descriptor.extend([0x06, 0x00, 0xff, 0x09, 0x01]);
        descriptor.extend([0x15, 0x00, 0x26, 0xff, 0x00, 0x75, 0x08]);
        for (id, bytes) in SENT {
            descriptor.extend([0x85, id, 0x95, bytes, 0x09, 0x01, 0x81, 0x00]);
        }
        for id in 0x10..=0x1a {
            descriptor.extend([0x85, id, 0x95, 21, 0x09, 0x01, 0x91, 0x00]);
        }
        descriptor.push(0xc0);
        descriptor
    }

    /// The buttons of the remote, which stand at the front of nearly everything.
    fn buttons(&self) -> [u8; 2] {
        if self.kind != Kind::Remote {
            return [0; 2];
        }
        let control = |control| Some(Press::Control(control));
        let first = [
            control(Left),
            control(Right),
            control(Down),
            control(Up),
            control(Start),
            None,
            None,
            None,
        ];
        let second = [
            control(North),
            control(West),
            control(South),
            control(East),
            control(Select),
            None,
            None,
            Some(Press::Guide),
        ];
        [first, second].map(|names| bits(&self.held, names))
    }

    /// What is plugged in says this.
    fn plugged_in(&self) -> Vec<u8> {
        let control = |control| Some(Press::Control(control));
        let first = [
            None,
            control(RightShoulder),
            control(Start),
            Some(Press::Guide),
            control(Select),
            control(LeftShoulder),
            control(Down),
            control(Right),
        ];
        let second = [
            control(Up),
            control(Left),
            control(RightTrigger),
            control(North),
            control(East),
            control(West),
            control(South),
            control(LeftTrigger),
        ];
        // What is held is 0.
        let [first, second] = [first, second].map(|names| !bits(&self.held, names));
        let axes = sticks(&self.held);
        match self.kind {
            Kind::Remote => Vec::new(),
            Kind::Classic => {
                let [x, y, right_x, right_y] = axes.map(|value| match value {
                    0 => 32_u8,
                    1.. => 58,
                    _ => 6,
                });
                // The right one has a bit less, and is spread over the first bytes.
                let (right_x, right_y) = (right_x / 2, right_y / 2);
                vec![
                    (right_x & 0x18) << 3 | x,
                    (right_x & 0x06) << 5 | y,
                    (right_x & 0x01) << 7 | right_y,
                    0,
                    first,
                    second,
                    0,
                    0,
                ]
            }
            Kind::Pro => {
                let [x, y, right_x, right_y] = axes.map(|value| match value {
                    0 => 0x800_u16,
                    1.. => 0xc00,
                    _ => 0x400,
                });
                let mut bytes: Vec<u8> = [x, right_x, y, right_y]
                    .into_iter()
                    .flat_map(u16::to_le_bytes)
                    .collect();
                // The last has the sticks when they are pressed, a full battery and no cable.
                let clicks = [control(RightStick), control(LeftStick)];
                let clicks = [clicks.as_slice(), &[None; 6]].concat();
                let clicks = clicks.try_into().unwrap_or([None; 8]);
                bytes.extend([first, second, 0xcf & !bits(&self.held, clicks)]);
                bytes
            }
        }
    }

    fn packet(&self, id: u8, data: &[u8]) -> Vec<u8> {
        let mut packet = vec![id];
        packet.extend(self.buttons());
        packet.extend(data);
        let known = SENT.iter().find(|(known, _)| *known == id);
        packet.resize(1 + known.map_or(21, |(_, bytes)| usize::from(*bytes)), 0);
        packet
    }

    fn read(&self, at: [u8; 3], size: u8) -> Vec<u8> {
        let [_, middle, low] = at;
        let there = match self.kind {
            _ if at != PLUGGED_IN => None,
            Kind::Remote => None,
            Kind::Classic => Some([0, 0, 0xa4, 0x20, 1, 1]),
            Kind::Pro => Some([0, 0, 0xa4, 0x20, 1, 0x20]),
        };
        let about = size.saturating_sub(1).min(15) << 4;
        let error = if there.is_some() { 0 } else { NOTHING_THERE };
        let mut answer = vec![about | error, middle, low];
        answer.extend(there.into_iter().flatten());
        self.packet(DATA, &answer)
    }
}

impl Model for Wii {
    fn report(&mut self, held: &Held) -> Vec<u8> {
        self.held = held.clone();
        let plugged_in = self.plugged_in();
        // Before it are sensors that lie still, and what the camera sees, which is nothing.
        let (level, dark) = ([0x80, 0x80, 0x9a], [0xff; 12]);
        let data = match self.mode {
            0x31 => level.to_vec(),
            0x32 | 0x34 => plugged_in,
            0x33 => [&level[..], &dark].concat(),
            0x35 => [&level[..], &plugged_in].concat(),
            0x36 => [&dark[..10], &plugged_in].concat(),
            0x37 => [&level[..], &dark[..10], &plugged_in].concat(),
            _ => Vec::new(),
        };
        self.packet(self.mode, &data)
    }

    fn told(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        match *data {
            [MODE, _, mode @ 0x30..=0x37, ..] => self.mode = mode,
            [ASK_STATUS, ..] => {
                let plugged_in = if self.kind == Kind::Remote { 0 } else { 2 };
                return vec![self.packet(STATUS, &[plugged_in, 0, 0, 0xc0])];
            }
            [WRITE, ..] => return vec![self.packet(DONE, &[WRITE, 0])],
            [READ, _, high, middle, low, _, size, ..] => {
                return vec![self.read([high, middle, low], size)];
            }
            // What it feels like and shines with.
            [LEDS, ..] => {}
            _ => {}
        }
        Vec::new()
    }

    fn pace(&self) -> Duration {
        Duration::from_millis(10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_what_is_plugged_in() {
        let read = [READ, 4, 0xa4, 0, 0xfa, 0, 6];
        let mut pad = Wii::new(Kind::Pro);
        let answer = &pad.told(&read)[0];
        assert_eq!(answer[3..12], [0x50, 0, 0xfa, 0, 0, 0xa4, 0x20, 1, 0x20]);
        assert_eq!(Wii::new(Kind::Remote).told(&read)[0][3] & 0x0f, 7);
        assert_eq!(pad.told(&[ASK_STATUS, 0])[0][3], 2);
    }

    #[test]
    fn reports_are_as_the_driver_asked() {
        let mut pad = Wii::new(Kind::Pro);
        pad.told(&[MODE, 0, 0x34]);
        let report = pad.report(&"south,rightstick,leftstickup".parse().unwrap());
        assert_eq!((report[0], report.len()), (0x34, 22));
        assert_eq!(report[7..9], [0, 0x0c]);
        assert_eq!(report[11..14], [0xff, 0xbf, 0xce]);

        let mut remote = Wii::new(Kind::Remote);
        let held = "left,guide".parse().unwrap();
        assert_eq!(remote.report(&held), [0x30, 1, 0x80]);
    }
}
