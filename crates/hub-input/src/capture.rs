//! Pictures and videos of the screen, which are asked for with Select held (ADR-0064).

use hub_traits::Control;

/// What the user wants of the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Capture {
    Picture,
    /// To begin a video, or to end the one that is being made.
    Video,
}

impl Capture {
    /// What `control` asks for while Select is held.
    pub(crate) fn with(control: Control) -> Option<Self> {
        match control {
            Control::West => Some(Self::Picture),
            Control::North => Some(Self::Video),
            _ => None,
        }
    }
}

/// A button that does something by itself only if nothing was pressed while it was held.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Held {
    #[default]
    No,
    Alone,
    Spent,
}

impl Held {
    pub(crate) fn press(&mut self) {
        *self = Self::Alone;
    }

    pub(crate) fn is_held(self) -> bool {
        self != Self::No
    }

    /// Something else came of it, if it is held.
    pub(crate) fn spend(&mut self) {
        if self.is_held() {
            *self = Self::Spent;
        }
    }

    /// Lets go of it, and returns whether it was for itself.
    pub(crate) fn release(&mut self) -> bool {
        std::mem::take(self) == Self::Alone
    }
}
