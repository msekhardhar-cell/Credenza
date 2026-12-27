//! What the user presses, as what it does here.

use hub_input::{NavInput, Way};

/// Something the user wants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    /// As many rows as the screen has.
    PageUp,
    PageDown,
    First,
    Last,
    Confirm,
    Back,
    Menu,
    /// What was clicked: a file, a row of the menu, or an answer, by its place.
    Pick(usize),
}

/// What something on a gamepad does, or what does the same on the keyboard.
pub fn of(nav: NavInput) -> Option<Press> {
    Some(match nav {
        NavInput::Up | NavInput::Scroll(Way::Up) => Press::Up,
        NavInput::Down | NavInput::Scroll(Way::Down) => Press::Down,
        NavInput::Left | NavInput::Scroll(Way::Left) => Press::Left,
        NavInput::Right | NavInput::Scroll(Way::Right) => Press::Right,
        NavInput::Confirm => Press::Confirm,
        NavInput::Back => Press::Back,
        NavInput::PrevTab => Press::PageUp,
        NavInput::NextTab => Press::PageDown,
        NavInput::Menu | NavInput::Filter => Press::Menu,
        NavInput::PrevSection
        | NavInput::NextSection
        | NavInput::Favorite
        | NavInput::Search
        | NavInput::Pick(_) => return None,
    })
}

/// The one called `name`, for trying the explorer without a person.
pub fn named(name: &str) -> Option<Press> {
    Some(match name {
        "up" => Press::Up,
        "down" => Press::Down,
        "left" => Press::Left,
        "right" => Press::Right,
        "page-up" => Press::PageUp,
        "page-down" => Press::PageDown,
        "first" => Press::First,
        "last" => Press::Last,
        "confirm" => Press::Confirm,
        "back" => Press::Back,
        "menu" => Press::Menu,
        _ => return None,
    })
}
