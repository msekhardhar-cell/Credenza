//! What is held on a gamepad, and what a pretended one does.

use std::str::FromStr;
use std::time::Duration;

use hub_traits::Control;

/// How often most gamepads report.
const PACE: Duration = Duration::from_millis(4);

/// Something on a gamepad that can be pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Control(Control),
    /// The button in the middle.
    Guide,
}

const NAMES: [(&str, Press); 25] = [
    ("up", Press::Control(Control::Up)),
    ("down", Press::Control(Control::Down)),
    ("left", Press::Control(Control::Left)),
    ("right", Press::Control(Control::Right)),
    ("south", Press::Control(Control::South)),
    ("east", Press::Control(Control::East)),
    ("west", Press::Control(Control::West)),
    ("north", Press::Control(Control::North)),
    ("leftshoulder", Press::Control(Control::LeftShoulder)),
    ("rightshoulder", Press::Control(Control::RightShoulder)),
    ("lefttrigger", Press::Control(Control::LeftTrigger)),
    ("righttrigger", Press::Control(Control::RightTrigger)),
    ("start", Press::Control(Control::Start)),
    ("select", Press::Control(Control::Select)),
    ("leftstick", Press::Control(Control::LeftStick)),
    ("rightstick", Press::Control(Control::RightStick)),
    ("leftstickup", Press::Control(Control::LeftStickUp)),
    ("leftstickdown", Press::Control(Control::LeftStickDown)),
    ("leftstickleft", Press::Control(Control::LeftStickLeft)),
    ("leftstickright", Press::Control(Control::LeftStickRight)),
    ("rightstickup", Press::Control(Control::RightStickUp)),
    ("rightstickdown", Press::Control(Control::RightStickDown)),
    ("rightstickleft", Press::Control(Control::RightStickLeft)),
    ("rightstickright", Press::Control(Control::RightStickRight)),
    ("guide", Press::Guide),
];

impl Press {
    /// Everything that a gamepad can have.
    pub fn all() -> impl Iterator<Item = Self> {
        NAMES.iter().map(|(_, press)| *press)
    }

    pub fn control(self) -> Option<Control> {
        match self {
            Self::Control(control) => Some(control),
            Self::Guide => None,
        }
    }

    pub fn name(self) -> &'static str {
        let known = NAMES.iter().find(|(_, press)| *press == self);
        known.map_or("", |(name, _)| name)
    }
}

impl FromStr for Press {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        let known = NAMES.iter().find(|(known, _)| *known == name);
        known
            .map(|(_, press)| *press)
            .ok_or_else(|| format!("there is no button {name:?}"))
    }
}

/// What is held at the same time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held(Vec<Press>);

impl Held {
    pub fn presses(&self, press: Press) -> bool {
        self.0.contains(&press)
    }

    pub fn has(&self, control: Control) -> bool {
        self.presses(Press::Control(control))
    }

    /// Where the D-pad points, in eighths of a turn clockwise from up.
    pub fn direction(&self) -> Option<u8> {
        let [up, down, left, right] =
            [Control::Up, Control::Down, Control::Left, Control::Right].map(|way| self.has(way));
        match (up, down, left, right) {
            (true, _, false, false) => Some(0),
            (true, _, _, true) => Some(1),
            (false, false, _, true) => Some(2),
            (false, true, _, true) => Some(3),
            (false, true, false, false) => Some(4),
            (false, true, true, false) => Some(5),
            (false, false, true, false) => Some(6),
            (true, _, true, false) => Some(7),
            (false, false, false, false) => None,
        }
    }

    pub fn hold(&mut self, press: Press) {
        if !self.presses(press) {
            self.0.push(press);
        }
    }

    pub fn let_go(&mut self, press: Press) {
        self.0.retain(|held| *held != press);
    }
}

impl From<Press> for Held {
    fn from(press: Press) -> Self {
        Self(vec![press])
    }
}

/// Names with commas in between; nothing is held if there are none.
impl FromStr for Held {
    type Err = String;

    fn from_str(names: &str) -> Result<Self, String> {
        let names = names.split(',').filter(|name| !name.is_empty());
        names.map(str::parse).collect::<Result<_, _>>().map(Self)
    }
}

impl std::fmt::Display for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<_> = self.0.iter().map(|press| press.name()).collect();
        f.write_str(&names.join(","))
    }
}

/// The part of a pretended gamepad that is its own: what it says, and what it answers.
pub trait Model: Send {
    /// What it reports while this is held.
    fn report(&mut self, held: &Held) -> Vec<u8>;

    /// What one that only reports what is new says once this is held.
    fn changed(&mut self, held: &Held) -> Vec<Vec<u8>> {
        vec![self.report(held)]
    }

    /// How often it reports, if it does so all the time.
    fn pace(&self) -> Duration {
        PACE
    }

    /// What it says at first.
    fn connected(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }

    /// What it answers when asked for the feature with this number, with the number in front.
    fn feature(&mut self, _id: u8) -> Option<Vec<u8>> {
        None
    }

    /// Hears what it is told, and returns what it reports because of that.
    fn told(&mut self, _data: &[u8]) -> Vec<Vec<u8>> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_as_they_are_written() {
        let held: Held = "up,guide,leftstickleft".parse().unwrap();
        assert_eq!(held.to_string(), "up,guide,leftstickleft");
        assert_eq!("".parse(), Ok(Held::default()));
        assert!("up,jump".parse::<Held>().is_err());
        assert!(Press::all().all(|press| press.name().parse() == Ok(press)));
    }

    #[test]
    fn a_dpad_points_clockwise() {
        let ways = [
            "up",
            "up,right",
            "right",
            "down,right",
            "down",
            "down,left",
            "left",
            "up,left",
        ];
        let at = ways.map(|way| way.parse::<Held>().unwrap().direction());
        assert_eq!(at, [0, 1, 2, 3, 4, 5, 6, 7].map(Some));
        assert_eq!(Held::default().direction(), None);
    }
}
