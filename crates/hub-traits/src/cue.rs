//! What happened on the screen, as far as it can be heard.

/// What an input led to, for the adapter to make audible (ADR-0034).
///
/// In order of importance: of several at once, only the last of these is heard.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Cue {
    /// Focus moved, or a value changed.
    Move,
    /// Another tab is showing.
    Tab,
    /// Something was left again.
    Back,
    /// Something was opened or chosen.
    Open,
    /// Something was marked as a favorite, or no longer is.
    Favorite,
    /// An item was handed to its player.
    Launch,
    /// There is a picture of the screen.
    Picture,
    /// A video of the screen begins.
    Recording,
    /// It is over, and was saved.
    Saved,
}

impl Cue {
    /// Every one of them.
    pub const ALL: [Self; 9] = [
        Self::Move,
        Self::Tab,
        Self::Back,
        Self::Open,
        Self::Favorite,
        Self::Launch,
        Self::Picture,
        Self::Recording,
        Self::Saved,
    ];
}
