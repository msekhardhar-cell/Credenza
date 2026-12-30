//! Gamepads that only say what is held, laid out as real ones are: people wrote down which button and axis
//! is which, for the database that Hub uses (`data/gamecontrollerdb.txt`, `data/LICENSE`). Those lines are
//! here once more, so that it comes out when one is lost or changed there.

use hub_traits::Control::{self, *};

use crate::layout::{
    ACCELERATOR, BACK, BRAKE, Calls, HOME, Layout, MENU, Other, Part, RX, RY, RZ, X, Y, Z,
};
use crate::model::{Held, Model, Press};
use crate::pads::{Make, Pad};

/// What is known of one.
pub struct Recorded {
    calls_itself: Calls,
    /// Where its buttons are, as SDL writes it.
    mapping: &'static str,
    /// The usages of its axes and how many bits they have, in the order in which the kernel has them.
    axes: &'static [(u32, u8)],
    /// The usages of its buttons in that order. If there are none, they are numbered from 1.
    buttons: &'static [u32],
    /// Which number its D-pad begins with, and what it says when it is let go.
    hat: (u8, u8),
    /// The number of its report, and what can be written.
    id: Option<u8>,
    others: &'static [Other],
    /// Whether there are two gamepads on one plug.
    twin: bool,
}

const RECORDED: Recorded = Recorded {
    calls_itself: Calls::Joystick,
    mapping: "",
    axes: &[(X, 8), (Y, 8), (Z, 8), (RZ, 8)],
    buttons: &[],
    hat: (0, 15),
    id: None,
    others: &[],
    twin: false,
};

/// So many bytes in one field, or one byte in each of four, by which the drivers have it rumble.
const ONE_FIELD: &[Other] = &[Other::Output { id: 0, bytes: 7 }];
const FOUR_FIELDS: &[Other] = &[Other::Output { id: 0, bytes: 1 }; 4];

const TRIGGERS_LAST: &[(u32, u8)] = &[
    (X, 16),
    (Y, 16),
    (Z, 16),
    (RZ, 16),
    (ACCELERATOR, 10),
    (BRAKE, 10),
];
const BUTTON: u32 = 0x09_0000;

/// The Xbox One and Series by Bluetooth, once they have a firmware of 2021 or later.
const XBOX: Recorded = Recorded {
    calls_itself: Calls::Gamepad,
    mapping: "a:b0,b:b1,back:b10,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b12,leftshoulder:b6,\
        leftstick:b13,lefttrigger:a5,leftx:a0,lefty:a1,rightshoulder:b7,rightstick:b14,righttrigger:a4,\
        rightx:a2,righty:a3,start:b11,x:b3,y:b4",
    axes: TRIGGERS_LAST,
    hat: (1, 0),
    id: Some(1),
    others: &[Other::Output { id: 3, bytes: 8 }],
    ..RECORDED
};

const STADIA: Recorded = Recorded {
    calls_itself: Calls::Gamepad,
    mapping: "a:b0,b:b1,back:b6,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b8,leftshoulder:b4,\
        leftstick:b9,lefttrigger:a5,leftx:a0,lefty:a1,rightshoulder:b5,rightstick:b10,righttrigger:a4,\
        rightx:a2,righty:a3,start:b7,x:b2,y:b3",
    axes: &[
        (X, 8),
        (Y, 8),
        (Z, 8),
        (RZ, 8),
        (ACCELERATOR, 8),
        (BRAKE, 8),
    ],
    buttons: &[
        BUTTON + 1,
        BUTTON + 2,
        BUTTON + 4,
        BUTTON + 5,
        BUTTON + 7,
        BUTTON + 8,
        BUTTON + 11,
        BUTTON + 12,
        BUTTON + 13,
        BUTTON + 14,
        BUTTON + 15,
    ],
    hat: (0, 8),
    id: Some(3),
    others: &[Other::Output { id: 5, bytes: 4 }],
    ..RECORDED
};

const LOGITECH: Recorded = Recorded {
    mapping: "a:b1,b:b2,back:b8,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,leftshoulder:b4,\
        leftstick:b10,lefttrigger:b6,leftx:a0,lefty:a1,rightshoulder:b5,rightstick:b11,righttrigger:b7,\
        rightx:a2,righty:a3,start:b9,x:b0,y:b3",
    others: ONE_FIELD,
    ..RECORDED
};

const EIGHTBITDO: Recorded = Recorded {
    calls_itself: Calls::Gamepad,
    mapping: "a:b1,b:b0,back:b10,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,leftshoulder:b6,\
        leftstick:b13,lefttrigger:b8,leftx:a0,lefty:a1,rightshoulder:b7,rightstick:b14,righttrigger:b9,\
        rightx:a2,righty:a3,start:b11,x:b4,y:b3",
    ..RECORDED
};

const fn wired(
    id: &'static str,
    name: &'static str,
    numbers: [u16; 3],
    driver: &'static str,
    recorded: Recorded,
) -> Pad {
    let make = Make::Recorded(recorded);
    Pad {
        id,
        name,
        maker: "",
        numbers,
        driver,
        known: true,
        wireless: false,
        make,
    }
}

const fn wireless(
    id: &'static str,
    name: &'static str,
    numbers: [u16; 3],
    driver: &'static str,
    recorded: Recorded,
) -> Pad {
    Pad {
        wireless: true,
        ..wired(id, name, numbers, driver, recorded)
    }
}

pub const PADS: [Pad; 22] = [
    wireless(
        "xbox-one-bt",
        "Xbox Wireless Controller",
        [0x045e, 0x0b20, 0x0517],
        "microsoft",
        XBOX,
    ),
    wireless(
        "xbox-one-bt-old",
        "Xbox Wireless Controller",
        [0x045e, 0x02fd, 0x0903],
        "microsoft",
        Recorded {
            mapping: "a:b0,b:b1,back:b15,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b16,\
                leftshoulder:b6,leftstick:b13,lefttrigger:a5,leftx:a0,lefty:a1,rightshoulder:b7,\
                rightstick:b14,righttrigger:a4,rightx:a2,righty:a3,start:b11,x:b3,y:b4",
            buttons: &[
                BUTTON + 1,
                BUTTON + 2,
                BUTTON + 3,
                BUTTON + 4,
                BUTTON + 5,
                BUTTON + 6,
                BUTTON + 7,
                BUTTON + 8,
                BUTTON + 9,
                BUTTON + 10,
                BUTTON + 11,
                BUTTON + 12,
                BUTTON + 13,
                BUTTON + 14,
                BUTTON + 15,
                BACK,
                HOME,
            ],
            ..XBOX
        },
    ),
    wireless(
        "xbox-one-bt-first",
        "Xbox Wireless Controller",
        [0x045e, 0x02e0, 0x0903],
        "microsoft",
        Recorded {
            mapping: "a:b0,b:b1,back:b6,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b10,\
                leftshoulder:b4,leftstick:b8,lefttrigger:a2,leftx:a0,lefty:a1,rightshoulder:b5,\
                rightstick:b9,righttrigger:a5,rightx:a3,righty:a4,start:b7,x:b2,y:b3",
            axes: &[(X, 16), (Y, 16), (Z, 10), (RX, 16), (RY, 16), (RZ, 10)],
            buttons: &[
                BUTTON + 1,
                BUTTON + 2,
                BUTTON + 3,
                BUTTON + 4,
                BUTTON + 5,
                BUTTON + 6,
                BUTTON + 7,
                BUTTON + 8,
                BUTTON + 9,
                BUTTON + 10,
                MENU,
            ],
            ..XBOX
        },
    ),
    wireless(
        "xbox-elite-2-bt",
        "Xbox Wireless Controller",
        [0x045e, 0x0b22, 0x0517],
        "microsoft",
        XBOX,
    ),
    wireless(
        "xbox-series-bt",
        "Xbox Wireless Controller",
        [0x045e, 0x0b13, 0x0509],
        "microsoft",
        XBOX,
    ),
    wired(
        "stadia",
        "Stadia Controller",
        [0x18d1, 0x9400, 0x0111],
        "stadia",
        STADIA,
    ),
    wireless(
        "stadia-bt",
        "Stadia Controller",
        [0x18d1, 0x9400, 0x0100],
        "stadia",
        STADIA,
    ),
    // Its driver gives names of their own to the buttons that it has as Android.
    wired(
        "shield",
        "NVIDIA Corporation NVIDIA Controller v01.04",
        [0x0955, 0x7214, 0x0111],
        "shield",
        Recorded {
            calls_itself: Calls::Gamepad,
            mapping: "a:b0,b:b1,back:b9,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b10,\
                leftshoulder:b4,leftstick:b7,lefttrigger:a3,leftx:a0,lefty:a1,rightshoulder:b5,\
                rightstick:b8,righttrigger:a4,rightx:a2,righty:a5,start:b6,x:b2,y:b3",
            axes: &[(X, 16), (Y, 16), (Z, 16), (RX, 16), (RY, 16), (RZ, 16)],
            buttons: &[
                BUTTON + 1,
                BUTTON + 2,
                BUTTON + 4,
                BUTTON + 5,
                BUTTON + 7,
                BUTTON + 8,
                BUTTON + 12,
                BUTTON + 14,
                BUTTON + 15,
                BACK,
                HOME,
            ],
            hat: (0, 15),
            id: Some(1),
            others: &[Other::Output { id: 4, bytes: 32 }],
            ..RECORDED
        },
    ),
    wired(
        "logitech-dual-action",
        "Logitech Dual Action",
        [0x046d, 0xc216, 0x0110],
        "logitech",
        LOGITECH,
    ),
    wired(
        "logitech-rumblepad-2",
        "Logitech RumblePad 2",
        [0x046d, 0xc218, 0x0110],
        "logitech",
        LOGITECH,
    ),
    wired(
        "logitech-f710",
        "Logitech Cordless RumblePad 2",
        [0x046d, 0xc219, 0x0111],
        "logitech",
        LOGITECH,
    ),
    wired(
        "8bitdo-sf30-pro",
        "8BitDo SF30 Pro",
        [0x2dc8, 0x6000, 0x0111],
        "hid-generic",
        EIGHTBITDO,
    ),
    wireless(
        "8bitdo-sf30-pro-bt",
        "8BitDo SF30 Pro",
        [0x2dc8, 0x6000, 0x0100],
        "hid-generic",
        EIGHTBITDO,
    ),
    wired(
        "dragonrise",
        "Generic   USB  Joystick",
        [0x0079, 0x0006, 0x0110],
        "dragonrise",
        Recorded {
            mapping: "a:b2,b:b1,back:b8,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,leftshoulder:b4,\
                leftstick:b10,lefttrigger:b6,leftx:a0,lefty:a1,rightshoulder:b5,rightstick:b11,\
                righttrigger:b7,rightx:a3,righty:a4,start:b9,x:b3,y:b0",
            // One of them twice, of which the kernel makes another.
            axes: &[(X, 8), (Y, 8), (Z, 8), (Z, 8), (RZ, 8)],
            others: ONE_FIELD,
            ..RECORDED
        },
    ),
    wired(
        "dragonrise-retro",
        "Retro Controller",
        [0x0079, 0x0011, 0x0110],
        "dragonrise",
        Recorded {
            mapping: "a:b1,b:b2,back:b8,dpdown:+a1,dpleft:-a0,dpright:+a0,dpup:-a1,leftshoulder:b6,\
                lefttrigger:b7,rightshoulder:b4,righttrigger:b5,start:b9,x:b0,y:b3",
            axes: &[(X, 8), (Y, 8)],
            ..RECORDED
        },
    ),
    wired(
        "mayflash-gamecube",
        "MAYFLASH GameCube Controller Adapter",
        [0x0079, 0x1844, 0x0110],
        "hid_mf",
        Recorded {
            // By their places, as Hub has them. The database has the letters on them, which SDL then turns.
            mapping: "a:b1,b:b2,dpdown:b14,dpleft:b15,dpright:b13,dpup:b12,lefttrigger:a3,leftx:a0,\
                lefty:a1,rightshoulder:b7,righttrigger:a4,rightx:a5,righty:a2,start:b9,x:b0,y:b3",
            axes: &[(X, 8), (Y, 8), (Z, 8), (RX, 8), (RY, 8), (RZ, 8)],
            others: ONE_FIELD,
            ..RECORDED
        },
    ),
    wired(
        "twin-playstation-adapter",
        "Twin USB Joystick",
        [0x0810, 0x0001, 0x0110],
        "pantherlord",
        Recorded {
            mapping: "a:b2,b:b1,back:b8,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,leftshoulder:b6,\
                leftstick:b10,lefttrigger:b4,leftx:a0,lefty:a1,rightshoulder:b7,rightstick:b11,\
                righttrigger:b5,rightx:a3,righty:a2,start:b9,x:b3,y:b0",
            twin: true,
            ..RECORDED
        },
    ),
    wired(
        "greenasia",
        "USB Joystick",
        [0x0e8f, 0x0012, 0x0110],
        "greenasia",
        Recorded {
            mapping: "a:b0,b:b1,back:b8,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,leftshoulder:b4,\
                leftstick:b10,lefttrigger:b5,leftx:a0,lefty:a1,rightshoulder:b6,rightstick:b11,\
                righttrigger:b7,rightx:a3,righty:a2,start:b9,x:b2,y:b3",
            others: ONE_FIELD,
            ..RECORDED
        },
    ),
    wired(
        "megaworld",
        "MWGP01",
        [0x07b5, 0x0312, 0x0110],
        "megaworld",
        Recorded {
            mapping: "a:b2,b:b3,back:b8,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,leftshoulder:b4,\
                leftstick:b10,lefttrigger:b5,leftx:a0,lefty:a1,rightshoulder:b6,rightstick:b11,\
                righttrigger:b7,rightx:a3,righty:a2,start:b9,x:b0,y:b1",
            others: FOUR_FIELDS,
            ..RECORDED
        },
    ),
    wired(
        "zeroplus",
        "PSX Vibration Feedback Converter",
        [0x0c12, 0x0005, 0x0110],
        "zeroplus",
        Recorded {
            mapping: "a:b2,b:b3,back:b10,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,leftshoulder:b4,\
                leftstick:b8,lefttrigger:b6,leftx:a0,lefty:a1,rightshoulder:b5,rightstick:b9,\
                righttrigger:b7,rightx:a3,righty:a2,start:b11,x:b0,y:b1",
            others: FOUR_FIELDS,
            ..RECORDED
        },
    ),
    wired(
        "betop",
        "ShanWan Gamepad",
        [0x20bc, 0x5500, 0x0110],
        "betop",
        Recorded {
            calls_itself: Calls::Gamepad,
            mapping: "a:b0,b:b1,back:b10,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b12,\
                leftshoulder:b6,leftstick:b13,lefttrigger:b8,leftx:a0,lefty:a1,rightshoulder:b7,\
                rightstick:b14,righttrigger:b9,rightx:a2,righty:a3,start:b11,x:b3,y:b4",
            others: FOUR_FIELDS,
            ..RECORDED
        },
    ),
    wired(
        "super-joy-box",
        "Super Joy Box 5 Pro",
        [0x6666, 0x8804, 0x0100],
        "smartjoyplus",
        Recorded {
            mapping: "a:b2,b:b1,back:b9,dpdown:b14,dpleft:b15,dpright:b13,dpup:b12,leftshoulder:b6,\
                leftstick:b10,lefttrigger:b4,leftx:a0,lefty:a1,rightshoulder:b7,rightstick:b11,\
                righttrigger:b5,rightx:a2,righty:a3,start:b8,x:b3,y:b0",
            others: ONE_FIELD,
            ..RECORDED
        },
    ),
];

/// What SDL calls each button, and both ends of each axis.
const BUTTONS: [(&str, Press); 17] = [
    ("a", Press::Control(South)),
    ("b", Press::Control(East)),
    ("x", Press::Control(West)),
    ("y", Press::Control(North)),
    ("back", Press::Control(Select)),
    ("start", Press::Control(Start)),
    ("guide", Press::Guide),
    ("leftshoulder", Press::Control(LeftShoulder)),
    ("rightshoulder", Press::Control(RightShoulder)),
    ("lefttrigger", Press::Control(LeftTrigger)),
    ("righttrigger", Press::Control(RightTrigger)),
    ("leftstick", Press::Control(LeftStick)),
    ("rightstick", Press::Control(RightStick)),
    ("dpup", Press::Control(Up)),
    ("dpdown", Press::Control(Down)),
    ("dpleft", Press::Control(Left)),
    ("dpright", Press::Control(Right)),
];
const STICKS: [(&str, Control, Control); 4] = [
    ("leftx", LeftStickLeft, LeftStickRight),
    ("lefty", LeftStickUp, LeftStickDown),
    ("rightx", RightStickLeft, RightStickRight),
    ("righty", RightStickUp, RightStickDown),
];

impl Recorded {
    /// Each name in the mapping, and where it is.
    fn places(&self) -> impl Iterator<Item = (&str, &str)> {
        self.mapping
            .split(',')
            .filter_map(|place| place.split_once(':'))
    }

    /// What is on button number `index`.
    fn on_button(&self, index: usize) -> Option<Press> {
        let place = format!("b{index}");
        let (name, _) = self.places().find(|(_, at)| *at == place)?;
        BUTTONS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, press)| *press)
    }

    /// What is at both ends of axis number `index`.
    fn on_axis(&self, index: usize) -> [Option<Control>; 2] {
        let at = |place: String| {
            self.places()
                .find(|(_, at)| *at == place)
                .map(|(name, _)| name)
        };
        let control = |name: &str| match BUTTONS.iter().find(|(known, _)| *known == name)?.1 {
            Press::Control(control) => Some(control),
            Press::Guide => None,
        };
        if let Some(name) = at(format!("a{index}")) {
            let stick = STICKS.iter().find(|(known, ..)| *known == name);
            return match stick {
                Some((_, back, forth)) => [Some(*back), Some(*forth)],
                None => [None, control(name)],
            };
        }
        ["-", "+"].map(|way| at(format!("{way}a{index}")).and_then(control))
    }

    /// Everything that is somewhere on it.
    pub fn presses(&self) -> Vec<Press> {
        let there = |press: &Press| {
            self.places().any(|(name, _)| {
                let sticks = STICKS.iter().filter(|(known, ..)| *known == name);
                BUTTONS.contains(&(name, *press))
                    || sticks.into_iter().any(|(_, back, forth)| {
                        [back, forth]
                            .map(|control| Press::Control(*control))
                            .contains(press)
                    })
            })
        };
        Press::all().filter(there).collect()
    }

    fn layout(&self, id: Option<u8>) -> Layout {
        let mut parts = Vec::new();
        for (index, (usage, bits)) in self.axes.iter().enumerate() {
            let [back, forth] = self.on_axis(index);
            parts.push(match forth {
                Some(forth) => Part::Axis {
                    usage: *usage,
                    bits: *bits,
                    back,
                    forth,
                },
                None => Part::Idle {
                    usage: *usage,
                    bits: *bits,
                },
            });
            parts.extend(to_full_byte(*bits));
        }
        let mut bits = 0;
        if self.mapping.contains(":h0") {
            let (first, rest) = self.hat;
            parts.push(Part::Hat { first, rest });
            bits += 4;
        }
        if self.buttons.is_empty() {
            let last = (0..32).rev().find(|index| self.on_button(*index).is_some());
            let buttons: Vec<_> = (0..=last.unwrap_or(0))
                .map(|index| self.on_button(index))
                .collect();
            bits += buttons.len();
            parts.push(Part::Buttons(buttons));
        } else {
            for (index, usage) in self.buttons.iter().enumerate() {
                parts.push(Part::Button {
                    usage: *usage,
                    press: self.on_button(index),
                });
            }
            bits += self.buttons.len();
        }
        parts.extend(to_full_byte(u8::try_from(bits % 8).unwrap_or(0)));
        let mut others = self.others.to_vec();
        if self.twin {
            others.push(Other::Output {
                id: id.unwrap_or(0),
                bytes: 7,
            });
        }
        Layout {
            calls_itself: self.calls_itself,
            id,
            parts,
            others,
        }
    }

    /// How many gamepads there are on one plug.
    pub fn count(&self) -> usize {
        if self.twin { 2 } else { 1 }
    }

    /// The layouts of these, each with a number of its own.
    fn layouts(&self) -> Vec<Layout> {
        if self.twin {
            [1, 2].map(|id| self.layout(Some(id))).into()
        } else {
            vec![self.layout(self.id)]
        }
    }

    pub fn descriptor(&self) -> Vec<u8> {
        self.layouts().iter().flat_map(Layout::descriptor).collect()
    }

    pub fn model(&self) -> Box<dyn Model> {
        Box::new(Plain {
            layouts: self.layouts(),
            next: 0,
        })
    }
}

/// What is missing to a full byte after so many bits.
fn to_full_byte(bits: u8) -> Option<Part> {
    let over = bits % 8;
    (over > 0).then(|| Part::Gap(8 - over))
}

/// A gamepad that does no more than say what is held.
pub struct Plain {
    /// One for each gamepad, which report in turn. Things are only held on the first.
    layouts: Vec<Layout>,
    next: usize,
}

impl From<Layout> for Plain {
    fn from(layout: Layout) -> Self {
        Self {
            layouts: vec![layout],
            next: 0,
        }
    }
}

impl Model for Plain {
    fn report(&mut self, held: &Held) -> Vec<u8> {
        let now = self.next;
        self.next = (now + 1) % self.layouts.len();
        let nothing = Held::default();
        self.layouts[now].report(if now == 0 { held } else { &nothing })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_the_database_says_where_things_are() {
        let recorded = Recorded {
            mapping: "a:b2,guide:b0,dpup:-a1,dpdown:+a1,rightx:a0",
            ..RECORDED
        };
        assert_eq!(recorded.on_button(2), Some(Press::Control(South)));
        assert_eq!(recorded.on_button(1), None);
        assert_eq!(recorded.on_axis(1), [Some(Up), Some(Down)]);
        assert_eq!(
            recorded.on_axis(0),
            [Some(RightStickLeft), Some(RightStickRight)]
        );
        assert_eq!(recorded.presses().len(), 6);
    }

    #[test]
    fn everything_on_each_of_them_changes_its_report() {
        for pad in &PADS {
            let Make::Recorded(recorded) = &pad.make else {
                continue;
            };
            let layout = recorded.layout(recorded.id);
            let rest = layout.report(&Held::default());
            for (_, place) in recorded.places() {
                assert!(
                    matches!(place.as_bytes()[0], b'a' | b'b' | b'h' | b'+' | b'-'),
                    "{}",
                    pad.id
                );
            }
            for press in recorded.presses() {
                assert_ne!(
                    layout.report(&press.into()),
                    rest,
                    "{} of {}",
                    press.name(),
                    pad.id
                );
            }
        }
    }
}
