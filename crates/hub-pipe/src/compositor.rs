//! What Hub asks the `hub-compositor` for, and what that says.

use serde::{Deserialize, Serialize};

/// What Hub asks the compositor for.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Asked {
    /// The player is to be held where it is, or to go on.
    Hold { on: bool },
    /// The player is to have this part of the sheet, or all of the screen: how far from the left
    /// and from the top, how wide and how high, in fractions of it.
    /// With a `glow`, what is around it has its colors, and the first window is over that.
    Region {
        part: Option<[f32; 4]>,
        #[serde(default)]
        glow: bool,
    },
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Said {
    /// Hub's own windows can come, to the Wayland display of this name. The first one is under the
    /// player, and any other is over it. The player has another display.
    Listens { display: String },
    /// The player shows something, and with it the window opened.
    Shown,
    /// Shift+Tab was pressed, which the player does not hear if it was started so.
    Overlay,
}
