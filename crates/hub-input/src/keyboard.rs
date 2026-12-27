//! What the keys of a keyboard do.

use hub_traits::{Key, NavInput};

/// What `key` does, or `None` if nothing.
pub(crate) fn map(key: Key) -> Option<NavInput> {
    Some(match key {
        Key::Up => NavInput::Up,
        Key::Down => NavInput::Down,
        Key::Left => NavInput::Left,
        Key::Right => NavInput::Right,
        Key::Enter => NavInput::Confirm,
        Key::Escape => NavInput::Back,
        Key::PageUp => NavInput::PrevTab,
        Key::PageDown => NavInput::NextTab,
        Key::Char(char) => match char.to_ascii_lowercase() {
            'f' => NavInput::Filter,
            's' => NavInput::Favorite,
            'm' => NavInput::Menu,
            '/' => NavInput::Search,
            '[' => NavInput::PrevSection,
            ']' => NavInput::NextSection,
            _ => return None,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_work_in_either_case() {
        assert_eq!(map(Key::Char('F')), Some(NavInput::Filter));
        assert_eq!(map(Key::Char('f')), Some(NavInput::Filter));
        assert_eq!(map(Key::Char('q')), None);
        assert_eq!(map(Key::PageDown), Some(NavInput::NextTab));
    }
}
