//! Waiting for one press, to know what the user wants for a button of a console.

use std::time::{Duration, Instant};

use hub_traits::{Control, Key, Pressed};

/// How long there can be no press before it is given up, as whoever has only a gamepad has no
/// other way out.
pub(crate) const GIVE_UP_AFTER: Duration = Duration::from_secs(15);

/// `key` as it is without Shift and Caps Lock.
fn known(key: Key) -> Key {
    match key {
        Key::Char(char) => Key::Char(char.to_ascii_lowercase()),
        key => key,
    }
}

pub(crate) struct Hearing {
    since: Instant,
    /// Whether everything was let go since. Whoever starts this has a button down for it.
    released: bool,
    heard: Option<Pressed>,
}

impl Hearing {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            since: now,
            released: false,
            heard: None,
        }
    }

    /// Looks what is `held` on gamepads now, and returns whether it is over.
    pub(crate) fn look(&mut self, held: Option<Control>, now: Instant) -> bool {
        match held {
            None => self.released = true,
            Some(control) if self.released => self.heard = Some(Pressed::Control(control)),
            Some(_) => {}
        }
        self.heard.is_some() || now.duration_since(self.since) >= GIVE_UP_AFTER
    }

    /// Takes a `key`, with which it is over.
    pub(crate) fn key(&mut self, key: Key) {
        self.heard = Some(Pressed::Key(known(key)));
    }

    pub(crate) fn heard(&self) -> Option<Pressed> {
        self.heard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_that_led_here_is_not_heard() {
        let now = Instant::now();
        let mut hearing = Hearing::new(now);
        assert!(!hearing.look(Some(Control::South), now));
        assert!(!hearing.look(None, now));
        assert!(hearing.look(Some(Control::RightStickUp), now));
        let heard = Pressed::Control(Control::RightStickUp);
        assert_eq!(hearing.heard(), Some(heard));
    }

    #[test]
    fn capital_letters_are_the_same_key() {
        let mut hearing = Hearing::new(Instant::now());
        hearing.key(Key::Char('Q'));
        assert_eq!(hearing.heard(), Some(Pressed::Key(Key::Char('q'))));
    }
}
