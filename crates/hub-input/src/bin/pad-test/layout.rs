//! What the reports of a HID gamepad look like. From one description come the reports and the
//! descriptor in which the gamepad tells of them.

use hub_traits::Control;

use crate::model::{Held, Press};

/// The usages of axes, with their page.
pub const X: u32 = 0x01_0030;
pub const Y: u32 = 0x01_0031;
pub const Z: u32 = 0x01_0032;
pub const RX: u32 = 0x01_0033;
pub const RY: u32 = 0x01_0034;
pub const RZ: u32 = 0x01_0035;
pub const ACCELERATOR: u32 = 0x02_00c4;
pub const BRAKE: u32 = 0x02_00c5;
/// Buttons that the kernel takes for keys.
pub const MENU: u32 = 0x01_0085;
pub const HOME: u32 = 0x0c_0223;
pub const BACK: u32 = 0x0c_0224;
pub const POINTER: u32 = 0x01_0001;

const BUTTON_PAGE: u32 = 0x09;

/// One thing after another in a report.
#[derive(Debug, Clone)]
pub enum Part {
    /// An axis with so many bits. One without a `back` is a trigger, which rests at 0.
    Axis {
        usage: u32,
        bits: u8,
        back: Option<Control>,
        forth: Control,
    },
    /// An axis that stays in the middle, whatever is held.
    Idle { usage: u32, bits: u8 },
    /// Eight directions in four bits, clockwise from `first`, which is up.
    Hat { first: u8, rest: u8 },
    /// Buttons of one bit each, by their numbers from 1. `None` is one that nobody knows.
    Buttons(Vec<Option<Press>>),
    /// One button by its usage.
    Button { usage: u32, press: Option<Press> },
    /// So many bits that say nothing.
    Gap(u8),
    /// Bytes that always are the same.
    Fixed(Vec<u8>),
    /// Bytes on one usage, some of which say how hard something is pressed.
    Pressures {
        usage: u32,
        bytes: Vec<u8>,
        pressed: Vec<(usize, Control)>,
    },
}

/// The left stick on two axes, each with so many bits.
pub fn left_stick(x: u32, y: u32, bits: u8) -> [Part; 2] {
    stick(
        x,
        y,
        bits,
        [
            Control::LeftStickLeft,
            Control::LeftStickRight,
            Control::LeftStickUp,
            Control::LeftStickDown,
        ],
    )
}

/// The right one.
pub fn right_stick(x: u32, y: u32, bits: u8) -> [Part; 2] {
    stick(
        x,
        y,
        bits,
        [
            Control::RightStickLeft,
            Control::RightStickRight,
            Control::RightStickUp,
            Control::RightStickDown,
        ],
    )
}

fn stick(x: u32, y: u32, bits: u8, [left, right, up, down]: [Control; 4]) -> [Part; 2] {
    let axis = |usage, back, forth| Part::Axis {
        usage,
        bits,
        back: Some(back),
        forth,
    };
    [axis(x, left, right), axis(y, up, down)]
}

pub fn trigger(usage: u32, bits: u8, control: Control) -> Part {
    Part::Axis {
        usage,
        bits,
        back: None,
        forth: control,
    }
}

/// Something else that is sent or asked for, only by its size.
#[derive(Debug, Clone, Copy)]
pub enum Other {
    Output { id: u8, bytes: u16 },
    Feature { id: u8, bytes: u16 },
}

/// What a gamepad calls itself. The kernel gives the buttons of the two different names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Calls {
    Joystick = 4,
    Gamepad = 5,
}

/// A report with its number, if it has one, and what else the gamepad has.
#[derive(Debug, Clone)]
pub struct Layout {
    pub calls_itself: Calls,
    pub id: Option<u8>,
    pub parts: Vec<Part>,
    pub others: Vec<Other>,
}

impl Layout {
    /// What the gamepad says while this is held.
    pub fn report(&self, held: &Held) -> Vec<u8> {
        let mut bits = Bits::default();
        if let Some(id) = self.id {
            bits.push(id.into(), 8);
        }
        for part in &self.parts {
            match part {
                Part::Axis {
                    bits: size,
                    back,
                    forth,
                    ..
                } => {
                    let most = (1 << size) - 1;
                    let rest = if back.is_some() { 1 << (size - 1) } else { 0 };
                    let at = if held.has(*forth) {
                        most
                    } else if back.is_some_and(|back| held.has(back)) {
                        0
                    } else {
                        rest
                    };
                    bits.push(at, *size);
                }
                Part::Idle { bits: size, .. } => bits.push(1 << (size - 1), *size),
                Part::Button { press, .. } => {
                    let pressed = press.is_some_and(|press| held.presses(press));
                    bits.push(pressed.into(), 1);
                }
                Part::Hat { first, rest } => {
                    bits.push(held.direction().map_or(*rest, |at| first + at).into(), 4);
                }
                Part::Buttons(buttons) => {
                    for button in buttons {
                        let pressed = button.is_some_and(|button| held.presses(button));
                        bits.push(pressed.into(), 1);
                    }
                }
                Part::Gap(size) => bits.push(0, *size),
                Part::Fixed(bytes) => bits.push_bytes(bytes),
                Part::Pressures { bytes, pressed, .. } => {
                    let mut bytes = bytes.clone();
                    for (at, control) in pressed {
                        if held.has(*control) {
                            bytes[*at] = u8::MAX;
                        }
                    }
                    bits.push_bytes(&bytes);
                }
            }
        }
        bits.bytes
    }

    /// The HID report descriptor.
    pub fn descriptor(&self) -> Vec<u8> {
        let mut items = Items::default();
        // On the page of the desktop, as a collection of its own.
        items.item(0x04, 0x01);
        items.item(0x08, self.calls_itself as u32);
        items.item(0xa0, 0x01);
        if let Some(id) = self.id {
            items.item(0x84, id.into());
        }
        for part in &self.parts {
            match part {
                Part::Axis { usage, bits, .. } | Part::Idle { usage, bits } => {
                    items.range(0, (1 << bits) - 1);
                    items.fields(1, (*bits).into());
                    items.usage(*usage);
                    items.item(0x80, DATA);
                }
                Part::Hat { first, .. } => {
                    items.range((*first).into(), u32::from(*first) + 7);
                    // In degrees.
                    items.item(0x34, 0);
                    items.item(0x44, 315);
                    items.item(0x64, 0x14);
                    items.fields(1, 4);
                    items.usage(0x01_0039);
                    items.item(0x80, DATA | OR_NOTHING);
                    items.item(0x64, 0);
                    items.item(0x44, 0);
                }
                Part::Buttons(buttons) => {
                    let count = u32::try_from(buttons.len()).unwrap_or(0);
                    items.range(0, 1);
                    items.fields(count, 1);
                    items.item(0x04, BUTTON_PAGE);
                    items.item(0x18, 1);
                    items.item(0x28, count);
                    items.item(0x80, DATA);
                }
                Part::Button { usage, .. } => {
                    items.range(0, 1);
                    items.fields(1, 1);
                    items.usage(*usage);
                    items.item(0x80, DATA);
                }
                Part::Gap(bits) => {
                    items.fields(1, (*bits).into());
                    items.item(0x80, CONSTANT);
                }
                Part::Fixed(bytes) => {
                    items.fields(u32::try_from(bytes.len()).unwrap_or(0), 8);
                    items.item(0x80, CONSTANT);
                }
                Part::Pressures { usage, bytes, .. } => {
                    items.range(0, 255);
                    items.fields(u32::try_from(bytes.len()).unwrap_or(0), 8);
                    items.usage(*usage);
                    items.item(0x80, DATA);
                }
            }
        }
        for other in &self.others {
            let (kind, id, bytes) = match other {
                Other::Output { id, bytes } => (0x90, *id, *bytes),
                Other::Feature { id, bytes } => (0xb0, *id, *bytes),
            };
            if id != 0 {
                items.item(0x84, id.into());
            }
            items.range(0, 255);
            items.fields(bytes.into(), 8);
            // On a page of the maker.
            items.usage(0xff00_0020);
            items.item(kind, DATA);
        }
        items.bytes.push(0xc0);
        items.bytes
    }
}

const DATA: u32 = 0x02;
const CONSTANT: u32 = 0x03;
const OR_NOTHING: u32 = 0x40;

/// The items of a descriptor.
#[derive(Default)]
struct Items {
    bytes: Vec<u8>,
}

impl Items {
    /// An item with the shortest number that is read as this one, as most of them can be negative.
    fn item(&mut self, tag: u8, value: u32) {
        let all = value.to_le_bytes();
        let (size, bytes) = match value {
            0..=0x7f => (1, &all[..1]),
            0x80..=0x7fff => (2, &all[..2]),
            _ => (3, &all[..]),
        };
        self.bytes.push(tag | size);
        self.bytes.extend(bytes);
    }

    fn range(&mut self, least: u32, most: u32) {
        self.item(0x14, least);
        self.item(0x24, most);
    }

    fn fields(&mut self, count: u32, bits: u32) {
        self.item(0x74, bits);
        self.item(0x94, count);
    }

    /// A usage with its page.
    fn usage(&mut self, usage: u32) {
        self.bytes.push(0x08 | 3);
        self.bytes.extend(usage.to_le_bytes());
    }
}

/// Bytes that are filled from the lowest bit on.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    used: usize,
}

impl Bits {
    fn push_bytes(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.push((*byte).into(), 8));
    }

    fn push(&mut self, value: u32, bits: u8) {
        for bit in 0..bits {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if let Some(last) = self.bytes.last_mut() {
                *last |= u8::from(value >> bit & 1 == 1) << (self.used % 8);
            }
            self.used += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        let mut parts = left_stick(X, Y, 8).to_vec();
        parts.push(Part::Hat { first: 0, rest: 8 });
        parts.push(Part::Buttons(vec![
            Some(Press::Control(Control::South)),
            None,
            Some(Press::Guide),
        ]));
        parts.push(Part::Gap(1));
        parts.push(trigger(Z, 16, Control::LeftTrigger));
        Layout {
            calls_itself: Calls::Gamepad,
            id: Some(1),
            parts,
            others: Vec::new(),
        }
    }

    #[test]
    fn a_report_has_what_is_held_where_the_layout_says() {
        let layout = layout();
        assert_eq!(layout.report(&Held::default()), [1, 128, 128, 0x08, 0, 0]);
        let held = |word: &str| layout.report(&word.parse().unwrap());
        assert_eq!(held("leftstickup"), [1, 128, 0, 0x08, 0, 0]);
        assert_eq!(held("down,right,guide"), [1, 128, 128, 0x43, 0, 0]);
        assert_eq!(held("south,lefttrigger"), [1, 128, 128, 0x18, 0xff, 0xff]);
    }

    #[test]
    fn a_descriptor_is_what_the_kernel_reads() {
        let descriptor = layout().descriptor();
        // Gamepad, application, report 1; X from 0 to 255, which takes two bytes.
        assert_eq!(
            descriptor[..12],
            [0x05, 1, 0x09, 5, 0xa1, 1, 0x85, 1, 0x15, 0, 0x26, 0xff]
        );
        // Three buttons, by their numbers.
        let buttons = [0x05, 9, 0x19, 1, 0x29, 3, 0x81, 2];
        assert!(descriptor.windows(8).any(|items| items == buttons));
        assert_eq!(descriptor.last(), Some(&0xc0));
    }
}
