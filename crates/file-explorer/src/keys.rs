//! A keyboard on the screen, to write a name with a gamepad. As that of Hub, with what names can
//! have on every disk.

use crate::press::Press;
use crate::texts;

/// The keys that write what is on them, in rows of [`COLUMNS`].
const ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl-", "zxcvbnm._'"];
/// What the keys without a capital write instead.
const SHIFTED: [(char, char); 14] = [
    ('1', '!'),
    ('2', '@'),
    ('3', '#'),
    ('4', '$'),
    ('5', '%'),
    ('6', '&'),
    ('7', '('),
    ('8', ')'),
    ('9', '['),
    ('0', ']'),
    ('-', '+'),
    ('.', ','),
    ('_', '='),
    ('\'', ';'),
];
const COLUMNS: usize = 10;
/// The keys below them, with the column each begins in.
const ACTIONS: [(usize, Key); 4] = [
    (0, Key::Shift),
    (2, Key::Space),
    (6, Key::Delete),
    (8, Key::Done),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Char(char),
    Shift,
    Space,
    Delete,
    Done,
}

/// A key as it is shown, with the column it begins in and how many it has.
#[derive(Debug)]
pub struct Shown {
    pub start: usize,
    pub span: usize,
    pub label: String,
    pub focused: bool,
}

/// The text being written, and where focus is on the keyboard.
#[derive(Debug)]
pub struct Keys {
    pub text: String,
    row: usize,
    /// Kept while moving through the wide keys at the bottom.
    column: usize,
    shift: bool,
}

/// What the key for `c` writes with shift.
fn shifted(c: char) -> char {
    let other = SHIFTED.iter().find(|(key, _)| *key == c);
    other.map_or(c.to_ascii_uppercase(), |(_, other)| *other)
}

impl Keys {
    /// Goes on with `text`.
    pub fn new(text: String) -> Self {
        Self {
            text,
            row: 1,
            column: 0,
            shift: false,
        }
    }

    /// Moves around the keyboard, or presses the key in focus. Returns whether the text is
    /// complete.
    pub fn press(&mut self, press: Press) -> bool {
        match press {
            Press::Up => self.row = self.row.saturating_sub(1),
            Press::Down => self.row = (self.row + 1).min(ROWS.len()),
            Press::Left => self.step(false),
            Press::Right => self.step(true),
            Press::Confirm => match self.key() {
                Key::Char(c) => self.text.push(if self.shift { shifted(c) } else { c }),
                Key::Space => self.text.push(' '),
                Key::Delete => {
                    self.text.pop();
                }
                Key::Shift => self.shift = !self.shift,
                Key::Done => return true,
            },
            Press::Erase => {
                self.text.pop();
            }
            Press::Done => return true,
            _ => {}
        }
        false
    }

    /// Moves along the row, from its end to the other.
    fn step(&mut self, ahead: bool) {
        let starts: Vec<usize> = match self.row {
            row if row < ROWS.len() => (0..COLUMNS).collect(),
            _ => ACTIONS.map(|(start, _)| start).into(),
        };
        let at = starts.iter().rposition(|start| *start <= self.column);
        let by = if ahead { 1 } else { starts.len() - 1 };
        self.column = starts[(at.unwrap_or(0) + by) % starts.len()];
    }

    /// The key in focus.
    fn key(&self) -> Key {
        if let Some(row) = ROWS.get(self.row) {
            return Key::Char(row.chars().nth(self.column).unwrap_or(' '));
        }
        let mut before = ACTIONS.iter().rev();
        let before = before.find(|(start, _)| *start <= self.column);
        before.map_or(Key::Done, |(_, key)| *key)
    }

    /// The rows of keys.
    pub fn shown(&self) -> Vec<Vec<Shown>> {
        let letters = ROWS.iter().enumerate().map(|(row, chars)| {
            let keys = chars.chars().enumerate().map(|(column, c)| Shown {
                start: column,
                span: 1,
                label: if self.shift { shifted(c) } else { c }.into(),
                focused: (row, column) == (self.row, self.column),
            });
            keys.collect()
        });
        let actions = ACTIONS.iter().enumerate().map(|(index, &(start, action))| {
            let end = ACTIONS.get(index + 1).map_or(COLUMNS, |(next, _)| *next);
            Shown {
                start,
                span: end - start,
                label: match action {
                    Key::Shift if self.shift => texts::SHIFT.to_uppercase(),
                    Key::Shift => texts::SHIFT.into(),
                    Key::Space => texts::SPACE.into(),
                    Key::Delete => texts::DELETE.into(),
                    Key::Done | Key::Char(_) => texts::DONE.into(),
                },
                focused: self.row == ROWS.len() && self.key() == action,
            }
        });
        letters.chain([actions.collect()]).collect()
    }
}

#[cfg(test)]
mod tests {
    use Press::{Confirm, Down, Left, Right, Up};

    use super::*;

    fn press(keys: &mut Keys, presses: &[Press]) -> bool {
        let done = presses.iter().map(|press| keys.press(*press));
        done.last().unwrap_or(false)
    }

    fn focused(keys: &Keys) -> String {
        let focused = keys.shown().into_iter().flatten().filter(|key| key.focused);
        let focused: Vec<_> = focused.map(|key| key.label).collect();
        assert_eq!(focused.len(), 1);
        focused[0].clone()
    }

    #[test]
    fn a_name_is_written_key_by_key() {
        let mut keys = Keys::new("Disc".into());
        press(&mut keys, &[Down, Down, Down, Right, Confirm]);
        assert_eq!((&*keys.text, &*focused(&keys)), ("Disc ", "Space"));
        press(&mut keys, &[Left, Confirm, Up, Up, Up, Up, Confirm]);
        assert_eq!((&*keys.text, &*focused(&keys)), ("Disc !", "!"));
        assert!(!press(
            &mut keys,
            &[Down, Down, Down, Down, Right, Right, Confirm]
        ));
        assert_eq!((&*keys.text, &*focused(&keys)), ("Disc ", "Delete"));
        assert!(press(&mut keys, &[Right, Confirm]));
        assert!(!press(&mut Keys::new(String::new()), &[Left, Confirm]));
    }

    #[test]
    fn deleting_and_being_done_have_buttons_too() {
        let mut keys = Keys::new("ab".into());
        assert!(!press(&mut keys, &[Press::Erase]));
        assert_eq!((&*keys.text, &*focused(&keys)), ("a", "q"));
        assert!(!press(&mut keys, &[Press::Erase, Press::Erase]));
        assert_eq!(keys.text, "");
        assert!(press(&mut keys, &[Press::Done]));
    }

    #[test]
    fn every_disk_takes_what_can_be_written() {
        let all = ROWS.concat();
        let all = all.chars().chain(all.chars().map(shifted));
        assert!(all.clone().all(|c| !"/\\:*?\"<>|".contains(c)));
    }
}
