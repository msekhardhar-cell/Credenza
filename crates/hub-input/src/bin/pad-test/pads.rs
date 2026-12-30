//! The gamepads that can be pretended.

use std::io;
use std::sync::LazyLock;

use hub_traits::Control::{self, *};

use crate::device::Shared;
use crate::layout::{
    ACCELERATOR, BRAKE, Calls, Layout, Part, RZ, X, Y, Z, left_stick, right_stick, trigger,
};
use crate::model::{Held, Model, Press};
use crate::nintendo::{self, Switch};
use crate::playstation::{self, Kind, PlayStation};
use crate::recorded::{self, Plain, Recorded};
use crate::steam::Steam;
use crate::uhid::{self, Uhid};
use crate::usb::{self, Interface, Usb};
use crate::wii::{self, Wii};
use crate::xbox;

/// A kind of gamepad, and what is to become of it.
pub struct Pad {
    pub id: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    /// Vendor, product and version.
    pub numbers: [u16; 3],
    /// What the kernel calls the driver that is to take it.
    pub driver: &'static str,
    /// Whether Hub knows it, and does not have to guess what its buttons are.
    pub known: bool,
    /// Whether it is one of Bluetooth.
    pub wireless: bool,
    pub make: Make,
}

/// What it is.
pub enum Make {
    Xbox(xbox::Kind),
    /// The same, without sticks.
    XboxToDance(xbox::Kind),
    PlayStation(Kind),
    Nintendo(nintendo::Kind),
    Wii(wii::Kind),
    Steam,
    Recorded(Recorded),
    /// One that is laid out like this, and has these buttons.
    Unknown(fn() -> Layout, &'static [Control]),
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

const PADS: [Pad; 29] = [
    Pad {
        id: "xbox-first",
        name: "Xbox Controller",
        maker: "Microsoft",
        numbers: [0x045e, 0x0289, 0x0121],
        driver: "xpad",
        known: true,
        wireless: false,
        make: Make::Xbox(xbox::Kind::First),
    },
    Pad {
        id: "xbox-360",
        name: "Xbox 360 Controller",
        maker: "Microsoft Corporation",
        numbers: [0x045e, 0x028e, 0x0114],
        driver: "xpad",
        known: true,
        wireless: false,
        make: Make::Xbox(xbox::Kind::Of360),
    },
    Pad {
        id: "xbox-360-wireless",
        name: "Xbox 360 Wireless Receiver for Windows",
        maker: "Microsoft",
        numbers: [0x045e, 0x0719, 0x0100],
        driver: "xpad",
        known: true,
        wireless: false,
        make: Make::Xbox(xbox::Kind::Wireless360),
    },
    Pad {
        id: "xbox-one",
        name: "Controller",
        maker: "Microsoft",
        numbers: [0x045e, 0x02ea, 0x0408],
        driver: "xpad",
        known: true,
        wireless: false,
        make: Make::Xbox(xbox::Kind::One),
    },
    Pad {
        id: "xbox-series",
        name: "Controller",
        maker: "Microsoft",
        numbers: [0x045e, 0x0b12, 0x050b],
        driver: "xpad",
        known: true,
        wireless: false,
        make: Make::Xbox(xbox::Kind::Series),
    },
    Pad {
        id: "dualshock-3",
        name: "PLAYSTATION(R)3 Controller",
        maker: "Sony",
        numbers: [0x054c, 0x0268, 0x0111],
        driver: "sony",
        known: true,
        wireless: false,
        make: Make::PlayStation(Kind::DualShock3),
    },
    Pad {
        id: "dualshock-4",
        name: "Wireless Controller",
        maker: SONY,
        numbers: [0x054c, 0x09cc, 0x0111],
        driver: "playstation",
        known: true,
        wireless: false,
        make: Make::PlayStation(Kind::DualShock4),
    },
    Pad {
        id: "dualshock-4-bt",
        name: "Wireless Controller",
        maker: SONY,
        numbers: [0x054c, 0x09cc, 0x0111],
        driver: "playstation",
        known: true,
        wireless: true,
        make: Make::PlayStation(Kind::DualShock4),
    },
    Pad {
        id: "dualsense",
        name: "DualSense Wireless Controller",
        maker: SONY,
        numbers: [0x054c, 0x0ce6, 0x0111],
        driver: "playstation",
        known: true,
        wireless: false,
        make: Make::PlayStation(Kind::DualSense),
    },
    Pad {
        id: "dualsense-bt",
        name: "DualSense Wireless Controller",
        maker: SONY,
        numbers: [0x054c, 0x0ce6, 0x0111],
        driver: "playstation",
        known: true,
        wireless: true,
        make: Make::PlayStation(Kind::DualSense),
    },
    Pad {
        id: "switch-pro",
        name: "Pro Controller",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2009, 0x0111],
        driver: "nintendo",
        known: true,
        wireless: false,
        make: Make::Nintendo(nintendo::Kind::Pro),
    },
    Pad {
        id: "switch-pro-bt",
        name: "Pro Controller",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2009, 0x0001],
        driver: "nintendo",
        known: true,
        wireless: true,
        make: Make::Nintendo(nintendo::Kind::Pro),
    },
    Pad {
        id: "joy-con-left",
        name: "Joy-Con (L)",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2006, 0x0001],
        driver: "nintendo",
        known: true,
        wireless: true,
        make: Make::Nintendo(nintendo::Kind::JoyConLeft),
    },
    Pad {
        id: "joy-con-right",
        name: "Joy-Con (R)",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2007, 0x0001],
        driver: "nintendo",
        known: true,
        wireless: true,
        make: Make::Nintendo(nintendo::Kind::JoyConRight),
    },
    Pad {
        id: "switch-nes-bt",
        name: "NES Controller (L)",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2007, 0x0001],
        driver: "nintendo",
        known: true,
        wireless: true,
        make: Make::Nintendo(nintendo::Kind::Nes),
    },
    Pad {
        id: "switch-snes",
        name: "SNES Controller",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2017, 0x0111],
        driver: "nintendo",
        known: true,
        wireless: false,
        make: Make::Nintendo(nintendo::Kind::Snes),
    },
    Pad {
        id: "switch-snes-bt",
        name: "SNES Controller",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2017, 0x0001],
        driver: "nintendo",
        known: true,
        wireless: true,
        make: Make::Nintendo(nintendo::Kind::Snes),
    },
    Pad {
        id: "switch-n64",
        name: "N64 Controller",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2019, 0x0111],
        driver: "nintendo",
        known: true,
        wireless: false,
        make: Make::Nintendo(nintendo::Kind::N64),
    },
    Pad {
        id: "switch-n64-bt",
        name: "N64 Controller",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2019, 0x0001],
        driver: "nintendo",
        known: true,
        wireless: true,
        make: Make::Nintendo(nintendo::Kind::N64),
    },
    Pad {
        id: "switch-mega-drive",
        name: "MD/Gen Control Pad",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x201e, 0x0111],
        driver: "nintendo",
        known: true,
        wireless: false,
        make: Make::Nintendo(nintendo::Kind::MegaDrive),
    },
    Pad {
        id: "switch-mega-drive-bt",
        name: "MD/Gen Control Pad",
        maker: "Nintendo Co., Ltd.",
        numbers: [0x057e, 0x2017, 0x0001],
        driver: "nintendo",
        known: true,
        wireless: true,
        make: Make::Nintendo(nintendo::Kind::MegaDrive),
    },
    Pad {
        id: "horipad-switch-bt",
        name: "Lic Pro Controller",
        maker: "HORI CO.,LTD.",
        numbers: [0x0f0d, 0x00f6, 0x0001],
        driver: "nintendo",
        known: true,
        wireless: true,
        make: Make::Nintendo(nintendo::Kind::Licensed),
    },
    Pad {
        id: "wii-u-pro-bt",
        name: "Nintendo RVL-CNT-01-UC",
        maker: "",
        numbers: [0x057e, 0x0330, 0x0001],
        driver: "wiimote",
        known: true,
        wireless: true,
        make: Make::Wii(wii::Kind::Pro),
    },
    Pad {
        id: "wii-classic-bt",
        name: "Nintendo RVL-CNT-01",
        maker: "",
        numbers: [0x057e, 0x0306, 0x0600],
        driver: "wiimote",
        known: true,
        wireless: true,
        make: Make::Wii(wii::Kind::Classic),
    },
    Pad {
        id: "wii-remote-bt",
        name: "Nintendo RVL-CNT-01",
        maker: "",
        numbers: [0x057e, 0x0306, 0x0600],
        driver: "wiimote",
        known: true,
        wireless: true,
        make: Make::Wii(wii::Kind::Remote),
    },
    Pad {
        id: "steam-controller",
        name: "Steam Controller",
        maker: "Valve Software",
        numbers: [0x28de, 0x1102, 0x0111],
        driver: "hid-steam",
        known: true,
        wireless: false,
        make: Make::Steam,
    },
    // These have the numbers that are there for trials, and no database has them.
    Pad {
        id: "unknown",
        name: "Gamepad of nobody",
        maker: "Nobody",
        numbers: [0x1209, 0x0001, 0x0100],
        driver: "hid-generic",
        known: false,
        wireless: false,
        make: Make::Unknown(
            unknown,
            &[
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
            ],
        ),
    },
    Pad {
        id: "unknown-as-android",
        name: "Gamepad for nobody's phone",
        maker: "Nobody",
        numbers: [0x1209, 0x0003, 0x0100],
        driver: "hid-generic",
        known: true,
        wireless: false,
        make: Make::Unknown(as_android, &Control::ALL),
    },
    Pad {
        id: "unknown-two-buttons",
        name: "Small gamepad of nobody",
        maker: "Nobody",
        numbers: [0x1209, 0x0002, 0x0100],
        driver: "hid-generic",
        known: false,
        wireless: false,
        make: Make::Unknown(
            two_buttons,
            &[
                South,
                East,
                LeftStickUp,
                LeftStickDown,
                LeftStickLeft,
                LeftStickRight,
            ],
        ),
    },
];

/// Every one, which `list` shows in this order.
pub fn all() -> impl Iterator<Item = &'static Pad> {
    static FIRST: [Pad; 29] = PADS;
    static RECORDED: [Pad; 22] = recorded::PADS;
    FIRST.iter().chain(&RECORDED)
}

/// Every one that the driver `xpad` knows, by its numbers.
pub fn of_xpad() -> impl Iterator<Item = &'static Pad> {
    static PADS: LazyLock<Vec<Pad>> = LazyLock::new(|| {
        let lines = include_str!("xpad.txt").lines();
        lines
            .filter(|line| !line.starts_with('#'))
            .filter_map(of_line)
            .collect()
    });
    PADS.iter()
}

fn of_line(line: &'static str) -> Option<Pad> {
    let mut words = line.splitn(4, ' ');
    let (id, kind, shape, name) = (words.next()?, words.next()?, words.next()?, words.next()?);
    let (vendor, product) = id.split_once(':')?;
    let [vendor, product] = [vendor, product].map(|number| u16::from_str_radix(number, 16));
    let kind = match kind {
        "first" => xbox::Kind::First,
        "360" => xbox::Kind::Of360,
        "360-wireless" => xbox::Kind::Wireless360,
        "one" => xbox::Kind::One,
        _ => return None,
    };
    Some(Pad {
        id,
        name,
        maker: "",
        numbers: [vendor.ok()?, product.ok()?, 0x0100],
        driver: "xpad",
        known: true,
        wireless: false,
        make: if shape == "dance" {
            Make::XboxToDance(kind)
        } else {
            Make::Xbox(kind)
        },
    })
}

impl Pad {
    pub fn find(id: &str) -> Option<&'static Self> {
        all().chain(of_xpad()).find(|pad| pad.id == id)
    }

    /// What can be pressed on it.
    pub fn presses(&self) -> Vec<Press> {
        match &self.make {
            Make::Xbox(kind) => kind.presses().collect(),
            Make::XboxToDance(kind) => {
                let sticks = &Control::ALL[16..];
                let presses = kind.presses();
                let is_stick =
                    |press: &Press| sticks.iter().any(|stick| *press == Press::Control(*stick));
                presses.filter(|press| !is_stick(press)).collect()
            }
            Make::PlayStation(_) => Press::all().collect(),
            Make::Nintendo(kind) => kind.presses(),
            Make::Wii(kind) => kind.presses(),
            Make::Steam => Press::all().collect(),
            Make::Recorded(recorded) => recorded.presses(),
            Make::Unknown(_, controls) => controls.iter().copied().map(Press::Control).collect(),
        }
    }

    /// How many gamepads Hub is to see for it.
    pub fn count(&self) -> usize {
        match &self.make {
            Make::Recorded(recorded) => recorded.count(),
            // The driver makes one of the remote, too.
            Make::Wii(wii::Kind::Classic) => 2,
            _ => 1,
        }
    }

    /// What it does, and what it tells of itself if it is a HID device.
    fn model(&self, number: u8) -> (Box<dyn Model>, Option<Vec<u8>>) {
        match &self.make {
            Make::Xbox(kind) | Make::XboxToDance(kind) => (kind.model(), None),
            Make::PlayStation(kind) => {
                let layout = playstation::layout(*kind, self.wireless);
                let model = PlayStation::new(*kind, self.wireless, number);
                (Box::new(model), Some(layout.descriptor()))
            }
            Make::Nintendo(kind) => {
                let model = Switch::new(*kind, self.wireless, number);
                (Box::new(model), Some(Switch::descriptor(self.wireless)))
            }
            Make::Wii(kind) => (Box::new(Wii::new(*kind)), Some(Wii::descriptor())),
            Make::Steam => (Box::new(Steam::default()), Some(Steam::descriptor())),
            Make::Recorded(recorded) => (recorded.model(), Some(recorded.descriptor())),
            Make::Unknown(layout, _) => {
                let layout = layout();
                let descriptor = layout.descriptor();
                (Box::new(Plain::from(layout)), Some(descriptor))
            }
        }
    }

    /// Connects one, which has this number among all that are connected. Only for root.
    pub fn connect(&self, number: u8) -> io::Result<Connected> {
        let [vendor, product, version] = self.numbers;
        let (model, descriptor) = self.model(number);
        let device = Shared::new(model, descriptor.is_some());
        let line = match descriptor {
            Some(descriptor) if self.wireless => {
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
            descriptor => {
                let (class, interface) = match (&self.make, descriptor) {
                    (_, Some(descriptor)) => ([0; 3], Interface::Hid(descriptor)),
                    (Make::Xbox(kind) | Make::XboxToDance(kind), None) => {
                        (kind.device_class(), Interface::Own(kind.interface()))
                    }
                    (_, None) => return Err(io::Error::other("it is nothing that has a plug")),
                };
                let about = usb::About {
                    vendor,
                    product,
                    version,
                    class,
                    maker: self.maker.into(),
                    name: self.name.into(),
                    serial: number.to_string(),
                    interface,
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
        let ids: std::collections::BTreeSet<_> = all().map(|pad| pad.id).collect();
        assert_eq!(ids.len(), all().count());
        assert!(all().all(|pad| pad.presses().len() > 4));
        assert_eq!(Pad::find("xbox-360").unwrap().presses().len(), 25);
        assert!(Pad::find("abacus").is_none());
        let lines = include_str!("xpad.txt")
            .lines()
            .filter(|line| !line.starts_with('#'));
        assert_eq!(of_xpad().count(), lines.count());
        assert_eq!(Pad::find("045e:0202").unwrap().presses().len(), 24);
    }
}
