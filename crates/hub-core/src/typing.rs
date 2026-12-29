//! Typing with a gamepad: a text, and a keyboard on the screen to write it with.
//!
//! On a real keyboard the adapter takes the text itself, as input methods need, and
//! hands over the result; both ways change the same text.

use hub_traits::NavInput;

use crate::language::KeyTexts;
use crate::settings::Secret;
use crate::view::{ViewKey, ViewTyping};

/// The keys that write what is on them, in rows of [`COLUMNS`].
const ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl-", "zxcvbnm._'"];
/// What the keys without a capital write instead, for paths and commands.
const SHIFTED: [(char, char); 14] = [
    ('1', '/'),
    ('2', '"'),
    ('3', '{'),
    ('4', '}'),
    ('5', '$'),
    ('6', '='),
    ('7', '&'),
    ('8', '|'),
    ('9', ';'),
    ('0', '~'),
    ('-', '+'),
    ('.', ','),
    ('_', ':'),
    ('\'', '*'),
];
/// The rest of what passwords have, and what else can be in a name.
const SYMBOLS: [&str; 4] = ["!@#$%^&*()", "-_=+[]{}<>", "/\\|~`'\":;?", ",.€£°·«»¿¡"];
const COLUMNS: usize = 10;
/// The keys below them, with the column each begins in.
const ACTIONS: [(usize, Key); 4] = [
    (0, Key::Shift),
    (2, Key::Space),
    (6, Key::Delete),
    (8, Key::Done),
];

/// What the keys write now. Shift goes from one to the next.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Layer {
    #[default]
    Letters,
    Shifted,
    Symbols,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Char(char),
    Shift,
    Space,
    Delete,
    Done,
}

/// What the key for `c` writes with shift.
fn shifted(c: char) -> char {
    let other = SHIFTED.iter().find(|(key, _)| *key == c);
    other.map_or(c.to_ascii_uppercase(), |(_, other)| *other)
}

impl Layer {
    fn next(self) -> Self {
        match self {
            Self::Letters => Self::Shifted,
            Self::Shifted => Self::Symbols,
            Self::Symbols => Self::Letters,
        }
    }

    /// What the key at this place writes.
    fn at(self, row: usize, column: usize) -> Option<char> {
        let rows = match self {
            Self::Letters | Self::Shifted => ROWS,
            Self::Symbols => SYMBOLS,
        };
        let c = rows.get(row)?.chars().nth(column)?;
        Some(if self == Self::Shifted { shifted(c) } else { c })
    }
}

/// What came of an input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Typed {
    /// The text is as it was.
    Nothing,
    /// The text is another.
    Changed,
    /// The text is complete.
    Done,
}

/// The text being typed, and where focus is on the keyboard.
#[derive(Default)]
pub(crate) struct Typing {
    text: String,
    row: usize,
    /// Kept while moving through the wide keys at the bottom.
    column: usize,
    layer: Layer,
}

impl Typing {
    /// Goes on with `text`.
    pub(crate) fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            row: 1,
            ..Self::default()
        }
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Where focus is, and what the keys write.
    pub(crate) fn place(&self) -> [usize; 3] {
        [self.row, self.column, self.layer as usize]
    }

    pub(crate) fn set_text(&mut self, text: &str) {
        self.text = text.into();
    }

    /// Moves around the keyboard, or presses the key in focus. The buttons otherwise
    /// for favorites and search delete a character and finish.
    pub(crate) fn handle_input(&mut self, input: NavInput) -> Typed {
        match input {
            NavInput::Up => self.row = self.row.saturating_sub(1),
            NavInput::Down => self.row = (self.row + 1).min(ROWS.len()),
            NavInput::Left => self.step(false),
            NavInput::Right => self.step(true),
            NavInput::Confirm => return self.press(self.key()),
            NavInput::Favorite => return self.press(Key::Delete),
            NavInput::Search => return Typed::Done,
            _ => {}
        }
        Typed::Nothing
    }

    /// Moves along the row, from its end to the other.
    fn step(&mut self, forward: bool) {
        let starts: Vec<usize> = match self.row {
            row if row < ROWS.len() => (0..COLUMNS).collect(),
            _ => ACTIONS.map(|(start, _)| start).into(),
        };
        let at = starts.iter().rposition(|start| *start <= self.column);
        let by = if forward { 1 } else { starts.len() - 1 };
        self.column = starts[(at.unwrap_or(0) + by) % starts.len()];
    }

    /// The key in focus.
    fn key(&self) -> Key {
        if let Some(c) = self.layer.at(self.row, self.column) {
            return Key::Char(c);
        }
        let before = ACTIONS
            .iter()
            .rev()
            .find(|(start, _)| *start <= self.column);
        before.map_or(Key::Done, |(_, key)| *key)
    }

    fn press(&mut self, key: Key) -> Typed {
        match key {
            Key::Char(c) => self.text.push(c),
            Key::Space => self.text.push(' '),
            Key::Delete if self.text.pop().is_none() => return Typed::Nothing,
            Key::Delete => {}
            Key::Shift => {
                self.layer = self.layer.next();
                return Typed::Nothing;
            }
            Key::Done => return Typed::Done,
        }
        Typed::Changed
    }

    /// What to show. A `secret` text is not to be readable on the screen.
    pub(crate) fn view(&self, secret: bool, texts: &KeyTexts) -> ViewTyping {
        let key = |start, end, label: String, focused| ViewKey {
            start,
            span: end - start,
            label,
            focused,
        };
        let letters = (0..ROWS.len()).map(|row| {
            let keys = (0..COLUMNS).filter_map(|column| {
                let c = self.layer.at(row, column)?;
                let focused = (row, column) == (self.row, self.column);
                Some(key(column, column + 1, c.to_string(), focused))
            });
            keys.collect()
        });
        let actions = ACTIONS.iter().enumerate().map(|(index, &(start, action))| {
            let end = ACTIONS.get(index + 1).map_or(COLUMNS, |(next, _)| *next);
            let label = match action {
                Key::Shift => match self.layer {
                    Layer::Letters => texts.shift.into(),
                    Layer::Shifted => texts.shift.to_uppercase(),
                    Layer::Symbols => texts.symbols.into(),
                },
                Key::Space => texts.space.into(),
                Key::Delete => texts.delete.into(),
                Key::Done | Key::Char(_) => texts.done.into(),
            };
            let focused = self.row == ROWS.len() && self.key() == action;
            key(start, end, label, focused)
        });
        ViewTyping {
            text: Secret(self.text.clone()),
            secret,
            keys: letters.chain([actions.collect()]).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use NavInput::{Confirm, Down, Favorite, Left, Right, Search, Up};

    use super::*;
    use crate::Language;

    fn press(typing: &mut Typing, inputs: &[NavInput]) -> Typed {
        let results = inputs.iter().map(|&input| typing.handle_input(input));
        results.last().unwrap_or(Typed::Nothing)
    }

    fn focused(typing: &Typing) -> String {
        let keys: Vec<_> = typing
            .view(false, &Language::English.texts().keys)
            .keys
            .into_iter()
            .flatten()
            .collect();
        let focused: Vec<_> = keys.into_iter().filter(|key| key.focused).collect();
        assert_eq!(focused.len(), 1);
        focused[0].label.clone()
    }

    #[test]
    fn text_is_written_key_by_key() {
        let mut typing = Typing::new("");
        assert_eq!(press(&mut typing, &[Favorite]), Typed::Nothing, "empty");
        assert_eq!(press(&mut typing, &[Confirm]), Typed::Changed);
        press(&mut typing, &[Left, Confirm]); // round to the other end
        assert_eq!(typing.text(), "qp");
        press(&mut typing, &[Down, Down, Down]);
        assert_eq!(focused(&typing), "Done");
        press(&mut typing, &[Left, Confirm, Left, Confirm, Left, Confirm]);
        assert_eq!(typing.text(), "q ", "deleted, then a space");
        assert_eq!(focused(&typing), "SHIFT");
        press(&mut typing, &[Up, Confirm, Favorite, Up, Confirm]);
        assert_eq!(typing.text(), "q A");
        assert_eq!(press(&mut typing, &[Search]), Typed::Done);
        assert_eq!(
            press(&mut typing, &[Down, Down, Left, Confirm]),
            Typed::Done
        );
    }

    #[test]
    fn shift_has_what_commands_need() {
        let mut typing = Typing::new("");
        press(
            &mut typing,
            &[Down, Down, Down, Confirm, Up, Up, Up, Up, Confirm],
        );
        press(&mut typing, &[Right, Right, Confirm]);
        assert_eq!(typing.text(), "/{");
        assert_eq!(focused(&typing), "{");
        let keys: String = ROWS.concat().chars().map(shifted).collect();
        for c in "/\"{}$=&|;~ABC".chars() {
            assert!(keys.contains(c), "{c}");
        }
    }

    #[test]
    fn everything_a_password_can_have_is_on_a_key() {
        let layers = [Layer::Letters, Layer::Shifted, Layer::Symbols];
        let mut keys = String::new();
        for layer in layers {
            let all =
                (0..ROWS.len() * COLUMNS).filter_map(|at| layer.at(at / COLUMNS, at % COLUMNS));
            keys.extend(all);
        }
        assert_eq!(keys.chars().count(), layers.len() * ROWS.len() * COLUMNS);
        let missing: String = ('!'..='~').filter(|c| !keys.contains(*c)).collect();
        assert_eq!(missing, "");
        // Shift goes round.
        let mut typing = Typing::new("");
        press(&mut typing, &[Down, Down, Down, Confirm, Confirm]);
        assert_eq!(focused(&typing), "#+=");
        press(&mut typing, &[Up, Confirm, Down, Confirm]);
        assert_eq!(typing.text(), ",");
        assert_eq!(focused(&typing), "Shift");
    }

    #[test]
    fn the_column_is_kept_through_wide_keys() {
        let mut typing = Typing::new("");
        press(&mut typing, &[Right, Right, Right, Down, Down, Down, Down]);
        assert_eq!(focused(&typing), "Space");
        press(&mut typing, &[Up]);
        assert_eq!(focused(&typing), "v");
    }

    #[test]
    fn typed_text_is_not_logged() {
        let view = Typing::new("hunter2").view(true, &Language::English.texts().keys);
        assert!(!format!("{view:?}").contains("hunter2"));
    }
}
