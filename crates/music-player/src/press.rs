//! What the user presses, as what it does here.
//!
//! There are few buttons on purpose: everything else is reached by moving to it. The menu has one,
//! as it does everywhere in Hub (ADR-0077).

use hub_input::{NavInput, Way};

use crate::view::{Control, Part};

/// Something the user wants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    /// Opens the menu, or closes it.
    Menu,
    /// Plays or pauses, whatever is open.
    Toggle,
    /// One turn of the wheel, up or down.
    Turn {
        up: bool,
    },
    /// A button that was clicked.
    Click(Control),
    /// A row of what is open that was clicked, by its place.
    Pick(usize),
    /// The same for a part of a row of the queue.
    PickPart(usize, Part),
    /// A step in a row of the menu, back or ahead.
    Step {
        row: usize,
        ahead: bool,
    },
}

/// What something on a gamepad does, or what does the same on the keyboard.
pub fn of(nav: NavInput) -> Option<Press> {
    Some(match nav {
        NavInput::Up => Press::Up,
        NavInput::Down => Press::Down,
        NavInput::Left => Press::Left,
        NavInput::Right => Press::Right,
        NavInput::Scroll(Way::Up) => Press::Turn { up: true },
        NavInput::Scroll(Way::Down) => Press::Turn { up: false },
        NavInput::Confirm => Press::Confirm,
        NavInput::Back => Press::Back,
        NavInput::Menu => Press::Menu,
        // Start, which pauses everywhere.
        NavInput::Search => Press::Toggle,
        _ => return None,
    })
}

/// The one called `name`, for trying the player without a person.
pub fn named(name: &str) -> Option<Press> {
    Some(match name {
        "up" => Press::Up,
        "down" => Press::Down,
        "left" => Press::Left,
        "right" => Press::Right,
        "confirm" => Press::Confirm,
        "back" => Press::Back,
        "menu" => Press::Menu,
        "toggle" => Press::Toggle,
        _ => return None,
    })
}
