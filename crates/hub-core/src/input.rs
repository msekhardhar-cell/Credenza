//! How the keyboard, the mouse and gamepads are set up (ADR-0093). The first two belong to the
//! `hub-compositor`, and what is said about gamepads to the players.

use std::collections::BTreeMap;
use std::sync::Arc;

/// How long a key is held before it repeats, in milliseconds.
pub const DELAYS: [u32; 9] = [200, 300, 400, 500, 600, 700, 800, 900, 1000];
/// How often it does so each second from then on.
pub const RATES: [u32; 6] = [10, 20, 30, 40, 50, 60];
/// How fast the pointer is, from the slowest to the fastest. 0 is what is usual.
pub const SPEEDS: [i32; 11] = [-5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5];
/// How far the wheel scrolls, in percent of what is usual.
pub const SCROLLS: [u32; 5] = [50, 75, 100, 150, 200];
/// How far a stick has to be moved to count, in percent of all the way.
pub const DEAD_ZONES: [u32; 9] = [0, 5, 10, 15, 20, 25, 30, 35, 40];

/// Where the letters are on a keyboard, by the names that XKB has for it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Default, Debug)]
pub struct KeyLayout {
    pub layout: String,
    /// Empty for the usual one of the layout.
    pub variant: String,
}

/// A layout that can be chosen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LayoutChoice {
    pub layout: KeyLayout,
    /// What it is called for people, in English.
    pub name: String,
}

/// How the keyboard is set up.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeyboardStyle {
    /// None if it is up to the system.
    pub layout: Option<KeyLayout>,
    /// One of [`DELAYS`].
    pub delay: u32,
    /// One of [`RATES`].
    pub rate: u32,
}

impl Default for KeyboardStyle {
    fn default() -> Self {
        Self {
            layout: None,
            delay: 500,
            rate: 30,
        }
    }
}

/// How the mouse is set up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MouseStyle {
    /// One of [`SPEEDS`].
    pub speed: i32,
    /// Whether the pointer goes further when the mouse is moved faster.
    pub accelerates: bool,
    /// One of [`SCROLLS`].
    pub scroll: u32,
    /// Whether the content moves the way that the wheel is turned.
    pub natural: bool,
    pub left_handed: bool,
}

impl Default for MouseStyle {
    fn default() -> Self {
        Self {
            speed: 0,
            accelerates: true,
            scroll: 100,
            natural: false,
            left_handed: false,
        }
    }
}

/// How strongly gamepads shake while something is played.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Vibration {
    Off,
    Light,
    Medium,
    #[default]
    Strong,
}

impl Vibration {
    pub const ALL: [Self; 4] = [Self::Off, Self::Light, Self::Medium, Self::Strong];

    /// How much of what a game asks for that is.
    pub fn percent(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Light => 35,
            Self::Medium => 65,
            Self::Strong => 100,
        }
    }
}

/// How gamepads are set up, apart from their buttons.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct GamepadStyle {
    pub vibration: Vibration,
    /// For how many percent of the way their sticks do nothing, by the model.
    pub dead_zones: BTreeMap<String, u32>,
}

impl GamepadStyle {
    /// That of the `model`, which has none if nobody said otherwise.
    pub fn dead_zone(&self, model: &str) -> u32 {
        self.dead_zones.get(model).copied().unwrap_or(0)
    }
}

/// How what the user has in their hands is set up, as far as that is up to Hub here.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct InputStyle {
    /// None if the desktop sees to it.
    pub keyboard: Option<KeyboardStyle>,
    /// The layouts there are. Those of one language follow each other, its usual one first.
    pub layouts: Arc<[LayoutChoice]>,
    /// None if the desktop sees to it.
    pub mouse: Option<MouseStyle>,
    pub gamepads: GamepadStyle,
}
