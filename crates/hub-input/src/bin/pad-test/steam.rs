//! The Steam Controller of 2015, by cable. Its driver asks it for its number and some settings, by one
//! report that is written and read.

use hub_traits::Control::*;

use crate::model::{Held, Model, Press};
use crate::xbox::{bits, pulled, sticks};

/// Everything is in reports of this many bytes, without a number.
const SIZE: usize = 64;

const SERIAL: u8 = 0xae;
const SETTINGS: u8 = 0x83;

#[derive(Default)]
pub struct Steam {
    /// What it was asked last.
    asked: u8,
    time: u32,
}

impl Steam {
    pub fn descriptor() -> Vec<u8> {
        let mut descriptor = vec![0x06, 0x00, 0xff, 0x09, 0x01, 0xa1, 0x01];
        descriptor.extend([0x15, 0x00, 0x26, 0xff, 0x00, 0x75, 0x08, 0x95, 64]);
        descriptor.extend([0x09, 0x01, 0x81, 0x02, 0x09, 0x01, 0xb1, 0x02, 0xc0]);
        descriptor
    }
}

impl Model for Steam {
    fn report(&mut self, held: &Held) -> Vec<u8> {
        self.time = self.time.wrapping_add(1);
        let control = |control| Some(Press::Control(control));
        let first = [
            control(RightTrigger),
            control(LeftTrigger),
            control(RightShoulder),
            control(LeftShoulder),
            control(North),
            control(East),
            control(West),
            control(South),
        ];
        let second = [
            control(Up),
            control(Right),
            control(Left),
            control(Down),
            control(Select),
            Some(Press::Guide),
            control(Start),
            None,
        ];
        let third = [
            None,
            None,
            control(RightStick),
            None,
            None,
            None,
            control(LeftStick),
            None,
        ];
        let [first, second, mut third] = [first, second, third].map(|names| bits(held, names));
        let [mut x, mut y, right_x, right_y] = sticks(held);
        // Its D-pad is the left one of the places to touch, which has the stick's place in the report.
        let across = i16::from(held.has(Right)) - i16::from(held.has(Left));
        let up = i16::from(held.has(Up)) - i16::from(held.has(Down));
        if (across, up) != (0, 0) {
            third |= 1 << 3;
            (x, y) = (across * 30_000, up * 30_000);
        }

        let mut report = vec![1, 0, 1, 60];
        report.extend(self.time.to_le_bytes());
        report.extend([first, second, third]);
        report.extend([LeftTrigger, RightTrigger].map(|control| pulled(held, control)));
        report.extend([0; 3]);
        report.extend(
            [x, y, right_x, right_y]
                .into_iter()
                .flat_map(i16::to_le_bytes),
        );
        report.resize(SIZE, 0);
        report
    }

    fn told(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        self.asked = data.first().copied().unwrap_or(0);
        Vec::new()
    }

    fn feature(&mut self, _id: u8) -> Option<Vec<u8>> {
        let mut answer = match self.asked {
            SERIAL => [&[SERIAL, 0x15, 1], &b"FXA9000000001"[..]].concat(),
            // One setting that nobody asks for.
            SETTINGS => vec![SETTINGS, 5, 0, 0, 0, 0, 0],
            other => vec![other, 0],
        };
        answer.resize(SIZE, 0);
        Some(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_answers_what_it_was_asked() {
        let mut pad = Steam::default();
        pad.told(&[SERIAL, 0x15, 1]);
        let answer = pad.feature(0).unwrap();
        assert_eq!(
            (answer.len(), &answer[..4]),
            (64, &[SERIAL, 0x15, 1, b'F'][..])
        );
    }

    #[test]
    fn its_dpad_is_a_place_to_touch() {
        let report = Steam::default().report(&"left".parse().unwrap());
        assert_eq!((report[9], report[10]), (1 << 2, 1 << 3));
        assert_eq!(report[16..18], (-30_000_i16).to_le_bytes());
    }
}
