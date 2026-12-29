//! What Hub asks the `hub-compositor` for, and what that says.

use serde::{Deserialize, Serialize};

/// Whose windows are where. Each has a Wayland display of its own, so that nobody has to guess whose
/// a window is, and only Hub can have the screen recorded.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Layer {
    /// Hub itself, behind all others.
    Hub,
    /// What Hub has around a player: the first window is under that, and any other over it.
    Around,
    /// What is played, or any other program that Hub opens.
    #[default]
    Player,
    /// What is opened from the overlay, over everything.
    Over,
}

impl Layer {
    pub const ALL: [Self; 4] = [Self::Hub, Self::Around, Self::Player, Self::Over];

    /// The name of its display, in the folder that the compositor was given.
    pub fn socket(self) -> &'static str {
        match self {
            Self::Hub => "hub",
            Self::Around => "around",
            Self::Player => "player",
            Self::Over => "over",
        }
    }
}

/// What Hub asks the compositor for.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Asked {
    /// A player is about to come, or is over. Between two windows of one that was seen, what it
    /// showed last stays. With `overlay_key`, Shift+Tab is for Hub meanwhile.
    Plays {
        on: bool,
        #[serde(default)]
        overlay_key: bool,
    },
    /// The player was asked to end. What it opens from now on is not to be seen.
    Ends,
    /// The player is to have this part of the sheet, or all of the screen: how far from the left
    /// and from the top, how wide and how high, in fractions of it.
    /// With a `glow`, what is around it has its colors, and the first window is over that.
    Region {
        part: Option<[f32; 4]>,
        #[serde(default)]
        glow: bool,
    },
    /// The window is to fill the screen of the desktop, or not.
    Fullscreen { on: bool },
    /// How keys are read, for all windows: by this layout of XKB, and held ones repeat after `delay`
    /// milliseconds, `rate` times a second.
    Keyboard {
        layout: String,
        variant: String,
        delay: u32,
        rate: u32,
    },
    /// How the mouse moves the pointer and scrolls. What is not said of it stays with the desktop, if
    /// there is one.
    Mouse {
        /// From -5 to 5.
        speed: i32,
        accelerates: bool,
        /// In percent of what is usual.
        scroll: u32,
        natural: bool,
        left_handed: bool,
    },
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Said {
    /// Windows can come, to the displays of all [layers](Layer).
    Listens {
        /// Whether there is no graphics card that draws, so that the processor has to.
        #[serde(default)]
        by_processor: bool,
    },
    /// There is no screen to be had, for this reason. It ends.
    Fails { why: String },
    /// The player shows something.
    Shown,
    /// Shift+Tab was pressed, which the player does not hear if it was started so.
    Overlay,
}
