//! What emulators call the keys of a keyboard.

use hub_traits::Key;

/// A key, as emulators that go by different libraries call it.
pub(super) struct Named {
    /// Its scancode in SDL, which is where it is on a keyboard for English.
    pub scancode: u16,
    /// Its code on Android.
    pub android: u16,
    /// Its name among the keys of Qt, which knows no left and right.
    pub qt: String,
    /// What Qt writes for it in a shortcut.
    pub shortcut: String,
}

/// Those that are no letters or digits: the scancode, the code on Android, and what Qt has.
const OTHERS: [(Key, u16, u16, &str, &str); 30] = [
    (Key::Up, 82, 19, "Up", "Up"),
    (Key::Down, 81, 20, "Down", "Down"),
    (Key::Left, 80, 21, "Left", "Left"),
    (Key::Right, 79, 22, "Right", "Right"),
    (Key::Enter, 40, 66, "Return", "Return"),
    (Key::Escape, 41, 111, "Escape", "Esc"),
    (Key::PageUp, 75, 92, "PageUp", "PgUp"),
    (Key::PageDown, 78, 93, "PageDown", "PgDown"),
    (Key::Home, 74, 122, "Home", "Home"),
    (Key::End, 77, 123, "End", "End"),
    (Key::Insert, 73, 124, "Insert", "Ins"),
    (Key::Delete, 76, 112, "Delete", "Del"),
    (Key::Backspace, 42, 67, "Backspace", "Backspace"),
    (Key::Tab, 43, 61, "Tab", "Tab"),
    (Key::Space, 44, 62, "Space", "Space"),
    (Key::Shift, 225, 59, "Shift", "Shift Left"),
    (Key::RightShift, 229, 60, "Shift", "Shift Right"),
    (Key::Ctrl, 224, 113, "Control", "Ctrl Left"),
    (Key::RightCtrl, 228, 114, "Control", "Ctrl Right"),
    (Key::Char('`'), 53, 68, "QuoteLeft", "`"),
    (Key::Char('-'), 45, 69, "Minus", "-"),
    (Key::Char('='), 46, 70, "Equal", "="),
    (Key::Char('['), 47, 71, "BracketLeft", "["),
    (Key::Char(']'), 48, 72, "BracketRight", "]"),
    (Key::Char('\\'), 49, 73, "Backslash", "\\"),
    (Key::Char(';'), 51, 74, "Semicolon", ";"),
    (Key::Char('\''), 52, 75, "Apostrophe", "'"),
    (Key::Char(','), 54, 55, "Comma", ","),
    (Key::Char('.'), 55, 56, "Period", "."),
    (Key::Char('/'), 56, 76, "Slash", "/"),
];

/// What `key` is called, if emulators know it.
pub(super) fn named(key: Key) -> Option<Named> {
    let mut others = OTHERS.iter();
    if let Some((_, scancode, android, qt, shortcut)) = others.find(|(other, ..)| *other == key) {
        return Some(Named {
            scancode: *scancode,
            android: *android,
            qt: (*qt).into(),
            shortcut: (*shortcut).into(),
        });
    }
    let Key::Char(char) = key else {
        return None;
    };
    let after = |first: char| u16::from(char as u8 - first as u8);
    let (scancode, android) = match char {
        'a'..='z' => (4 + after('a'), 29 + after('a')),
        // SDL has it after the 9, as keyboards do.
        '0' => (39, 7),
        '1'..='9' => (30 + after('1'), 8 + after('1')),
        _ => return None,
    };
    let name = char.to_ascii_uppercase().to_string();
    Some(Named {
        scancode,
        android,
        qt: name.clone(),
        shortcut: name,
    })
}

#[cfg(test)]
mod tests {
    use hub_core::can_be_assigned;

    use super::*;

    #[test]
    fn every_key_that_can_be_assigned_is_known_once() {
        let mut keys: Vec<_> = OTHERS.iter().map(|(key, ..)| *key).collect();
        let chars = ('\0'..='\u{7f}').map(Key::Char);
        keys.extend(
            chars
                .filter(|key| can_be_assigned(*key) && !keys.contains(key))
                .collect::<Vec<_>>(),
        );
        assert_eq!(keys.len(), 30 + 26 + 10);
        let known: Vec<_> = keys.iter().filter_map(|key| named(*key)).collect();
        assert_eq!(known.len(), keys.len());
        for code in [|key: &Named| key.scancode, |key: &Named| key.android] {
            let mut codes: Vec<_> = known.iter().map(code).collect();
            codes.sort_unstable();
            codes.dedup();
            assert_eq!(codes.len(), keys.len());
        }
        let z = named(Key::Char('z')).unwrap();
        assert_eq!((z.scancode, z.android, &*z.qt), (29, 54, "Z"));
        let nine = named(Key::Char('9')).unwrap();
        assert_eq!((nine.scancode, nine.android), (38, 16));
    }
}
