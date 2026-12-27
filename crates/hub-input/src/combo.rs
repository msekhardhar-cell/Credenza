//! Which of the two ways to use Hub is in use.

/// What the user has in hand. Only one of these works at a time.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Combo {
    #[default]
    KeyboardMouse,
    Gamepad,
}

impl Combo {
    /// The one that is called `name`: `keyboard` or `gamepad`.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "keyboard" => Some(Combo::KeyboardMouse),
            "gamepad" => Some(Combo::Gamepad),
            _ => None,
        }
    }
}

/// The combo in use: the `forced` one, or else a gamepad if there is `any_gamepad`.
pub(crate) fn choose(forced: Option<Combo>, any_gamepad: bool) -> Combo {
    forced.unwrap_or(if any_gamepad {
        Combo::Gamepad
    } else {
        Combo::KeyboardMouse
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gamepad_comes_first_unless_told_otherwise() {
        assert_eq!(choose(None, true), Combo::Gamepad);
        assert_eq!(choose(None, false), Combo::KeyboardMouse);
        let forced = Combo::named("keyboard");
        assert_eq!(choose(forced, true), Combo::KeyboardMouse);
        assert_eq!(choose(Combo::named("gamepad"), false), Combo::Gamepad);
        assert_eq!(Combo::named("mouse"), None);
    }
}
