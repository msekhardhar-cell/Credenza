//! The gamepads that can be pretended.

use std::io;

use hub_traits::Control::{self, *};

use crate::device::Shared;
use crate::layout::{
    ACCELERATOR, BRAKE, Calls, Layout, Part, RZ, X, Y, Z, left_stick, right_stick, trigger,
};
use crate::model::{Held, Model, Press};
use crate::playstation::{self, Kind, PlayStation};
use crate::uhid::{self, Uhid};
use crate::usb::{self, Interface, Usb};
use crate::xbox::{XBOX_360, Xbox360};

/// A kind of gamepad, and what is to become of it.
pub struct Pad {
    pub id: &'static str,
    pub name: &'static str,
    maker: &'static str,
    /// Vendor, product and version.
    numbers: [u16; 3],
    /// What the kernel calls the driver that is to take it.
    pub driver: &'static str,
    /// Whether Hub knows it, and does not have to guess what its buttons are.
    pub known: bool,
    has: Has,
    make: Make,
}

/// Which buttons it has.
enum Has {
    /// All of them.
    Everything,
    Only(&'static [Control]),
}

/// What it is, and so how it is connected.
enum Make {
    Xbox360,
    PlayStation { kind: Kind, wireless: bool },
    Plain(fn() -> Layout),
}

/// A gamepad that is connected until this is dropped.
pub struct Connected {
    device: Shared,
    _line: Line,
}

enum Line {
    Usb { _usb: Usb },
    Uhid { _uhid: Uhid },
}

impl Connected {
    /// Holds this on it, and nothing else.
    pub fn hold(&self, held: Held) {
        self.device.lock().hold(held);
    }
}

const SONY: &str = "Sony Interactive Entertainment";

/// Every one, which `list` shows in this order.
pub const PADS: [Pad; 9] = [
    Pad {
        id: "xbox-360",
        name: "Xbox 360 Controller",
        maker: "Microsoft Corporation",
        numbers: [0x045e, 0x028e, 0x0114],
        driver: "xpad",
        known: true,
        has: Has::Everything,
        make: Make::Xbox360,
    },
    Pad {
        id: "dualshock-3",
        name: "PLAYSTATION(R)3 Controller",
        maker: "Sony",
        numbers: [0x054c, 0x0268, 0x0100],
        driver: "sony",
        known: true,
        has: Has::Everything,
        make: Make::PlayStation {
            kind: Kind::DualShock3,
            wireless: false,
        },
    },
    Pad {
        id: "dualshock-4",
        name: "Wireless Controller",
        maker: SONY,
        numbers: [0x054c, 0x09cc, 0x0100],
        driver: "playstation",
        known: true,
        has: Has::Everything,
        make: Make::PlayStation {
            kind: Kind::DualShock4,
            wireless: false,
        },
    },
    Pad {
        id: "dualshock-4-bt",
        name: "Wireless Controller",
        maker: SONY,
        numbers: [0x054c, 0x09cc, 0x0100],
        driver: "playstation",
        known: true,
        has: Has::Everything,
        make: Make::PlayStation {
            kind: Kind::DualShock4,
            wireless: true,
        },
    },
    Pad {
        id: "dualsense",
        name: "DualSense Wireless Controller",
        maker: SONY,
        numbers: [0x054c, 0x0ce6, 0x0100],
        driver: "playstation",
        known: true,
        has: Has::Everything,
        make: Make::PlayStation {
            kind: Kind::DualSense,
            wireless: false,
        },
    },
    Pad {
        id: "dualsense-bt",
        name: "DualSense Wireless Controller",
        maker: SONY,
        numbers: [0x054c, 0x0ce6, 0x0100],
        driver: "playstation",
        known: true,
        has: Has::Everything,
        make: Make::PlayStation {
            kind: Kind::DualSense,
            wireless: true,
        },
    },
    // These have the numbers that are there for trials, and no database has them.
    Pad {
        id: "unknown",
        name: "Gamepad of nobody",
        maker: "Nobody",
        numbers: [0x1209, 0x0001, 0x0100],
        driver: "hid-generic",
        known: false,
        has: Has::Only(&[
            Up,
            Down,
            Left,
            Right,
            South,
            East,
            West,
            North,
            LeftShoulder,
            RightShoulder,
            LeftTrigger,
            RightTrigger,
            Start,
            Select,
            LeftStickUp,
            LeftStickDown,
            LeftStickLeft,
            LeftStickRight,
        ]),
        make: Make::Plain(unknown),
    },
    Pad {
        id: "unknown-as-android",
        name: "Gamepad for nobody's phone",
        maker: "Nobody",
        numbers: [0x1209, 0x0003, 0x0100],
        driver: "hid-generic",
        known: true,
        has: Has::Everything,
        make: Make::Plain(as_android),
    },
    Pad {
        id: "unknown-two-buttons",
        name: "Small gamepad of nobody",
        maker: "Nobody",
        numbers: [0x1209, 0x0002, 0x0100],
        driver: "hid-generic",
        known: false,
        has: Has::Only(&[
            South,
            East,
            LeftStickUp,
            LeftStickDown,
            LeftStickLeft,
            LeftStickRight,
        ]),
        make: Make::Plain(two_buttons),
    },
];

impl Pad {
    pub fn find(id: &str) -> Option<&'static Self> {
        PADS.iter().find(|pad| pad.id == id)
    }

    /// What can be pressed on it.
    pub fn presses(&self) -> impl Iterator<Item = Press> {
        Press::all().filter(|press| match (&self.has, press) {
            (Has::Everything, _) => true,
            (Has::Only(some), Press::Control(control)) => some.contains(control),
            (Has::Only(_), Press::Guide) => false,
        })
    }

    pub fn is_wireless(&self) -> bool {
        matches!(self.make, Make::PlayStation { wireless: true, .. })
    }

    /// Connects one, which has this number among all that are connected. Only for root.
    pub fn connect(&self, number: u8) -> io::Result<Connected> {
        let [vendor, product, version] = self.numbers;
        let (model, descriptor): (Box<dyn Model>, _) = match self.make {
            Make::Xbox360 => (Box::new(Xbox360), None),
            Make::PlayStation { kind, wireless } => {
                let layout = playstation::layout(kind, wireless);
                (
                    Box::new(PlayStation::new(kind, wireless, number)),
                    Some(layout.descriptor()),
                )
            }
            Make::Plain(layout) => {
                let layout = layout();
                let descriptor = layout.descriptor();
                (Box::new(Plain(layout)), Some(descriptor))
            }
        };
        let device = Shared::new(model, descriptor.is_some());
        let line = match (descriptor, self.is_wireless()) {
            (Some(descriptor), true) => {
                let (name, address) = (self.name.into(), playstation::address_text(number));
                let about = uhid::About {
                    vendor,
                    product,
                    version,
                    name,
                    address,
                    descriptor,
                };
                Line::Uhid {
                    _uhid: Uhid::connect(&about, device.clone())?,
                }
            }
            (descriptor, _) => {
                let class = if descriptor.is_some() {
                    [0; 3]
                } else {
                    [0xff; 3]
                };
                let about = usb::About {
                    vendor,
                    product,
                    version,
                    class,
                    maker: self.maker.into(),
                    name: self.name.into(),
                    serial: number.to_string(),
                    interface: descriptor.map_or(Interface::Own(XBOX_360), Interface::Hid),
                };
                Line::Usb {
                    _usb: Usb::plug(about, device.clone())?,
                }
            }
        };
        Ok(Connected {
            device,
            _line: line,
        })
    }
}

/// A gamepad that does no more than say what is held.
struct Plain(Layout);

impl Model for Plain {
    fn report(&mut self, held: &Held) -> Vec<u8> {
        self.0.report(held)
    }
}

fn buttons(controls: &[Control]) -> Part {
    Part::Buttons(
        controls
            .iter()
            .map(|control| Some(Press::Control(*control)))
            .collect(),
    )
}

/// Laid out as most clones are, which is what Hub guesses.
fn unknown() -> Layout {
    let ten = [
        West,
        South,
        East,
        North,
        LeftShoulder,
        RightShoulder,
        LeftTrigger,
        RightTrigger,
        Select,
        Start,
    ];
    let mut parts = left_stick(X, Y, 8).to_vec();
    parts.extend([
        Part::Hat { first: 0, rest: 15 },
        buttons(&ten),
        Part::Gap(2),
    ]);
    Layout {
        calls_itself: Calls::Joystick,
        id: None,
        parts,
        others: Vec::new(),
    }
}

/// In the order in which the kernel has the buttons of what calls itself a gamepad, as those for phones
/// do. SDL goes by that.
fn as_android() -> Layout {
    let control = |control| Some(Press::Control(control));
    let buttons = Part::Buttons(vec![
        control(South),
        control(East),
        None,
        control(West),
        control(North),
        None,
        control(LeftShoulder),
        control(RightShoulder),
        control(LeftTrigger),
        control(RightTrigger),
        control(Select),
        control(Start),
        Some(Press::Guide),
        control(LeftStick),
        control(RightStick),
    ]);
    let sticks = [left_stick(X, Y, 8), right_stick(Z, RZ, 8)].concat();
    let rest = vec![
        trigger(BRAKE, 8, LeftTrigger),
        trigger(ACCELERATOR, 8, RightTrigger),
        Part::Hat { first: 0, rest: 8 },
        buttons,
        Part::Gap(5),
    ];
    Layout {
        calls_itself: Calls::Gamepad,
        id: None,
        parts: [sticks, rest].concat(),
        others: Vec::new(),
    }
}

/// As on a NES: the directions are axes, and B is at the left of A.
fn two_buttons() -> Layout {
    let mut parts = left_stick(X, Y, 8).to_vec();
    parts.extend([buttons(&[East, South]), Part::Gap(6)]);
    Layout {
        calls_itself: Calls::Joystick,
        id: None,
        parts,
        others: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_has_an_id_of_its_own() {
        for (index, pad) in PADS.iter().enumerate() {
            assert!(
                PADS[..index].iter().all(|before| before.id != pad.id),
                "{}",
                pad.id
            );
            assert!(pad.presses().count() > 4, "{}", pad.id);
        }
        assert_eq!(Pad::find("xbox-360").unwrap().presses().count(), 25);
        assert!(Pad::find("abacus").is_none());
    }
}
