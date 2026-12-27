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
    /// While a name is written: to delete the last letter, and to be done.
    Erase,
    Done,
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
        NavInput::Menu => Press::Menu,
        // As on the keyboard of Hub (ADR-0077).
        NavInput::Favorite => Press::Erase,
        NavInput::Search => Press::Done,
        NavInput::PrevSection | NavInput::NextSection | NavInput::Filter | NavInput::Pick(_) => {
            return None;
        }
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
        "erase" => Press::Erase,
        "done" => Press::Done,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_mean_what_they_do_in_hub() {
        assert_eq!(of(NavInput::Menu), Some(Press::Menu));
        assert_eq!(of(NavInput::Filter), None);
        assert_eq!(of(NavInput::Favorite), Some(Press::Erase));
        assert_eq!(of(NavInput::Search), Some(Press::Done));
    }
}
