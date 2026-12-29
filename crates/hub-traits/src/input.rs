//! The input port: one abstract navigation vocabulary the core consumes.
//!
//! Physical devices — gamepads, keyboard, mouse — are the concern of `hub-input`,
//! which maps them to the single abstract vocabulary below (ADR-0033). The core
//! consumes only that. This is a controller-first, 10-foot UI; the mouse is additive
//! and still arrives as these same abstract events.
//!
//! During a handoff the child player owns input directly (RetroArch's / mpv's
//! own bindings), so the core simply stops polling this source until the child
//! exits — no routing on Hub's side.

/// The abstract navigation vocabulary that drives the frontend.
///
/// These are discrete, already-debounced *actions* (a press), not raw device
/// state: the adapter decides what a given button, key or stick gesture means
/// and emits one of these. The set is deliberately the minimum the 10-foot UI
/// needs (ADR-0012 §4.4); it grows only when a screen has a real use for more.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NavInput {
    /// Move focus up.
    Up,
    /// Move focus down.
    Down,
    /// Move focus left.
    Left,
    /// Move focus right.
    Right,
    /// Activate the focused item.
    Confirm,
    /// Go back / cancel.
    Back,
    /// Switch to the previous tab from anywhere on the screen.
    PrevTab,
    /// Switch to the next tab from anywhere on the screen.
    NextTab,
    /// Open or close the filter panel.
    Filter,
    /// Mark the focused item as a favorite, or no longer.
    Favorite,
    /// Move focus to the start of this section of the list, or of the one before.
    PrevSection,
    /// Move focus to the next section of the list, such as the next letter.
    NextSection,
    /// Search the library. While text is being entered, finish that.
    Search,
    /// Open or close the menu of the focused item or collection.
    Menu,
    /// Go straight to something on the screen, as by clicking it, and activate it. A card
    /// that was not in focus only gets it.
    Pick(Target),
    /// Move focus through what is showing, as by turning a mouse wheel. Unlike a direction it
    /// never leaves that, or changes anything.
    Scroll(Way),
}

/// The buttons and directions of a gamepad, by their place.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Control {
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
    /// Pressing the left stick in, and the other one.
    LeftStick,
    RightStick,
    LeftStickUp,
    LeftStickDown,
    LeftStickLeft,
    LeftStickRight,
    RightStickUp,
    RightStickDown,
    RightStickLeft,
    RightStickRight,
}

impl Control {
    /// Every one.
    pub const ALL: [Self; 24] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::South,
        Self::East,
        Self::West,
        Self::North,
        Self::LeftShoulder,
        Self::RightShoulder,
        Self::LeftTrigger,
        Self::RightTrigger,
        Self::Start,
        Self::Select,
        Self::LeftStick,
        Self::RightStick,
        Self::LeftStickUp,
        Self::LeftStickDown,
        Self::LeftStickLeft,
        Self::LeftStickRight,
        Self::RightStickUp,
        Self::RightStickDown,
        Self::RightStickLeft,
        Self::RightStickRight,
    ];

    /// Those that do something in Hub, in the order in which to ask for them.
    pub const ASKED: [Self; 14] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::South,
        Self::East,
        Self::West,
        Self::North,
        Self::LeftShoulder,
        Self::RightShoulder,
        Self::LeftTrigger,
        Self::RightTrigger,
        Self::Start,
        Self::Select,
    ];
}

/// A key of a keyboard that can mean something to Hub, or be a button of a console.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    PageUp,
    PageDown,
    Home,
    End,
    Insert,
    Delete,
    Backspace,
    Tab,
    Space,
    Shift,
    RightShift,
    Ctrl,
    RightCtrl,
    /// One that writes this.
    Char(char),
}

/// What the user can press something on.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Device {
    Gamepad,
    Keyboard,
}

/// What was pressed when that was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Pressed {
    /// This of a gamepad.
    Control(Control),
    /// This key.
    Key(Key),
}

/// A gamepad that is connected, or something that could be one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Gamepad {
    /// Tells it from the others for as long as it is connected.
    pub id: u32,
    /// What it calls itself.
    pub name: String,
    /// The same for all of its kind: what SDL calls its GUID.
    pub model: String,
    /// Whether it is known what its buttons are.
    pub usable: bool,
    /// Whether the user said so.
    pub assigned: bool,
    /// How full its battery is, in percent, if it says that.
    pub battery: Option<u8>,
}

/// The way something is scrolled.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// Something on the screen that can be picked, by its place among its like.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Target {
    Tab(usize),
    /// A card of the list showing, or of one of several shelves.
    Card {
        shelf: usize,
        index: usize,
    },
    /// A section of the settings, or of a menu.
    Section(usize),
    /// A row of the page beside the sections.
    Row(usize),
    /// A cell of such a row, where the page is a table.
    Cell {
        row: usize,
        column: usize,
    },
    /// A value in the list that is open at such a row, or at a section.
    Choice(usize),
    /// A row of the filter panel.
    PanelRow(usize),
    /// An answer to a question.
    Answer(usize),
    /// A button for the music that plays.
    Music(usize),
    /// The button for the search.
    Search,
}

/// A non-blocking source of abstract navigation events.
///
/// The core drains this each frame: it calls [`poll`] in a loop until it
/// returns `None`, then updates its view state. Polling never blocks waiting
/// for input; `None` simply means nothing is queued right now.
///
/// [`poll`]: InputSource::poll
pub trait InputSource {
    /// Returns the next pending [`NavInput`], or `None` when the queue is
    /// empty. Does not block.
    fn poll(&mut self) -> Option<NavInput>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A queue-backed source, proving the port is implementable from plain data
    /// and that draining with `poll` works as documented.
    struct QueuedInput {
        events: std::collections::VecDeque<NavInput>,
    }

    impl InputSource for QueuedInput {
        fn poll(&mut self) -> Option<NavInput> {
            self.events.pop_front()
        }
    }

    #[test]
    fn poll_drains_in_order_then_reports_empty() {
        let mut source = QueuedInput {
            events: [NavInput::Down, NavInput::Confirm].into_iter().collect(),
        };

        let mut drained = Vec::new();
        while let Some(event) = source.poll() {
            drained.push(event);
        }

        assert_eq!(drained, vec![NavInput::Down, NavInput::Confirm]);
        assert_eq!(source.poll(), None, "an empty source keeps returning None");
    }
}
